//! The headset through Apple's IOBluetooth framework (macOS only): the
//! RFCOMM data channel opened directly, with no serial port.
//!
//! Every IOBluetooth call of a [`MacTransport`] is made on one worker thread,
//! named [`WORKER_THREAD_NAME`], which [`MacTransport::open`] starts. The
//! worker makes the channel delegate and finds the device, pumps its own run
//! loop in slices of at most [`SLICE`], and between slices serves commands
//! sent through a `std::sync::mpsc` channel. Received bytes go back through a
//! second channel as `Vec<u8>`. Nothing Objective-C leaves the worker; only
//! bytes, commands and results cross between the threads.
//!
//! What this transport does to the headset: it opens the channel chosen by
//! [`select_channel`] from the device's saved service records (never channel
//! 2, never a GAIA record's channel), writes the start byte once when asked,
//! and closes the channel with `closeChannel`. It never closes the baseband
//! connection, never pairs or unpairs, and writes no other byte.
//!
//! The caller never waits on the worker without a bound: `open` returns
//! within [`OPEN_DEADLINE`] and `close` within [`CLOSE_LIMIT`]. A worker
//! still inside a framework call at that point is abandoned (detached); it
//! ends by itself if the call ever returns.
//!
//! Not yet run on a headset: whether IOBluetooth delivers the channel's
//! callbacks to a run loop on a thread other than the main one is not known.

use super::rules::{choose_headset, is_enophone_name, select_channel, HeadsetInfo, ServiceRecord};
use super::{Transport, START_BYTE};
use crate::error::Error;

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSRunLoop};
use objc2_io_bluetooth::{
    IOBluetoothDevice, IOBluetoothRFCOMMChannel, IOBluetoothRFCOMMChannelDelegate,
    IOBluetoothSDPServiceRecord,
};

// Readiness policy. PROVISIONAL: these numbers are a guess until the
// worker-thread experiment on the headset gives measured ones. On the main
// thread an open issued about 0.1 s after program start failed, and opens
// after 0.3 to 3 s of run-loop pumping worked (docs/macos-connection.md).

/// Run-loop pumping before each open attempt: 1 s before the first, 2 s and
/// 4 s before the two retries. Provisional.
const OPEN_WAITS: [Duration; 3] = [
    Duration::from_millis(1000),
    Duration::from_millis(2000),
    Duration::from_millis(4000),
];
/// `open` returns, with the channel or with [`Error::OpenError`], no later
/// than this after it was called. Provisional.
const OPEN_DEADLINE: Duration = Duration::from_secs(15);
/// Time kept free for one synchronous open attempt when deciding whether
/// another attempt fits before [`OPEN_DEADLINE`] (a failed open took 3.1 s
/// on the main thread). Provisional.
const OPEN_ALLOWANCE: Duration = Duration::from_millis(3500);
/// The worker stops waiting for an open to be confirmed this long before
/// [`OPEN_DEADLINE`], so its answer reaches `open` in time.
const OPEN_MARGIN: Duration = Duration::from_millis(500);

/// The name of the transport's worker thread.
pub const WORKER_THREAD_NAME: &str = "open-eno-mac";
/// The name of [`find_headsets`]'s short-lived thread.
const LIST_THREAD_NAME: &str = "open-eno-mac-list";
/// How long [`find_headsets`] waits for its thread.
const LIST_LIMIT: Duration = Duration::from_secs(5);
/// Longest single run-loop slice; commands are served between slices.
const SLICE: Duration = Duration::from_millis(50);
/// How long, after `closeChannel`, the worker waits for the closed callback.
const CLOSE_WAIT: Duration = Duration::from_millis(3500);
/// `close` returns no later than this after it was called.
const CLOSE_LIMIT: Duration = Duration::from_millis(4500);
/// How long [`Transport::write_start_byte`] waits for the worker's answer.
const WRITE_WAIT: Duration = Duration::from_secs(5);

type IOReturn = i32;

fn io(code: IOReturn) -> String {
    let name = match code as u32 {
        0xe000_02bc => " (kIOReturnError)",
        0xe000_02c0 => " (kIOReturnNoDevice)",
        0xe000_02c5 => " (kIOReturnExclusiveAccess)",
        0xe000_02cd => " (kIOReturnNotOpen)",
        0xe000_02d5 => " (kIOReturnBusy)",
        0xe000_02d6 => " (kIOReturnTimeout)",
        0xe000_02d8 => " (kIOReturnNotReady)",
        _ => "",
    };
    format!("0x{:08x}{name}", code as u32)
}

/// The run-loop wait before open attempt `attempt` (0, 1, 2), given the time
/// since `open` was called; `None` when no attempt is left or when the wait
/// plus one open ([`OPEN_ALLOWANCE`]) would end after [`OPEN_DEADLINE`].
fn next_wait(attempt: usize, elapsed: Duration) -> Option<Duration> {
    let wait = *OPEN_WAITS.get(attempt)?;
    (elapsed + wait + OPEN_ALLOWANCE <= OPEN_DEADLINE).then_some(wait)
}

// ------------------------------------------------------------------ delegate

/// State the channel callbacks fill in. Thread-safe types, so that even a
/// callback delivered on a thread other than the worker is not a data race.
struct DelegateState {
    /// Where received bytes go; taken (dropped) when the channel closes, so
    /// `read` sees the end once the queue is empty.
    data: Mutex<Option<Sender<Vec<u8>>>>,
    /// `rfcommChannelOpenComplete:status:` results, by channel object.
    open_status: Mutex<Vec<(usize, IOReturn)>>,
    /// Channel objects of failed opens: their callbacks are ignored.
    retired: Mutex<Vec<usize>>,
    /// The current channel has closed.
    closed: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn channel_key(channel: &IOBluetoothRFCOMMChannel) -> usize {
    channel as *const IOBluetoothRFCOMMChannel as usize
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; MacDelegate does not
    // implement Drop.
    //
    // No `thread_kind`: the class takes NSObject's (any thread), so the
    // worker can make it. It is never sent to another thread: `MacTransport`
    // holds no Objective-C object.
    #[unsafe(super(NSObject))]
    #[name = "OpenEnoMacTransportDelegate"]
    #[ivars = DelegateState]
    struct MacDelegate;

    unsafe impl NSObjectProtocol for MacDelegate {}

    unsafe impl IOBluetoothRFCOMMChannelDelegate for MacDelegate {
        #[unsafe(method(rfcommChannelData:data:length:))]
        fn rfcomm_channel_data(
            &self,
            channel: Option<&IOBluetoothRFCOMMChannel>,
            data: *mut c_void,
            length: usize,
        ) {
            if self.is_retired(channel) || data.is_null() || length == 0 {
                return;
            }
            // SAFETY: IOBluetooth passes a buffer of `length` bytes valid for
            // the duration of this call.
            let bytes = unsafe { std::slice::from_raw_parts(data as *const u8, length) };
            if let Some(tx) = lock(&self.ivars().data).as_ref() {
                let _ = tx.send(bytes.to_vec());
            }
        }

        #[unsafe(method(rfcommChannelOpenComplete:status:))]
        fn rfcomm_channel_open_complete(
            &self,
            channel: Option<&IOBluetoothRFCOMMChannel>,
            status: IOReturn,
        ) {
            if let Some(c) = channel {
                lock(&self.ivars().open_status).push((channel_key(c), status));
            }
        }

        #[unsafe(method(rfcommChannelClosed:))]
        fn rfcomm_channel_closed(&self, channel: Option<&IOBluetoothRFCOMMChannel>) {
            if !self.is_retired(channel) {
                self.ivars().closed.store(true, Ordering::SeqCst);
            }
        }
    }
);

impl MacDelegate {
    fn new(data: Sender<Vec<u8>>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateState {
            data: Mutex::new(Some(data)),
            open_status: Mutex::new(Vec::new()),
            retired: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
        });
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn as_any(&self) -> &AnyObject {
        self.as_ref()
    }

    fn is_retired(&self, channel: Option<&IOBluetoothRFCOMMChannel>) -> bool {
        channel.is_some_and(|c| lock(&self.ivars().retired).contains(&channel_key(c)))
    }

    fn open_status_of(&self, channel: &IOBluetoothRFCOMMChannel) -> Option<IOReturn> {
        let key = channel_key(channel);
        lock(&self.ivars().open_status)
            .iter()
            .rev()
            .find(|(k, _)| *k == key)
            .map(|(_, s)| *s)
    }

    fn closed(&self) -> bool {
        self.ivars().closed.load(Ordering::SeqCst)
    }

    /// Stop passing bytes on: `read` ends once the queue is empty.
    fn end_data(&self) {
        lock(&self.ivars().data).take();
    }
}

/// Release the delegate and the channel objects that were given it.
///
/// IOBluetooth does not retain an RFCOMM channel's delegate (macOS 10.6 and
/// later, per the header), so the delegate must not be freed while the
/// framework may still call it. Each channel is first told to drop its
/// delegate (`setDelegate:` nil). If every channel was also confirmed closed
/// (`all_confirmed`), the delegate is released. Otherwise, a failed open may
/// have left a channel object this code never received, or a close callback
/// may still be on its way. In that case the delegate is leaked on purpose:
/// it is one small object, and its data sender is dropped first, so `read`
/// still sees the end.
///
/// The delegate is held in `ManuallyDrop` from the moment it is made, so it
/// is released only here; on any other exit, a panic included, it is leaked
/// and never freed by unwinding.
fn release(
    delegate: ManuallyDrop<Retained<MacDelegate>>,
    channels: Vec<Retained<IOBluetoothRFCOMMChannel>>,
    all_confirmed: bool,
) {
    delegate.end_data();
    for channel in channels {
        // SAFETY: a channel object this worker opened, on the worker thread.
        // nil is how a delegate is removed; the header does not say nil is
        // refused (unverified on the device).
        unsafe { channel.setDelegate(None) };
        drop(channel);
    }
    if all_confirmed {
        drop(ManuallyDrop::into_inner(delegate));
    }
    // Otherwise `delegate` goes out of scope as `ManuallyDrop`: leaked.
}

/// Ends the delegate's data stream when dropped, unwinding included.
struct EndDataOnDrop(Retained<MacDelegate>);

impl Drop for EndDataOnDrop {
    fn drop(&mut self) {
        self.0.end_data();
    }
}

/// Pump the current thread's run loop in slices of at most [`SLICE`] until
/// `done()` or `limit`. Returns whether `done()` became true.
fn pump(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let run_loop = NSRunLoop::currentRunLoop();
    let end = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        let now = Instant::now();
        if now >= end {
            return done();
        }
        let slice = (end - now).min(SLICE);
        let date = NSDate::dateWithTimeIntervalSinceNow(slice.as_secs_f64());
        // SAFETY: the default mode is a valid run-loop mode.
        let ran = run_loop.runMode_beforeDate(unsafe { NSDefaultRunLoopMode }, &date);
        if !ran {
            // No input source on this run loop: nothing can arrive through
            // it, but keep to the time limit without spinning.
            thread::sleep(slice);
        }
    }
}

// ------------------------------------------------------------------- threads

/// Start `f` on a thread named `name`. Its result (or a panic, as an error)
/// arrives on the returned receiver, so callers can wait with a bound.
fn spawn_worker<T: Send + 'static>(
    name: &str,
    panic_result: T,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<(JoinHandle<()>, Receiver<T>), Error> {
    let (done_tx, done_rx) = mpsc::channel();
    let handle = thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(f)).unwrap_or(panic_result);
            let _ = done_tx.send(result);
        })
        .map_err(|e| Error::OpenError(format!("could not start the Bluetooth thread: {e}")))?;
    Ok((handle, done_rx))
}

/// Wait up to `limit` for the worker's result; join it if it came (the
/// thread is then ending), otherwise leave the thread detached.
fn finish_within<T>(handle: JoinHandle<()>, done: &Receiver<T>, limit: Duration) -> Option<T> {
    match done.recv_timeout(limit) {
        Ok(result) => {
            let _ = handle.join();
            Some(result)
        }
        Err(_) => None,
    }
}

// ------------------------------------------------------------------- devices

/// Paired devices whose name passes `is_enophone_name`, with their objects.
/// Call on the thread that will use the objects.
fn paired_enophones() -> Vec<(HeadsetInfo, Retained<IOBluetoothDevice>)> {
    // SAFETY: class method with no arguments; returns an array of
    // IOBluetoothDevice objects or nil.
    let Some(paired) = (unsafe { IOBluetoothDevice::pairedDevices() }) else {
        return Vec::new();
    };
    paired
        .to_vec()
        .into_iter()
        .filter_map(|obj| obj.downcast::<IOBluetoothDevice>().ok())
        .filter_map(|device| {
            // SAFETY: plain getters on a device object.
            let (name, address, connected) = unsafe {
                (
                    device.name().to_string(),
                    device.addressString().map(|s| s.to_string()),
                    device.isConnected(),
                )
            };
            if !is_enophone_name(&name) {
                return None;
            }
            let info = HeadsetInfo {
                name,
                address: address?,
                connected,
            };
            Some((info, device))
        })
        .collect()
}

/// The device's saved service records (no SDP query is made).
fn saved_records(device: &IOBluetoothDevice) -> Vec<ServiceRecord> {
    // SAFETY: plain getter; returns an array of IOBluetoothSDPServiceRecord
    // objects or nil.
    let Some(services) = (unsafe { device.services() }) else {
        return Vec::new();
    };
    services
        .to_vec()
        .into_iter()
        .filter_map(|obj| obj.downcast::<IOBluetoothSDPServiceRecord>().ok())
        .map(|record| {
            let mut id: u8 = 0;
            // SAFETY: getters on a service record; `id` is a valid pointer
            // for the call.
            let (name, status) = unsafe {
                (
                    record
                        .getServiceName()
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                    record.getRFCOMMChannelID(&mut id),
                )
            };
            ServiceRecord {
                name,
                rfcomm_channel: (status == 0).then_some(id),
            }
        })
        .collect()
}

/// Paired devices whose name passes `is_enophone_name`.
///
/// The list is read on a short-lived thread named `open-eno-mac-list`:
/// whether `pairedDevices` may be called from any thread is not documented,
/// and this keeps every IOBluetooth call of this module on a thread of its
/// own. Fails with [`Error::OpenError`] if the thread gives no answer within
/// 5 s (the thread is then abandoned).
pub fn find_headsets() -> Result<Vec<HeadsetInfo>, Error> {
    let (handle, done) = spawn_worker(LIST_THREAD_NAME, None, || {
        Some(
            paired_enophones()
                .into_iter()
                .map(|(info, _)| info)
                .collect::<Vec<_>>(),
        )
    })?;
    match finish_within(handle, &done, LIST_LIMIT) {
        Some(Some(found)) => Ok(found),
        Some(None) => Err(Error::OpenError(
            "the Bluetooth thread panicked while listing paired devices".to_string(),
        )),
        None => Err(Error::OpenError(format!(
            "listing paired devices did not finish within {} s",
            LIST_LIMIT.as_secs()
        ))),
    }
}

// -------------------------------------------------------------------- worker

enum Command {
    /// Write [`START_BYTE`] once and answer.
    WriteStart(Sender<Result<(), Error>>),
    /// Close the channel and end the worker.
    Close,
}

/// Open `channel_id` per the readiness policy ([`next_wait`]). The channel is
/// accepted only when the open is confirmed: `rfcommChannelOpenComplete`
/// with status 0, or `isOpen()`. A failed or unconfirmed attempt's channel
/// object, if any, gets `closeChannel` and is moved to `retired` (its
/// callbacks are ignored from then on; it is kept alive until the worker
/// ends, so its address is not reused). Returns the channel and the number
/// of attempts that failed before it.
fn open_channel(
    device: &IOBluetoothDevice,
    delegate: &MacDelegate,
    channel_id: u8,
    began: Instant,
    retired: &mut Vec<Retained<IOBluetoothRFCOMMChannel>>,
) -> Result<(Retained<IOBluetoothRFCOMMChannel>, usize), Error> {
    let mut last = String::from("no open was tried");
    for attempt in 0.. {
        let Some(wait) = next_wait(attempt, began.elapsed()) else {
            return Err(Error::OpenError(format!(
                "RFCOMM channel {channel_id} did not open within {} s ({attempt} tries; last: {last})",
                OPEN_DEADLINE.as_secs()
            )));
        };
        pump(wait, || false);
        delegate.ivars().closed.store(false, Ordering::SeqCst);
        let mut channel: Option<Retained<IOBluetoothRFCOMMChannel>> = None;
        // SAFETY: `channel` is a valid out-pointer and the delegate
        // implements IOBluetoothRFCOMMChannelDelegate. The framework does not
        // retain the delegate; `release` keeps it alive (or leaks it) for as
        // long as any channel may call it.
        let ret = unsafe {
            device.openRFCOMMChannelSync_withChannelID_delegate(
                Some(&mut channel),
                channel_id,
                Some(delegate.as_any()),
            )
        };
        let outcome = match (&channel, ret) {
            (_, r) if r != 0 => Err(format!("open returned {}", io(r))),
            (None, _) => Err("open returned success but no channel object".to_string()),
            (Some(c), _) => {
                let limit = OPEN_DEADLINE
                    .saturating_sub(OPEN_MARGIN)
                    .saturating_sub(began.elapsed());
                // SAFETY (both closures): plain getter on the channel object.
                let confirmed = || delegate.open_status_of(c) == Some(0) || unsafe { c.isOpen() };
                pump(limit, || {
                    delegate.open_status_of(c).is_some() || unsafe { c.isOpen() }
                });
                match delegate.open_status_of(c) {
                    Some(s) if s != 0 => Err(format!("open completed with {}", io(s))),
                    _ if delegate.closed() => Err("the channel closed as it opened".to_string()),
                    _ if confirmed() => Ok(()),
                    _ => Err("the open was not confirmed in time".to_string()),
                }
            }
        };
        match outcome {
            Ok(()) => return Ok((channel.expect("checked above"), attempt)),
            Err(reason) => {
                if let Some(c) = channel.take() {
                    lock(&delegate.ivars().retired).push(channel_key(&c));
                    // SAFETY: closing a channel object this worker opened.
                    unsafe { c.closeChannel() };
                    retired.push(c);
                }
                last = reason;
            }
        }
    }
    unreachable!("the loop returns once next_wait gives None")
}

/// An open channel and what must outlive it.
struct Session {
    /// Released only by [`release`]; leaked on any other path.
    delegate: ManuallyDrop<Retained<MacDelegate>>,
    channel: Retained<IOBluetoothRFCOMMChannel>,
    retired: Vec<Retained<IOBluetoothRFCOMMChannel>>,
    /// Some open attempt failed: the framework may hold a channel object
    /// with this delegate that was never confirmed closed.
    had_failure: bool,
    // Held so the device object lives as long as its channel.
    _device: Retained<IOBluetoothDevice>,
}

fn connect(
    wanted: Option<&str>,
    data: Sender<Vec<u8>>,
    began: Instant,
) -> Result<(Session, String), Error> {
    let found = paired_enophones();
    let infos: Vec<HeadsetInfo> = found.iter().map(|(h, _)| h.clone()).collect();
    let chosen = choose_headset(&infos, wanted)?;
    let device = found
        .into_iter()
        .find(|(h, _)| h.address == chosen.address)
        .map(|(_, d)| d)
        .ok_or_else(|| Error::OpenError(format!("{} is no longer paired", chosen.name)))?;
    let channel_id = select_channel(&saved_records(&device))?;
    // Never dropped by unwinding: see `release`.
    let delegate = ManuallyDrop::new(MacDelegate::new(data));
    let mut retired = Vec::new();
    match open_channel(&device, &delegate, channel_id, began, &mut retired) {
        Ok((channel, failed_attempts)) => {
            let had_failure = failed_attempts > 0;
            Ok((
                Session {
                    delegate,
                    channel,
                    retired,
                    had_failure,
                    _device: device,
                },
                chosen.name,
            ))
        }
        Err(e) => {
            // At least one open was tried and none was confirmed closed.
            release(delegate, retired, false);
            Err(e)
        }
    }
}

/// The worker thread: connect, answer `opened`, then serve commands until
/// `Close` (or until the transport is gone, or the channel closes).
fn worker(
    wanted: Option<String>,
    began: Instant,
    opened: Sender<Result<String, Error>>,
    commands: Receiver<Command>,
    data: Sender<Vec<u8>>,
) -> Result<(), Error> {
    let session = match connect(wanted.as_deref(), data, began) {
        Ok((session, name)) => {
            // If `open` has given up, the command sender is gone and the
            // loop below closes the channel at once.
            let _ = opened.send(Ok(name));
            session
        }
        Err(e) => {
            let _ = opened.send(Err(e));
            return Ok(());
        }
    };
    drop(opened);
    let Session {
        delegate,
        channel,
        mut retired,
        had_failure,
        _device,
    } = session;
    // If anything below panics, the delegate is leaked (see `release`), but
    // its data sender must still be dropped so `read` sees the end. This
    // extra reference only delays the delegate's release; it never frees it
    // early, because the `ManuallyDrop` one is still held.
    let _end_data = EndDataOnDrop(Retained::clone(&*delegate));
    let mut written = false;
    'serve: loop {
        pump(SLICE, || delegate.closed());
        if delegate.closed() {
            // Closed by the headset or the system: nothing to close.
            retired.push(channel);
            release(delegate, retired, !had_failure);
            return Ok(());
        }
        loop {
            match commands.try_recv() {
                Ok(Command::WriteStart(reply)) => {
                    let result = if written {
                        Err(Error::OpenError(
                            "the start byte has already been written".to_string(),
                        ))
                    } else {
                        written = true;
                        let mut byte = [START_BYTE];
                        // SAFETY: a valid one-byte buffer for the duration of
                        // the call. The only write this module makes.
                        let ret = unsafe {
                            channel.writeSync_length(byte.as_mut_ptr().cast::<c_void>(), 1)
                        };
                        if ret == 0 {
                            Ok(())
                        } else {
                            Err(Error::Disconnected(format!(
                                "writing the start byte failed: {}",
                                io(ret)
                            )))
                        }
                    };
                    let _ = reply.send(result);
                }
                Ok(Command::Close) | Err(TryRecvError::Disconnected) => break 'serve,
                Err(TryRecvError::Empty) => break,
            }
        }
    }
    // SAFETY: closing the channel this worker opened. `closeChannel` only;
    // the baseband connection is left as it is.
    let ret = unsafe { channel.closeChannel() };
    let confirmed = pump(CLOSE_WAIT, || delegate.closed());
    retired.push(channel);
    release(delegate, retired, confirmed && !had_failure);
    if ret == 0 {
        Ok(())
    } else {
        Err(Error::Disconnected(format!(
            "closing the RFCOMM channel returned {}",
            io(ret)
        )))
    }
}

// ----------------------------------------------------------------- transport

/// A headset's RFCOMM data channel, opened directly through IOBluetooth.
///
/// The only write it can make is the start byte, once
/// ([`Transport::write_start_byte`]). Closed by [`Transport::close`] or on
/// drop. Holds only channel ends, the worker's join handle and plain data.
pub struct MacTransport {
    name: String,
    commands: Option<Sender<Command>>,
    data: Receiver<Vec<u8>>,
    /// The unread tail of the last block received.
    pending: Vec<u8>,
    pending_at: usize,
    worker: Option<JoinHandle<()>>,
    /// The worker's result, sent as it ends.
    done: Receiver<Result<(), Error>>,
    state: LinkState,
}

/// What the caller's side of a [`MacTransport`] knows about the link. Plain
/// data, kept apart from the worker so its rules can be tested alone.
#[derive(Debug, Default)]
struct LinkState {
    start_byte_written: bool,
    closed: bool,
    /// Why the link was given up (a start-byte write that timed out).
    failed: Option<String>,
}

impl LinkState {
    /// May `read` go on? `describe` names the link in messages.
    fn check_read(&self, describe: &str) -> Result<(), Error> {
        if self.closed {
            Err(Error::Disconnected(format!("{describe} is closed")))
        } else if let Some(reason) = &self.failed {
            Err(Error::Disconnected(reason.clone()))
        } else {
            Ok(())
        }
    }

    /// Claim the one start-byte write, or say why not. Once claimed, it is
    /// never given again, whatever the write's outcome.
    fn claim_write(&mut self, describe: &str) -> Result<(), Error> {
        if self.start_byte_written {
            return Err(Error::OpenError(
                "the start byte has already been written".to_string(),
            ));
        }
        self.check_read(describe)?;
        self.start_byte_written = true;
        Ok(())
    }

    /// Give the link up: later reads fail with `Disconnected`.
    fn fail(&mut self, reason: String) {
        self.failed.get_or_insert(reason);
    }
}

// `Transport` requires `Send`; it must hold without any `unsafe impl`.
const _: () = {
    const fn assert_send<T: Send>() {}
    assert_send::<MacTransport>()
};

impl MacTransport {
    /// Chooses the headset with `choose_headset` (by `address`, or the one
    /// paired enophone; of several, the only connected one), waits for the framework to be ready, and opens
    /// the channel `select_channel` picks from the saved service records.
    ///
    /// Returns within 15 s. Fails with [`Error::NoHeadset`] if no paired headset
    /// matches, [`Error::SeveralHeadsets`] if several do and none is singled
    /// out, and [`Error::OpenError`] if the channel rule refuses, or if no open is confirmed in
    /// that time. If the worker is still inside a framework call at 15 s, it
    /// is abandoned; it closes anything it opened if that call ever returns.
    pub fn open(address: Option<&str>) -> Result<MacTransport, Error> {
        let began = Instant::now();
        let wanted = address.map(str::to_string);
        let (opened_tx, opened_rx) = mpsc::channel();
        let (command_tx, command_rx) = mpsc::channel();
        let (data_tx, data_rx) = mpsc::channel();
        let panicked = Err(Error::Disconnected(
            "the Bluetooth thread panicked".to_string(),
        ));
        let (handle, done) = spawn_worker(WORKER_THREAD_NAME, panicked, move || {
            worker(wanted, began, opened_tx, command_rx, data_tx)
        })?;
        match opened_rx.recv_timeout(OPEN_DEADLINE.saturating_sub(began.elapsed())) {
            Ok(Ok(name)) => Ok(MacTransport {
                name,
                commands: Some(command_tx),
                data: data_rx,
                pending: Vec::new(),
                pending_at: 0,
                worker: Some(handle),
                done,
                state: LinkState::default(),
            }),
            Ok(Err(e)) => {
                // The worker returns right after answering.
                let _ = finish_within(handle, &done, CLOSE_LIMIT);
                Err(e)
            }
            Err(RecvTimeoutError::Timeout) => Err(Error::OpenError(format!(
                "the channel did not open within {} s",
                OPEN_DEADLINE.as_secs()
            ))),
            Err(RecvTimeoutError::Disconnected) => {
                let _ = finish_within(handle, &done, CLOSE_LIMIT);
                Err(Error::OpenError(
                    "the Bluetooth thread ended before the channel opened".to_string(),
                ))
            }
        }
    }

    /// Copy from the pending block into `buf`; returns the count.
    fn take_pending(&mut self, buf: &mut [u8]) -> usize {
        let tail = &self.pending[self.pending_at..];
        let n = tail.len().min(buf.len());
        buf[..n].copy_from_slice(&tail[..n]);
        self.pending_at += n;
        if self.pending_at == self.pending.len() {
            self.pending.clear();
            self.pending_at = 0;
        }
        n
    }
}

impl Transport for MacTransport {
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, Error> {
        self.state.check_read(&self.describe())?;
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pending.is_empty() {
            match self.data.recv_timeout(timeout) {
                Ok(block) => {
                    self.pending = block;
                    self.pending_at = 0;
                }
                Err(RecvTimeoutError::Timeout) => return Ok(0),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Error::Disconnected(format!(
                        "the RFCOMM channel of {} closed",
                        self.name
                    )))
                }
            }
        }
        let mut n = self.take_pending(buf);
        // Fill the rest from blocks already queued, without waiting. An
        // ended queue is reported by the next call.
        while n < buf.len() {
            match self.data.try_recv() {
                Ok(block) => {
                    self.pending = block;
                    self.pending_at = 0;
                    n += self.take_pending(&mut buf[n..]);
                }
                Err(_) => break,
            }
        }
        Ok(n)
    }

    /// Refuses a second call with [`Error::OpenError`], as
    /// `SerialTransport` does. The byte is written at most once.
    ///
    /// If the worker does not answer within 5 s, this returns
    /// [`Error::Disconnected`] and the transport is failed: the byte may or
    /// may not have been sent (the worker may still send it), later `read`
    /// calls return `Disconnected`, and no write is tried again.
    fn write_start_byte(&mut self) -> Result<(), Error> {
        let describe = self.describe();
        self.state.claim_write(&describe)?;
        let ended = || Error::Disconnected("the Bluetooth thread has ended".to_string());
        let (reply_tx, reply_rx) = mpsc::channel();
        self.commands
            .as_ref()
            .ok_or_else(ended)?
            .send(Command::WriteStart(reply_tx))
            .map_err(|_| ended())?;
        match reply_rx.recv_timeout(WRITE_WAIT) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                let reason = format!(
                    "writing the start byte did not finish within {} s; \
                     it may or may not have been sent",
                    WRITE_WAIT.as_secs()
                );
                self.state.fail(reason.clone());
                Err(Error::Disconnected(reason))
            }
            Err(RecvTimeoutError::Disconnected) => Err(ended()),
        }
    }

    /// Returns within 5 s. Unread data is discarded. If the worker has not
    /// finished closing the channel by then (a framework call that does not
    /// return), it is abandoned and the result is `Ok`: the transport is
    /// closed from the caller's side.
    fn close(&mut self) -> Result<(), Error> {
        if self.state.closed {
            return Ok(());
        }
        self.state.closed = true;
        self.pending.clear();
        self.pending_at = 0;
        if let Some(commands) = self.commands.take() {
            let _ = commands.send(Command::Close);
        }
        match self.worker.take() {
            None => Ok(()),
            Some(handle) => finish_within(handle, &self.done, CLOSE_LIMIT).unwrap_or(Ok(())),
        }
    }

    fn describe(&self) -> String {
        format!("{} (direct)", self.name)
    }
}

impl Drop for MacTransport {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    #[test]
    fn three_attempts_with_waits_of_one_two_and_four_seconds() {
        assert_eq!(next_wait(0, Duration::ZERO), Some(secs(1.0)));
        assert_eq!(next_wait(1, secs(1.1)), Some(secs(2.0)));
        assert_eq!(next_wait(2, secs(3.2)), Some(secs(4.0)));
        assert_eq!(next_wait(3, secs(7.3)), None);
        assert_eq!(next_wait(4, Duration::ZERO), None);
    }

    #[test]
    fn an_attempt_never_ends_past_the_deadline() {
        // Every attempt allowed leaves room for its wait and one open.
        for attempt in 0..5 {
            for tenths in 0..200 {
                let elapsed = secs(f64::from(tenths) / 10.0);
                if let Some(wait) = next_wait(attempt, elapsed) {
                    assert!(elapsed + wait + OPEN_ALLOWANCE <= OPEN_DEADLINE);
                }
            }
        }
        // Opens of 3 s, as observed when one failed: the third attempt would
        // end at about 16 s, so it is not made.
        let after_two = secs(1.0 + 3.0 + 2.0 + 3.0);
        assert_eq!(next_wait(2, after_two), None);
    }

    #[test]
    fn a_timed_out_write_fails_the_link() {
        let mut state = LinkState::default();
        assert_eq!(state.check_read("x (direct)"), Ok(()));
        assert_eq!(state.claim_write("x (direct)"), Ok(()));
        state.fail("write timed out".to_string());
        assert_eq!(
            state.check_read("x (direct)"),
            Err(Error::Disconnected("write timed out".to_string()))
        );
        // The one write is spent: refused as a second write.
        assert!(matches!(
            state.claim_write("x (direct)"),
            Err(Error::OpenError(_))
        ));
    }

    #[test]
    fn a_failed_or_closed_link_gives_no_write() {
        let mut failed = LinkState::default();
        failed.fail("gone".to_string());
        assert_eq!(
            failed.claim_write("x (direct)"),
            Err(Error::Disconnected("gone".to_string()))
        );
        assert!(!failed.start_byte_written);
        let mut closed = LinkState {
            closed: true,
            ..LinkState::default()
        };
        assert_eq!(
            closed.claim_write("x (direct)"),
            Err(Error::Disconnected("x (direct) is closed".to_string()))
        );
        assert!(!closed.start_byte_written);
        // A second write after a normal one is refused as SerialTransport does.
        let mut once = LinkState::default();
        assert_eq!(once.claim_write("x (direct)"), Ok(()));
        assert_eq!(
            once.claim_write("x (direct)"),
            Err(Error::OpenError(
                "the start byte has already been written".to_string()
            ))
        );
    }

    #[test]
    fn finish_within_gives_up_on_a_thread_that_does_not_end() {
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (handle, done) = spawn_worker("open-eno-test-stuck", (), move || {
            let _ = release_rx.recv();
        })
        .unwrap();
        let started = Instant::now();
        assert_eq!(
            finish_within(handle, &done, Duration::from_millis(200)),
            None
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        drop(release_tx);
    }

    #[test]
    fn finish_within_returns_the_result_and_a_panic_as_given() {
        let (handle, done) = spawn_worker("open-eno-test-ok", 0, || 7).unwrap();
        assert_eq!(
            finish_within(handle, &done, Duration::from_secs(5)),
            Some(7)
        );
        let (handle, done) = spawn_worker("open-eno-test-panic", -1, || -> i32 {
            panic!("test panic")
        })
        .unwrap();
        assert_eq!(
            finish_within(handle, &done, Duration::from_secs(5)),
            Some(-1)
        );
    }
}
