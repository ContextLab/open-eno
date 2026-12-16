//! A macOS-only probe of the enophone headset's RFCOMM data channel, opened
//! directly through Apple's IOBluetooth framework.
//!
//! ```text
//! cargo run --example rfcomm_probe -- list [--sdp-uuid HEX]
//! cargo run --example rfcomm_probe -- read --seconds N [--address XX-XX-XX-XX-XX-XX]
//!                                          [--close-connection] [--out FILE]
//!                                          [--channel 1] [--no-sdp | --sdp-uuid HEX]
//!                                          [--settle S] [--worker-thread]
//! ```
//!
//! `list` prints each paired device whose name contains `enophone`
//! (case-insensitive) and its service records; it opens no channel and writes
//! nothing. Each SDP query waits until the device's service list has really
//! been refreshed (its last-update date moves), and says whether it was;
//! `--sdp-uuid 1101` asks only for the Serial Port class. `read` opens the
//! channel named by the `SPP Dev` serial-port record (or, with `--channel 1`
//! and no such record, channel 1; see `select_channel`, which applies the
//! library's `open_eno::transport::rules::select_channel`; `--no-sdp` skips
//! the query and uses the saved records),
//! writes the start byte `0xAA` once, reads for N seconds, closes the channel
//! and reports what arrived. `--settle S` (0 to 60 seconds, default 0) pumps
//! the run loop for S seconds before the open. It exists because an open
//! issued right after program start fails: the framework's own Bluetooth
//! manager is not yet in its powered-on state, and the open returns
//! `0xe00002bc`.
//!
//! `--worker-thread` runs the whole `read` session (delegate creation,
//! run-loop pumping, SDP query, open, write, read, close) on a spawned
//! thread; the main thread only waits for it. Nothing Objective-C crosses
//! between the threads. It tests whether IOBluetooth delivers the RFCOMM
//! callbacks to a run loop on a thread other than the main one. The report
//! ends with how many run-loop slices found no input source on the run loop.
//!
//! Safety rules kept by this program: the only byte ever written to the
//! device is `0xAA`, once per run, and only in `read` (see
//! `write_start_byte`). No L2CAP, no GAIA, no channel other than the one the
//! `SPP Dev` record names, no pairing or unpairing, no device removal, no
//! power changes to the Bluetooth controller.
//!
//! Exit status: 0 if `read` decoded at least one whole packet, 1 if the
//! channel opened but no packet arrived, 3 if the open failed, 2 for usage
//! errors, if the worker thread could not be started or panicked, and on
//! systems other than macOS.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("rfcomm_probe: macOS only");
    std::process::exit(2);
}

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::run());
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
    use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker};
    use objc2_foundation::{NSArray, NSDate, NSDefaultRunLoopMode, NSRunLoop};
    use objc2_io_bluetooth::{
        IOBluetoothDevice, IOBluetoothDeviceAsyncCallbacks, IOBluetoothRFCOMMChannel,
        IOBluetoothRFCOMMChannelDelegate, IOBluetoothSDPServiceRecord, IOBluetoothSDPUUID,
    };

    use open_eno::packet::{parse_packet, Decoder, Event};
    use open_eno::transport::rules::{self, ServiceRecord};

    type IOReturn = i32;

    const SERIAL_PORT_CLASS: u16 = 0x1101;
    /// The only channel `--channel` accepts (see `select_channel`).
    const DATA_CHANNEL: u8 = 1;
    const DATA_SERVICE_NAME: &str = "SPP Dev";
    const START_BYTE: u8 = 0xAA;
    const NOT_READY: [u8; 10] = [0xFF, 0x01, 0x00, 0x02, 0x00, 0x0A, 0x10, 0x05, 0x01, 0x00];
    const PACKET_LEN: usize = 20;

    const EXIT_PACKETS: i32 = 0;
    const EXIT_NO_PACKET: i32 = 1;
    const EXIT_USAGE: i32 = 2;
    const EXIT_OPEN_FAILED: i32 = 3;

    // ---------------------------------------------------------------- output

    fn start() -> Instant {
        static START: OnceLock<Instant> = OnceLock::new();
        *START.get_or_init(Instant::now)
    }

    /// One line per step, prefixed with seconds since the program started.
    macro_rules! step {
        ($($arg:tt)*) => {
            println!("[{:8.3}] {}", start().elapsed().as_secs_f64(), format!($($arg)*))
        };
    }

    fn io_name(code: IOReturn) -> &'static str {
        match code as u32 {
            0x0000_0000 => "kIOReturnSuccess",
            0xe000_02bc => "kIOReturnError",
            0xe000_02bd => "kIOReturnNoMemory",
            0xe000_02be => "kIOReturnNoResources",
            0xe000_02bf => "kIOReturnIPCError",
            0xe000_02c0 => "kIOReturnNoDevice",
            0xe000_02c1 => "kIOReturnNotPrivileged",
            0xe000_02c2 => "kIOReturnBadArgument",
            0xe000_02c5 => "kIOReturnExclusiveAccess",
            0xe000_02c7 => "kIOReturnUnsupported",
            0xe000_02c9 => "kIOReturnInternalError",
            0xe000_02ca => "kIOReturnIOError",
            0xe000_02cd => "kIOReturnNotOpen",
            0xe000_02d2 => "kIOReturnStillOpen",
            0xe000_02d5 => "kIOReturnBusy",
            0xe000_02d6 => "kIOReturnTimeout",
            0xe000_02d7 => "kIOReturnOffline",
            0xe000_02d8 => "kIOReturnNotReady",
            0xe000_02d9 => "kIOReturnNotAttached",
            0xe000_02e2 => "kIOReturnNotPermitted",
            0xe000_02e3 => "kIOReturnNoPower",
            0xe000_02eb => "kIOReturnAborted",
            0xe000_02ed => "kIOReturnNotResponding",
            0xe000_02f0 => "kIOReturnNotFound",
            _ => "",
        }
    }

    fn io(code: IOReturn) -> String {
        let name = io_name(code);
        if name.is_empty() {
            format!("0x{:08x}", code as u32)
        } else {
            format!("0x{:08x} {name}", code as u32)
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    // -------------------------------------------------------------- delegate

    /// State the callbacks fill in. Everything runs on the thread that made
    /// the delegate (the main thread, or the worker with `--worker-thread`).
    #[derive(Default)]
    struct State {
        sdp_status: Cell<Option<IOReturn>>,
        open_status: Cell<Option<IOReturn>>,
        closed: Cell<bool>,
        /// Arrival time and length of each data callback.
        arrivals: RefCell<Vec<(Instant, usize)>>,
        bytes: RefCell<Vec<u8>>,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; ProbeDelegate does
        // not implement Drop.
        //
        // No `thread_kind`: the class takes NSObject's (any thread), so the
        // delegate can be made on the `--worker-thread` thread. Its ivars use
        // `Cell`/`RefCell`, so the delegate is neither `Send` nor `Sync` and
        // cannot leave the thread that made it.
        #[unsafe(super(NSObject))]
        #[name = "OpenEnoRfcommProbeDelegate"]
        #[ivars = State]
        struct ProbeDelegate;

        unsafe impl NSObjectProtocol for ProbeDelegate {}

        unsafe impl IOBluetoothDeviceAsyncCallbacks for ProbeDelegate {
            #[unsafe(method(remoteNameRequestComplete:status:))]
            fn remote_name_request_complete(
                &self,
                _device: Option<&IOBluetoothDevice>,
                status: IOReturn,
            ) {
                step!("callback remoteNameRequestComplete:status: {}", io(status));
            }

            #[unsafe(method(connectionComplete:status:))]
            fn connection_complete(&self, _device: Option<&IOBluetoothDevice>, status: IOReturn) {
                step!("callback connectionComplete:status: {}", io(status));
            }

            #[unsafe(method(sdpQueryComplete:status:))]
            fn sdp_query_complete(&self, _device: Option<&IOBluetoothDevice>, status: IOReturn) {
                step!("callback sdpQueryComplete:status: {}", io(status));
                self.ivars().sdp_status.set(Some(status));
            }
        }

        unsafe impl IOBluetoothRFCOMMChannelDelegate for ProbeDelegate {
            #[unsafe(method(rfcommChannelData:data:length:))]
            fn rfcomm_channel_data(
                &self,
                _channel: Option<&IOBluetoothRFCOMMChannel>,
                data: *mut c_void,
                length: usize,
            ) {
                let state = self.ivars();
                if state.arrivals.borrow().is_empty() {
                    step!("callback rfcommChannelData: first {length} bytes");
                }
                state.arrivals.borrow_mut().push((Instant::now(), length));
                if !data.is_null() && length > 0 {
                    // SAFETY: IOBluetooth passes a buffer of `length` bytes
                    // valid for the duration of this call.
                    let slice = unsafe { std::slice::from_raw_parts(data as *const u8, length) };
                    state.bytes.borrow_mut().extend_from_slice(slice);
                }
            }

            #[unsafe(method(rfcommChannelOpenComplete:status:))]
            fn rfcomm_channel_open_complete(
                &self,
                _channel: Option<&IOBluetoothRFCOMMChannel>,
                status: IOReturn,
            ) {
                step!("callback rfcommChannelOpenComplete:status: {}", io(status));
                self.ivars().open_status.set(Some(status));
            }

            #[unsafe(method(rfcommChannelClosed:))]
            fn rfcomm_channel_closed(&self, _channel: Option<&IOBluetoothRFCOMMChannel>) {
                step!("callback rfcommChannelClosed:");
                self.ivars().closed.set(true);
            }
        }
    );

    impl ProbeDelegate {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(State::default());
            // SAFETY: NSObject's init.
            unsafe { msg_send![super(this), init] }
        }

        fn as_any(&self) -> &AnyObject {
            self.as_ref()
        }
    }

    /// Run-loop slices pumped, and those in which the run loop had no input
    /// source (`runMode:beforeDate:` returned NO), for the report.
    static SLICES: AtomicUsize = AtomicUsize::new(0);
    static EMPTY_SLICES: AtomicUsize = AtomicUsize::new(0);

    /// Pump the current thread's run loop in short slices until `done()` or
    /// `limit`. Returns whether `done()` became true.
    fn run_loop_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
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
            let slice = (end - now).min(Duration::from_millis(50));
            let date = NSDate::dateWithTimeIntervalSinceNow(slice.as_secs_f64());
            // SAFETY: the default mode is a valid run-loop mode.
            let ran = run_loop.runMode_beforeDate(unsafe { NSDefaultRunLoopMode }, &date);
            SLICES.fetch_add(1, Ordering::Relaxed);
            if !ran {
                EMPTY_SLICES.fetch_add(1, Ordering::Relaxed);
                // No input sources on the run loop: nothing can arrive, but
                // keep to the time limit without spinning.
                std::thread::sleep(slice);
            }
        }
    }

    // --------------------------------------------------------------- devices

    fn ns_string(s: Option<Retained<objc2_foundation::NSString>>) -> String {
        s.map(|s| s.to_string()).unwrap_or_default()
    }

    fn enophones() -> Vec<Retained<IOBluetoothDevice>> {
        // SAFETY: plain class method returning an array of devices.
        let paired = unsafe { IOBluetoothDevice::pairedDevices() };
        let Some(paired) = paired else {
            step!("pairedDevices returned nil");
            return Vec::new();
        };
        step!("pairedDevices: {} paired device(s)", paired.count());
        paired
            .to_vec()
            .into_iter()
            .filter_map(|obj| obj.downcast::<IOBluetoothDevice>().ok())
            .filter(|d| {
                // SAFETY: plain getter.
                let name = unsafe { d.name() }.to_string();
                name.to_lowercase().contains("enophone")
            })
            .collect()
    }

    fn describe(device: &IOBluetoothDevice) -> (String, String) {
        // SAFETY: plain getters.
        unsafe { (device.name().to_string(), ns_string(device.addressString())) }
    }

    fn normalize_address(a: &str) -> String {
        a.chars()
            .filter(|c| c.is_ascii_hexdigit())
            .collect::<String>()
            .to_lowercase()
    }

    /// One service record as read from the device.
    struct Record {
        name: String,
        serial_port: bool,
        channel: Option<u8>,
        channel_status: IOReturn,
    }

    fn records(device: &IOBluetoothDevice) -> Vec<Record> {
        let spp_array = uuid_array(SERIAL_PORT_CLASS);
        // SAFETY: plain getter.
        let Some(services) = (unsafe { device.services() }) else {
            return Vec::new();
        };
        services
            .to_vec()
            .into_iter()
            .filter_map(|obj| obj.downcast::<IOBluetoothSDPServiceRecord>().ok())
            .map(|rec| {
                let mut id: u8 = 0;
                // SAFETY: getters on a service record; `id` is a valid
                // pointer for the call; the array holds IOBluetoothSDPUUIDs.
                unsafe {
                    let name = ns_string(rec.getServiceName());
                    let serial_port = spp_array
                        .as_deref()
                        .is_some_and(|a| rec.hasServiceFromArray(Some(a)));
                    let status = rec.getRFCOMMChannelID(&mut id);
                    Record {
                        name,
                        serial_port,
                        channel: (status == 0).then_some(id),
                        channel_status: status,
                    }
                }
            })
            .collect()
    }

    fn print_record(r: &Record) {
        let channel = match r.channel {
            Some(c) => format!("RFCOMM channel {c}"),
            None => format!("no RFCOMM channel ({})", io(r.channel_status)),
        };
        step!(
            "  service {:?}: serial port class 0x1101: {}; {}",
            r.name,
            if r.serial_port { "yes" } else { "no" },
            channel
        );
    }

    /// Seconds since 1970 of the device's last service-list update, if any.
    fn last_services_update(device: &IOBluetoothDevice) -> Option<f64> {
        // SAFETY: plain getter.
        unsafe { device.getLastServicesUpdate() }.map(|d| d.timeIntervalSince1970())
    }

    fn describe_last_update(device: &IOBluetoothDevice) -> String {
        // SAFETY: plain getter.
        match unsafe { device.getLastServicesUpdate() } {
            Some(d) => format!(
                "{} ({:.1} s ago)",
                d.description(),
                -d.timeIntervalSinceNow()
            ),
            None => "never".to_string(),
        }
    }

    fn uuid_array(uuid16: u16) -> Option<Retained<NSArray>> {
        // SAFETY: class method with a scalar argument.
        let uuid = unsafe { IOBluetoothSDPUUID::uuid16(uuid16) };
        uuid.map(|u| {
            let any: Retained<AnyObject> = u.into_super().into_super().into();
            NSArray::from_retained_slice(&[any])
        })
    }

    /// Ask the device for its services (all of them, or only those with the
    /// given 16-bit class UUID). After the call returns, pump the run loop
    /// until both the completion callback has fired and the device's
    /// last-services-update date has moved past its value before the query,
    /// up to 15 s; then say whether the service list is fresh or stale.
    fn sdp_query(device: &IOBluetoothDevice, delegate: &ProbeDelegate, uuid16: Option<u16>) {
        let state = delegate.ivars();
        state.sdp_status.set(None);
        let before = last_services_update(device);
        // SAFETY: plain getter.
        if let Some(d) = unsafe { device.getLastServicesUpdate() } {
            if -d.timeIntervalSinceNow() < 1.0 {
                step!(
                    "note: the last-update date is within 1 s of now before the query; \
                     it may track the current time and cannot show freshness alone"
                );
            }
        }
        step!(
            "last service update before the query: {}",
            describe_last_update(device)
        );
        let ret = match uuid16 {
            Some(u) => {
                let Some(array) = uuid_array(u) else {
                    step!("IOBluetoothSDPUUID uuid16:0x{u:04x} returned nil; no query made");
                    return;
                };
                // SAFETY: the target implements sdpQueryComplete:status: and
                // lives for the whole call; the array holds one
                // IOBluetoothSDPUUID.
                let ret =
                    unsafe { device.performSDPQuery_uuids(Some(delegate.as_any()), Some(&array)) };
                step!("performSDPQuery:uuids:[0x{u:04x}]: {}", io(ret));
                ret
            }
            None => {
                // SAFETY: as above.
                let ret = unsafe { device.performSDPQuery(Some(delegate.as_any())) };
                step!("performSDPQuery: {}", io(ret));
                ret
            }
        };
        if ret != 0 {
            step!(
                "service list not refreshed; last update {}",
                describe_last_update(device)
            );
            return;
        }
        let refreshed = || match (before, last_services_update(device)) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(b), Some(a)) => a > b,
        };
        run_loop_until(Duration::from_secs(15), || {
            state.sdp_status.get().is_some() && refreshed()
        });
        let status = state.sdp_status.get();
        match status {
            Some(st) => step!("sdpQueryComplete:status: received ({})", io(st)),
            None => step!("sdpQueryComplete:status: not received within 15 s"),
        }
        // The list counts as fresh only if the query completed successfully
        // AND the last-update date moved. On this Mac the date was once seen
        // to equal the current time even with no completion, so the date
        // alone proves nothing.
        if status == Some(0) && refreshed() {
            // SAFETY: plain getter.
            let ago = unsafe { device.getLastServicesUpdate() }
                .map(|d| -d.timeIntervalSinceNow())
                .unwrap_or(f64::NAN);
            step!("service list fresh: updated {ago:.3} s ago");
        } else {
            step!(
                "service list not refreshed (completion {}, date moved {}); last update {}",
                if status == Some(0) {
                    "ok"
                } else {
                    "missing or failed"
                },
                refreshed(),
                describe_last_update(device)
            );
        }
    }

    // ------------------------------------------------------------- commands

    fn list(sdp_uuid: Option<u16>) -> i32 {
        let devices = enophones();
        if devices.is_empty() {
            step!("no paired device whose name contains \"enophone\"");
            return EXIT_USAGE;
        }
        let delegate = ProbeDelegate::new();
        for device in &devices {
            let (name, address) = describe(device);
            // SAFETY: plain getter.
            let connected = unsafe { device.isConnected() };
            step!("device {name:?} address {address} isConnected {connected}");
            sdp_query(device, &delegate, sdp_uuid);
            let recs = records(device);
            step!("{} service record(s)", recs.len());
            for r in &recs {
                print_record(r);
            }
        }
        0
    }

    /// The only function in this program that writes to the device: it writes
    /// the single start byte 0xAA. Nothing else may write to the device.
    fn write_start_byte(channel: &IOBluetoothRFCOMMChannel) -> IOReturn {
        let mut byte = [START_BYTE];
        // SAFETY: a valid one-byte buffer for the duration of the call.
        unsafe { channel.writeSync_length(byte.as_mut_ptr().cast::<c_void>(), 1) }
    }

    struct ReadArgs {
        seconds: f64,
        address: Option<String>,
        close_connection: bool,
        out: Option<String>,
        /// `--channel 1`: the explicit data-channel override.
        channel: Option<u8>,
        no_sdp: bool,
        sdp_uuid: Option<u16>,
        /// `--settle S`: seconds to pump the run loop before the open, so the
        /// framework's own Bluetooth manager can reach its powered-on state.
        settle: f64,
        /// `--worker-thread`: run the session on a spawned thread.
        worker_thread: bool,
    }

    fn parse_uuid16(v: &str) -> Result<u16, String> {
        let t = v.trim_start_matches("0x").trim_start_matches("0X");
        u16::from_str_radix(t, 16)
            .map_err(|_| format!("bad --sdp-uuid {v:?} (16-bit hex, e.g. 1101)"))
    }

    fn parse_list_args(args: &[String]) -> Result<Option<u16>, String> {
        match args {
            [] => Ok(None),
            [flag, v] if flag == "--sdp-uuid" => parse_uuid16(v).map(Some),
            _ => Err(format!("unexpected list arguments {args:?}")),
        }
    }

    fn parse_read_args(args: &[String]) -> Result<ReadArgs, String> {
        let mut seconds = None;
        let mut address = None;
        let mut close_connection = false;
        let mut out = None;
        let mut channel = None;
        let mut no_sdp = false;
        let mut sdp_uuid = None;
        let mut settle = 0.0;
        let mut worker_thread = false;
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--seconds" => {
                    let v = it.next().ok_or("--seconds needs a value")?;
                    let s: f64 = v.parse().map_err(|_| format!("bad --seconds {v:?}"))?;
                    if !(s > 0.0 && s.is_finite()) {
                        return Err(format!("bad --seconds {v:?}"));
                    }
                    seconds = Some(s);
                }
                "--address" => address = Some(it.next().ok_or("--address needs a value")?.clone()),
                "--close-connection" => close_connection = true,
                "--out" => out = Some(it.next().ok_or("--out needs a value")?.clone()),
                "--channel" => {
                    let v = it.next().ok_or("--channel needs a value")?;
                    // Only 1 is accepted; see `select_channel`.
                    if v != "1" {
                        return Err(format!("--channel accepts only 1, not {v:?}"));
                    }
                    channel = Some(DATA_CHANNEL);
                }
                "--no-sdp" => no_sdp = true,
                "--worker-thread" => worker_thread = true,
                "--settle" => {
                    let v = it.next().ok_or("--settle needs a value")?;
                    let s: f64 = v.parse().map_err(|_| format!("bad --settle {v:?}"))?;
                    if !(0.0..=60.0).contains(&s) {
                        return Err(format!("bad --settle {v:?}"));
                    }
                    settle = s;
                }
                "--sdp-uuid" => {
                    sdp_uuid = Some(parse_uuid16(it.next().ok_or("--sdp-uuid needs a value")?)?)
                }
                other => return Err(format!("unknown option {other:?}")),
            }
        }
        Ok(ReadArgs {
            seconds: seconds.ok_or("read needs --seconds N")?,
            address,
            close_connection,
            out,
            channel,
            no_sdp,
            sdp_uuid,
            settle,
            worker_thread,
        })
        .and_then(|a| {
            if a.no_sdp && a.sdp_uuid.is_some() {
                Err("--no-sdp and --sdp-uuid exclude each other".to_string())
            } else {
                Ok(a)
            }
        })
    }

    /// Choose the RFCOMM channel to open, and say which rule chose it.
    ///
    /// The channel and the refusal of channel 2 and of any GAIA record's
    /// channel come from the library's `rules::select_channel`. This probe
    /// adds its own, stricter refusals around it:
    /// 1. A record named `SPP Dev` with the Serial Port class 0x1101 and an
    ///    RFCOMM channel id: its channel. Refused if `--channel 1` was also
    ///    given and differs.
    /// 2. Otherwise, only with `--channel 1`: channel 1, the data channel
    ///    observed live on this device and used by the vendor's app and
    ///    BrainFlow. 1 is the only value accepted (enforced in
    ///    `parse_read_args`).
    /// 3. Otherwise refuse; never a guessed channel. And refuse if the
    ///    library's rule picks a channel other than the one rule 1 or 2
    ///    names (it would if an `SPP Dev` record without the class 0x1101
    ///    named another channel).
    fn select_channel(recs: &[Record], flag: Option<u8>) -> Result<(u8, String), String> {
        let spp = recs
            .iter()
            .find(|r| r.name.trim() == DATA_SERVICE_NAME && r.serial_port)
            .and_then(|r| r.channel);
        let (wanted, rule) = match (spp, flag) {
            (Some(c), Some(f)) if c != f => {
                return Err(format!(
                    "the {DATA_SERVICE_NAME:?} record names channel {c} but --channel {f} was given; refusing"
                ))
            }
            (Some(c), _) => (
                c,
                format!(
                    "rule 1: the {DATA_SERVICE_NAME:?} record with class 0x1101 names channel {c}"
                ),
            ),
            (None, Some(f)) => {
                assert_eq!(f, DATA_CHANNEL, "only channel 1 may be given");
                (
                    f,
                    format!("rule 2: --channel {f} override (no {DATA_SERVICE_NAME:?} record)"),
                )
            }
            (None, None) => {
                return Err(format!(
                    "no {DATA_SERVICE_NAME:?} record with class 0x1101 and an RFCOMM channel, \
                     and no --channel 1; refusing to open anything"
                ))
            }
        };
        let service_records: Vec<ServiceRecord> = recs
            .iter()
            .map(|r| ServiceRecord {
                name: r.name.clone(),
                rfcomm_channel: r.channel,
            })
            .collect();
        let chosen = rules::select_channel(&service_records).map_err(|e| e.to_string())?;
        if chosen != wanted {
            return Err(format!(
                "the library's channel rule chose channel {chosen}, not channel {wanted} ({rule}); refusing"
            ));
        }
        Ok((
            chosen,
            format!("{rule}; accepted by rules::select_channel (not 2, no GAIA record has it)"),
        ))
    }

    fn read(args: ReadArgs) -> i32 {
        step!(
            "session on thread {:?} (main thread: {})",
            std::thread::current().name().unwrap_or("unnamed"),
            MainThreadMarker::new().is_some()
        );
        let mut devices = enophones();
        if let Some(want) = &args.address {
            let want = normalize_address(want);
            devices.retain(|d| normalize_address(&describe(d).1) == want);
        }
        let device = match devices.len() {
            0 => {
                step!("no matching paired enophone device");
                return EXIT_USAGE;
            }
            1 => devices.remove(0),
            n => {
                step!("{n} matching devices; choose one with --address:");
                for d in &devices {
                    let (name, address) = describe(d);
                    step!("  {name:?} {address}");
                }
                return EXIT_USAGE;
            }
        };
        let (name, address) = describe(&device);
        let delegate = ProbeDelegate::new();
        let state = delegate.ivars();

        // SAFETY: plain getter.
        let connected = unsafe { device.isConnected() };
        step!("device {name:?} address {address} isConnected {connected}");
        if !connected {
            // SAFETY: opens the baseband connection; writes no data.
            let ret = unsafe { device.openConnection() };
            step!("openConnection: {}", io(ret));
        }

        if args.no_sdp {
            step!(
                "SDP query skipped (--no-sdp); using saved records, last update {}",
                describe_last_update(&device)
            );
        } else {
            sdp_query(&device, &delegate, args.sdp_uuid);
        }
        let recs = records(&device);
        step!("{} service record(s)", recs.len());
        for r in &recs {
            print_record(r);
        }
        let channel_id = match select_channel(&recs, args.channel) {
            Ok((c, rule)) => {
                step!("channel {c} selected by {rule}");
                c
            }
            Err(e) => {
                step!("{e}");
                return EXIT_OPEN_FAILED;
            }
        };

        // SAFETY: plain getter.
        let connected = unsafe { device.isConnected() };
        if args.settle > 0.0 {
            run_loop_until(Duration::from_secs_f64(args.settle), || false);
            step!(
                "waited {} s on the run loop before the open (--settle)",
                args.settle
            );
        }
        step!("isConnected {connected} (before the open)");
        // Open the channel on the main thread with the delegate.
        let mut channel: Option<Retained<IOBluetoothRFCOMMChannel>> = None;
        // SAFETY: the delegate implements IOBluetoothRFCOMMChannelDelegate and
        // lives until the end of this function, after the channel is closed.
        let open_ret = unsafe {
            device.openRFCOMMChannelSync_withChannelID_delegate(
                Some(&mut channel),
                channel_id,
                Some(delegate.as_any()),
            )
        };
        step!(
            "openRFCOMMChannelSync:withChannelID:{channel_id}:delegate: {} (channel object: {})",
            io(open_ret),
            if channel.is_some() { "yes" } else { "no" }
        );
        if open_ret == 0
            && state.open_status.get().is_none()
            && !run_loop_until(Duration::from_secs(10), || {
                state.open_status.get().is_some()
            })
        {
            step!("rfcommChannelOpenComplete:status: not received within 10 s");
        }
        // SAFETY: plain getter.
        let is_open = channel.as_ref().is_some_and(|c| unsafe { c.isOpen() });
        step!("channel isOpen {is_open}");
        let opened =
            open_ret == 0 && state.open_status.get().is_none_or(|s| s == 0) && channel.is_some();

        let mut write_time = None;
        if opened {
            let ch = channel.as_ref().expect("checked above");
            let t = Instant::now();
            let ret = write_start_byte(ch);
            write_time = Some(t);
            step!("writeSync:length: 1 byte 0xAA: {}", io(ret));
            step!("reading for {} s", args.seconds);
            run_loop_until(Duration::from_secs_f64(args.seconds), || false);
            step!(
                "read period over: {} bytes so far",
                state.bytes.borrow().len()
            );
        } else {
            step!("channel did not open; nothing written");
        }

        if let Some(ch) = &channel {
            // SAFETY: closing a channel this program opened.
            let ret = unsafe { ch.closeChannel() };
            step!("closeChannel: {}", io(ret));
            if !run_loop_until(Duration::from_secs(5), || state.closed.get()) {
                step!("rfcommChannelClosed: not received within 5 s");
            }
        }
        // SAFETY: plain getter.
        let connected = unsafe { device.isConnected() };
        step!("isConnected {connected} (after the channel close)");
        if args.close_connection {
            // SAFETY: closes the baseband connection; writes no data.
            let ret = unsafe { device.closeConnection() };
            step!("closeConnection: {}", io(ret));
            // SAFETY: plain getter.
            let connected = unsafe { device.isConnected() };
            step!("isConnected {connected} (after closeConnection)");
        }

        let bytes = state.bytes.borrow();
        let arrivals = state.arrivals.borrow();
        report(&bytes, &arrivals, write_time);
        step!(
            "run-loop slices with no input source on this thread's run loop: {} of {}",
            EMPTY_SLICES.load(Ordering::Relaxed),
            SLICES.load(Ordering::Relaxed)
        );
        if let Some(path) = &args.out {
            match std::fs::write(path, &*bytes) {
                Ok(()) => step!("saved {} raw bytes to {path}", bytes.len()),
                Err(e) => step!("could not write {path}: {e}"),
            }
        }

        if !opened {
            EXIT_OPEN_FAILED
        } else if count_whole_packets(&bytes) > 0 {
            EXIT_PACKETS
        } else {
            EXIT_NO_PACKET
        }
    }

    /// Whole valid 20-byte packets found anywhere in the bytes (resyncing one
    /// byte at a time), independent of the decoder's start-up hold-back.
    fn count_whole_packets(bytes: &[u8]) -> usize {
        let mut n = 0;
        let mut i = 0;
        while i + PACKET_LEN <= bytes.len() {
            let w: &[u8; PACKET_LEN] = bytes[i..i + PACKET_LEN].try_into().expect("20 bytes");
            if parse_packet(w).is_some() {
                n += 1;
                i += PACKET_LEN;
            } else {
                i += 1;
            }
        }
        n
    }

    fn report(bytes: &[u8], arrivals: &[(Instant, usize)], write_time: Option<Instant>) {
        step!("total bytes: {}", bytes.len());
        match write_time {
            Some(w) => {
                let first_second: usize = arrivals
                    .iter()
                    .filter(|(t, _)| *t <= w + Duration::from_secs(1))
                    .map(|(_, n)| n)
                    .sum();
                step!("bytes in the first second after the write: {first_second}");
                match arrivals.first() {
                    Some((t, _)) if *t >= w => {
                        step!(
                            "time from the write to the first byte: {:.1} ms",
                            (*t - w).as_secs_f64() * 1e3
                        )
                    }
                    Some((t, _)) => step!(
                        "first byte arrived {:.1} ms before the write",
                        (w - *t).as_secs_f64() * 1e3
                    ),
                    None => step!("time from the write to the first byte: no byte arrived"),
                }
            }
            None => step!("no write was made"),
        }
        let mut decoder = Decoder::new();
        let mut events = decoder.push(bytes);
        events.extend(decoder.finish());
        let emitted = events
            .iter()
            .filter(|e| matches!(e, Event::Sample(_)))
            .count();
        step!(
            "decoder: samples {} (emitted {emitted}), lost {}, framing errors {}; whole packets {}",
            decoder.samples(),
            decoder.lost(),
            decoder.framing_errors(),
            count_whole_packets(bytes)
        );
        step!(
            "bytes are exactly the ten \"not ready\" bytes {}: {}",
            hex(&NOT_READY),
            if bytes == NOT_READY { "yes" } else { "no" }
        );
        if !bytes.is_empty() {
            let head = &bytes[..bytes.len().min(40)];
            step!("first bytes: {}", hex(head));
        }
    }

    fn usage() -> i32 {
        eprintln!(
            "usage: rfcomm_probe list [--sdp-uuid HEX]\n       rfcomm_probe read --seconds N \
             [--address XX-XX-XX-XX-XX-XX] [--close-connection] [--out FILE]\n                \
             [--channel 1] [--no-sdp | --sdp-uuid HEX] [--settle S] [--worker-thread]"
        );
        EXIT_USAGE
    }

    /// `read --worker-thread`: the whole session runs on a spawned thread;
    /// this (main) thread only joins it. Only the arguments go in and only
    /// the exit status comes out.
    fn read_on_worker(args: ReadArgs) -> i32 {
        let spawned = std::thread::Builder::new()
            .name("rfcomm_probe worker".to_string())
            .spawn(move || read(args));
        match spawned {
            Err(e) => {
                step!("could not start the worker thread: {e}");
                EXIT_USAGE
            }
            Ok(handle) => handle.join().unwrap_or_else(|_| {
                step!("the worker thread panicked");
                EXIT_USAGE
            }),
        }
    }

    pub fn run() -> i32 {
        start();
        if MainThreadMarker::new().is_none() {
            eprintln!("rfcomm_probe must run on the main thread");
            return EXIT_USAGE;
        }
        let args: Vec<String> = std::env::args().skip(1).collect();
        match args.first().map(String::as_str) {
            Some("list") => match parse_list_args(&args[1..]) {
                Ok(u) => list(u),
                Err(e) => {
                    eprintln!("rfcomm_probe: {e}");
                    usage()
                }
            },
            Some("read") => match parse_read_args(&args[1..]) {
                Ok(a) if a.worker_thread => read_on_worker(a),
                Ok(a) => read(a),
                Err(e) => {
                    eprintln!("rfcomm_probe: {e}");
                    usage()
                }
            },
            _ => usage(),
        }
    }
}
