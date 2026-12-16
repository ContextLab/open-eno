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
//! Not yet run on a headset: whether IOBluetooth delivers the channel's
//! callbacks to a run loop on a thread other than the main one is not known.

use super::rules::{
    choose_headset, is_enophone_name, normalize_address, select_channel, HeadsetInfo, ServiceRecord,
};
use super::{Transport, START_BYTE};
use crate::error::Error;

use std::ffi::c_void;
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

/// Run-loop pumping before the first open. Provisional.
const FIRST_WAIT: Duration = Duration::from_millis(1000);
/// Each wait before a retry is this many times the one before it (1 s, 2 s,
/// 4 s, ...). Provisional.
const WAIT_GROWTH: u32 = 2;
/// Give up when the next wait would end later than this after `open` was
/// called. Provisional.
const OPEN_DEADLINE: Duration = Duration::from_secs(15);

/// The name of the worker thread.
pub const WORKER_THREAD_NAME: &str = "open-eno-mac";
/// Longest single run-loop slice; commands are served between slices.
const SLICE: Duration = Duration::from_millis(50);
/// How long, after `closeChannel`, the worker waits for the closed callback.
const CLOSE_WAIT: Duration = Duration::from_secs(5);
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

/// `choose_headset`'s messages list paired addresses. Keep only an address
/// the caller passed in; replace the others.
fn hide_addresses(e: Error, found: &[HeadsetInfo], wanted: Option<&str>) -> Error {
    let Error::OpenError(mut message) = e else {
        return e;
    };
    let wanted = wanted.and_then(|w| normalize_address(w).ok());
    for h in found {
        let same = normalize_address(&h.address).ok() == wanted && wanted.is_some();
        if !same {
            message = message.replace(&format!(" ({})", h.address), "");
            message = message.replace(&h.address, "<address>");
        }
    }
    Error::OpenError(message)
}

/// Paired devices whose name passes `is_enophone_name`.
///
/// The list is read on a short-lived thread named [`WORKER_THREAD_NAME`],
/// made the same way as a transport's worker: whether `pairedDevices` may be
/// called from any thread is not documented, and this keeps every
/// IOBluetooth call of this module on a thread of its own.
pub fn find_headsets() -> Result<Vec<HeadsetInfo>, Error> {
    let handle = thread::Builder::new()
        .name(WORKER_THREAD_NAME.to_string())
        .spawn(|| {
            paired_enophones()
                .into_iter()
                .map(|(info, _)| info)
                .collect::<Vec<_>>()
        })
        .map_err(|e| Error::OpenError(format!("could not start the Bluetooth thread: {e}")))?;
    handle
        .join()
        .map_err(|_| Error::OpenError("the Bluetooth thread panicked".to_string()))
}

// -------------------------------------------------------------------- worker

enum Command {
    /// Write [`START_BYTE`] once and answer.
    WriteStart(Sender<Result<(), Error>>),
    /// Close the channel and end the worker.
    Close,
}

/// Open `channel_id` per the readiness policy. A failed open's channel object,
/// if any, is closed and retired before the retry; retired objects are kept
/// in `retired` until the worker ends, so their addresses are not reused.
fn open_channel(
    device: &IOBluetoothDevice,
    delegate: &MacDelegate,
    channel_id: u8,
    began: Instant,
    retired: &mut Vec<Retained<IOBluetoothRFCOMMChannel>>,
) -> Result<Retained<IOBluetoothRFCOMMChannel>, Error> {
    let mut wait = FIRST_WAIT;
    let mut tries = 0;
    let mut last = String::from("no open was tried");
    loop {
        if began.elapsed() + wait > OPEN_DEADLINE {
            return Err(Error::OpenError(format!(
                "RFCOMM channel {channel_id} did not open within {} s ({tries} tries; last: {last})",
                OPEN_DEADLINE.as_secs()
            )));
        }
        pump(wait, || false);
        tries += 1;
        delegate.ivars().closed.store(false, Ordering::SeqCst);
        let mut channel: Option<Retained<IOBluetoothRFCOMMChannel>> = None;
        // SAFETY: `channel` is a valid out-pointer; the delegate implements
        // IOBluetoothRFCOMMChannelDelegate and outlives the channel (it lives
        // until the worker ends, after the channel is closed).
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
                let remaining = OPEN_DEADLINE.saturating_sub(began.elapsed());
                // SAFETY: plain getter.
                pump(remaining, || {
                    delegate.open_status_of(c).is_some() || unsafe { c.isOpen() }
                });
                match delegate.open_status_of(c) {
                    Some(s) if s != 0 => Err(format!("open completed with {}", io(s))),
                    _ if delegate.closed() => Err("the channel closed as it opened".to_string()),
                    _ => Ok(()),
                }
            }
        };
        match outcome {
            Ok(()) => return Ok(channel.expect("checked above")),
            Err(reason) => {
                if let Some(c) = channel.take() {
                    lock(&delegate.ivars().retired).push(channel_key(&c));
                    // SAFETY: closing a channel object this worker opened.
                    unsafe { c.closeChannel() };
                    retired.push(c);
                }
                last = reason;
                wait *= WAIT_GROWTH;
            }
        }
    }
}

/// Everything up to an open channel. Returns the channel's objects and the
/// headset's name.
struct Session {
    delegate: Retained<MacDelegate>,
    channel: Retained<IOBluetoothRFCOMMChannel>,
    retired: Vec<Retained<IOBluetoothRFCOMMChannel>>,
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
    let chosen = choose_headset(&infos, wanted).map_err(|e| hide_addresses(e, &infos, wanted))?;
    let device = found
        .into_iter()
        .find(|(h, _)| h.address == chosen.address)
        .map(|(_, d)| d)
        .ok_or_else(|| Error::OpenError(format!("{} is no longer paired", chosen.name)))?;
    let channel_id = select_channel(&saved_records(&device))?;
    let delegate = MacDelegate::new(data);
    let mut retired = Vec::new();
    match open_channel(&device, &delegate, channel_id, began, &mut retired) {
        Ok(channel) => Ok((
            Session {
                delegate,
                channel,
                retired,
                _device: device,
            },
            chosen.name,
        )),
        Err(e) => {
            delegate.end_data();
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
        retired,
        _device,
    } = session;
    let mut written = false;
    'serve: loop {
        pump(SLICE, || delegate.closed());
        if delegate.closed() {
            // Closed by the headset or the system: nothing to close.
            delegate.end_data();
            drop(retired);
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
    pump(CLOSE_WAIT, || delegate.closed());
    delegate.end_data();
    drop(retired);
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
    worker: Option<JoinHandle<Result<(), Error>>>,
    start_byte_written: bool,
    closed: bool,
}

// `Transport` requires `Send`; it must hold without any `unsafe impl`.
const _: () = {
    const fn assert_send<T: Send>() {}
    assert_send::<MacTransport>()
};

impl MacTransport {
    /// Chooses the headset with `choose_headset` (by `address`, or the only
    /// connected enophone), waits for the framework to be ready, and opens
    /// the channel `select_channel` picks from the saved service records.
    ///
    /// Fails with [`Error::OpenError`] if no headset can be chosen, if the
    /// channel rule refuses, or if the channel does not open by the deadline
    /// (15 s after the call, give or take one open attempt, which the
    /// framework itself bounds).
    pub fn open(address: Option<&str>) -> Result<MacTransport, Error> {
        let began = Instant::now();
        let wanted = address.map(str::to_string);
        let (opened_tx, opened_rx) = mpsc::channel();
        let (command_tx, command_rx) = mpsc::channel();
        let (data_tx, data_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name(WORKER_THREAD_NAME.to_string())
            .spawn(move || worker(wanted, began, opened_tx, command_rx, data_tx))
            .map_err(|e| Error::OpenError(format!("could not start the Bluetooth thread: {e}")))?;
        let opened = opened_rx.recv();
        match opened {
            Ok(Ok(name)) => Ok(MacTransport {
                name,
                commands: Some(command_tx),
                data: data_rx,
                pending: Vec::new(),
                pending_at: 0,
                worker: Some(handle),
                start_byte_written: false,
                closed: false,
            }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                let _ = handle.join();
                Err(Error::OpenError(
                    "the Bluetooth thread ended before the channel opened".to_string(),
                ))
            }
        }
    }

    fn closed_error(&self) -> Error {
        Error::Disconnected(format!("{} is closed", self.describe()))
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
        if self.closed {
            return Err(self.closed_error());
        }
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

    fn write_start_byte(&mut self) -> Result<(), Error> {
        if self.start_byte_written {
            return Err(Error::OpenError(
                "the start byte has already been written".to_string(),
            ));
        }
        if self.closed {
            return Err(self.closed_error());
        }
        // Set before writing: even a failed write is never tried again.
        self.start_byte_written = true;
        let ended = || Error::Disconnected("the Bluetooth thread has ended".to_string());
        let (reply_tx, reply_rx) = mpsc::channel();
        self.commands
            .as_ref()
            .ok_or_else(ended)?
            .send(Command::WriteStart(reply_tx))
            .map_err(|_| ended())?;
        match reply_rx.recv_timeout(WRITE_WAIT) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(Error::Disconnected(format!(
                "writing the start byte did not finish within {} s",
                WRITE_WAIT.as_secs()
            ))),
            Err(RecvTimeoutError::Disconnected) => Err(ended()),
        }
    }

    fn close(&mut self) -> Result<(), Error> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        self.pending.clear();
        self.pending_at = 0;
        if let Some(commands) = self.commands.take() {
            let _ = commands.send(Command::Close);
        }
        match self.worker.take().map(JoinHandle::join) {
            None => Ok(()),
            Some(Ok(result)) => result,
            Some(Err(_)) => Err(Error::Disconnected(
                "the Bluetooth thread panicked".to_string(),
            )),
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
