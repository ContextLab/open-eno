//! A test harness that plays bytes captured from the headset through a real
//! OS pseudo-terminal, so the library opens and reads an actual serial device
//! node. It is not a stand-in for any part of the library: everything the
//! library does to the port (open, termios, reads, writes, close) happens for
//! real.
//!
//! The device waits for one byte from the library and checks that it is the
//! start byte `0xAA`. Then it plays its bytes exactly as given, 20 bytes
//! (one packet) every 4 ms, which is the headset's 250 packets a second, and
//! goes silent with the port left open. Every byte the library writes is
//! kept; a byte other than `0xAA`, or any second byte, is a violation that
//! fails the test (see [`PtyDevice::check`], also run on drop).

use std::os::fd::{AsFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::fcntl::{fcntl, FcntlArg, FdFlag, OFlag};
use nix::pty::openpty;
use nix::sys::termios::{cfmakeraw, tcgetattr, tcsetattr, SetArg};

/// The one byte the library may write.
pub const START_BYTE: u8 = 0xAA;
/// What the headset's pairing-mode channel answers ("device not ready").
pub const NOT_READY: [u8; 10] = [0xFF, 0x01, 0x00, 0x02, 0x00, 0x0A, 0x10, 0x05, 0x01, 0x00];
/// Bytes played per step: one packet.
pub const STEP_BYTES: usize = 20;
/// Time between steps: 250 packets a second.
pub const STEP: Duration = Duration::from_millis(4);

struct Shared {
    master: Mutex<Option<OwnedFd>>,
    /// Every byte the library has written.
    received: Mutex<Vec<u8>>,
    /// Every byte played so far.
    played: Mutex<Vec<u8>>,
    /// When the last byte was played (set once everything was played).
    finished_at: Mutex<Option<Instant>>,
    /// The first thing the library did wrong, if anything.
    violation: Mutex<Option<String>>,
    stop: AtomicBool,
}

impl Shared {
    /// Move every byte the library has written into `received`, noting a
    /// violation if it is not exactly one `0xAA`.
    fn drain(&self) {
        let master = self.master.lock().unwrap();
        let Some(fd) = master.as_ref() else { return };
        let mut received = self.received.lock().unwrap();
        let mut buf = [0u8; 256];
        loop {
            match nix::unistd::read(fd.as_fd(), &mut buf) {
                Ok(0) => break,
                Ok(n) => received.extend_from_slice(&buf[..n]),
                // EAGAIN: nothing more queued. EIO: the slave side is not open.
                Err(_) => break,
            }
        }
        let wrong = match received.as_slice() {
            [] | [START_BYTE] => None,
            [first, ..] if *first != START_BYTE => {
                Some(format!("the first byte written was {first:#04x}, not 0xaa"))
            }
            more => Some(format!(
                "the library wrote {} bytes, not one: {more:02x?}",
                more.len()
            )),
        };
        if let Some(wrong) = wrong {
            self.violation.lock().unwrap().get_or_insert(wrong);
        }
    }

    /// Write all of `bytes` to the master, waiting while the pty is full.
    /// Returns false if the device was stopped first.
    fn play(&self, bytes: &[u8]) -> bool {
        let mut off = 0;
        while off < bytes.len() {
            if self.stop.load(Ordering::SeqCst) {
                return false;
            }
            let result = {
                let master = self.master.lock().unwrap();
                match master.as_ref() {
                    Some(fd) => nix::unistd::write(fd, &bytes[off..]),
                    None => return false,
                }
            };
            match result {
                Ok(n) => {
                    self.played
                        .lock()
                        .unwrap()
                        .extend_from_slice(&bytes[off..off + n]);
                    off += n;
                }
                Err(Errno::EAGAIN) => {
                    self.drain();
                    thread::sleep(Duration::from_millis(1));
                }
                Err(e) => panic!("pty master write failed: {e}"),
            }
        }
        true
    }
}

/// A pseudo-terminal that behaves like the headset's serial port.
pub struct PtyDevice {
    path: String,
    shared: Arc<Shared>,
    slave: Mutex<Option<OwnedFd>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl PtyDevice {
    /// Plays all of `bytes` after the start byte, then goes silent.
    pub fn playing(bytes: Vec<u8>) -> PtyDevice {
        Self::start(bytes)
    }

    /// Plays the first `n` of `bytes` after the start byte, then goes silent
    /// (a link that drops).
    pub fn playing_until(mut bytes: Vec<u8>, n: usize) -> PtyDevice {
        bytes.truncate(n);
        Self::start(bytes)
    }

    /// Answers the start byte with the 10 "not ready" bytes, then is silent.
    pub fn not_ready() -> PtyDevice {
        Self::start(NOT_READY.to_vec())
    }

    /// Never sends a byte.
    pub fn silent() -> PtyDevice {
        Self::start(Vec::new())
    }

    fn start(bytes: Vec<u8>) -> PtyDevice {
        let pty = openpty(None, None).expect("openpty");
        // Raw mode before anyone opens the slave: a fresh pty echoes input
        // and translates bytes, which would corrupt both directions.
        let mut termios = tcgetattr(&pty.slave).expect("tcgetattr");
        cfmakeraw(&mut termios);
        tcsetattr(&pty.slave, SetArg::TCSANOW, &termios).expect("tcsetattr");
        fcntl(&pty.master, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).expect("O_NONBLOCK");
        for fd in [&pty.master, &pty.slave] {
            fcntl(fd, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC)).expect("FD_CLOEXEC");
        }
        let path = nix::unistd::ttyname(&pty.slave)
            .expect("ttyname")
            .to_str()
            .unwrap()
            .to_string();
        let shared = Arc::new(Shared {
            master: Mutex::new(Some(pty.master)),
            received: Mutex::new(Vec::new()),
            played: Mutex::new(Vec::new()),
            finished_at: Mutex::new(None),
            violation: Mutex::new(None),
            stop: AtomicBool::new(false),
        });
        let worker = Arc::clone(&shared);
        let thread = thread::spawn(move || run(&worker, &bytes));
        PtyDevice {
            path,
            shared,
            // Held open so the pty keeps its raw settings between openers
            // and a closing client does not hang it up.
            slave: Mutex::new(Some(pty.slave)),
            thread: Mutex::new(Some(thread)),
        }
    }

    /// The device node the library should open.
    pub fn path(&self) -> String {
        self.path.clone()
    }

    /// Every byte the library has written so far.
    pub fn received(&self) -> Vec<u8> {
        self.shared.drain();
        self.shared.received.lock().unwrap().clone()
    }

    /// Every byte played so far.
    pub fn played(&self) -> Vec<u8> {
        self.shared.played.lock().unwrap().clone()
    }

    /// When the last byte was played, once everything has been played.
    pub fn finished_at(&self) -> Option<Instant> {
        *self.shared.finished_at.lock().unwrap()
    }

    /// Fails unless the library wrote exactly one byte, `0xAA`.
    pub fn check(&self) {
        let received = self.received();
        let violation = self.shared.violation.lock().unwrap().clone();
        if let Some(wrong) = violation {
            panic!("{wrong}");
        }
        assert_eq!(received, [START_BYTE], "the device must receive one 0xAA");
    }

    /// Stop playing and close the device side.
    fn hang_up(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.lock().unwrap().take() {
            thread.join().expect("pty device thread panicked");
        }
        self.shared.drain();
        self.shared.master.lock().unwrap().take();
        self.slave.lock().unwrap().take();
    }
}

impl Drop for PtyDevice {
    fn drop(&mut self) {
        self.hang_up();
        if !thread::panicking() {
            // Copied out first: panicking with the lock held would poison it.
            let violation = self.shared.violation.lock().unwrap().clone();
            if let Some(wrong) = violation {
                panic!("{wrong}");
            }
        }
    }
}

fn run(shared: &Shared, bytes: &[u8]) {
    // Wait for the start byte.
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        shared.drain();
        let received = shared.received.lock().unwrap().clone();
        match received.first() {
            Some(&START_BYTE) => break,
            // A wrong first byte is a violation (noted by `drain`): play nothing.
            Some(_) => return idle(shared),
            None => thread::sleep(Duration::from_millis(1)),
        }
    }
    // Play, paced against the start: step k is due at k * STEP, so after a
    // stall the device catches up and the bytes played match the time.
    let start = Instant::now();
    let mut off = 0;
    while off < bytes.len() {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        shared.drain();
        let steps = (start.elapsed().as_nanos() / STEP.as_nanos()) as usize + 1;
        let due = (steps * STEP_BYTES).min(bytes.len());
        if due > off {
            if !shared.play(&bytes[off..due]) {
                return;
            }
            off = due;
        }
        thread::sleep(Duration::from_millis(1));
    }
    *shared.finished_at.lock().unwrap() = Some(Instant::now());
    idle(shared);
}

/// Silent, still watching what the library writes.
fn idle(shared: &Shared) {
    while !shared.stop.load(Ordering::SeqCst) {
        shared.drain();
        thread::sleep(Duration::from_millis(1));
    }
}
