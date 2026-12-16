//! Tests of the native macOS transport against a real headset. Every test
//! needs a paired enophone that is switched on and connected, so all are
//! ignored by default. Run them one at a time, on a Bluetooth service process
//! that has had no serial session:
//!
//! ```text
//! cargo test --test mac_hardware -- --ignored --test-threads=1
//! ```
//!
//! `open_right_after_process_start` means what its name says only when it is
//! the first test of the process; run it alone:
//!
//! ```text
//! cargo test --test mac_hardware open_right_after_process_start -- --ignored
//! ```
//!
//! `power_off_mid_stream` needs someone to switch the headset off when it
//! says so; run it alone, with the owner present.
#![cfg(target_os = "macos")]

use std::time::{Duration, Instant};

use open_eno::error::Error;
use open_eno::headset::{Headset, Wait};
use open_eno::transport::{MacTransport, Transport, WORKER_THREAD_NAME};

/// What a stream gave in a stretch of time.
struct Collected {
    samples: usize,
    lost: u64,
    first_sample: Option<u64>,
    failure: Option<Error>,
}

/// Read the headset's first stream for `period`.
fn collect(headset: &Headset, period: Duration) -> Collected {
    let mut stream = headset.stream(10_000);
    let end = Instant::now() + period;
    let mut got = Collected {
        samples: 0,
        lost: 0,
        first_sample: None,
        failure: None,
    };
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match stream.next_timeout(left) {
            Wait::Item(Ok(chunk)) => {
                got.first_sample.get_or_insert(chunk.first_sample);
                got.samples += chunk.data.len();
                got.lost += chunk.lost;
            }
            Wait::Item(Err(e)) => {
                got.failure = Some(e);
                break;
            }
            Wait::TimedOut | Wait::End => break,
        }
    }
    got
}

/// Open, stream for 5 s, check, close.
fn five_second_session(round: usize) -> Result<(), Error> {
    let headset = Headset::start(Box::new(MacTransport::open(None)?))?;
    let got = collect(&headset, Duration::from_secs(5));
    headset.close()?;
    assert!(
        got.failure.is_none(),
        "round {round}: stream failed: {:?}",
        got.failure
    );
    assert!(
        got.samples >= 1_000,
        "round {round}: {} samples in 5 s",
        got.samples
    );
    assert_eq!(got.lost, 0, "round {round}: samples lost");
    assert_eq!(got.first_sample, Some(0), "round {round}: first chunk");
    Ok(())
}

// The Mach and pthread calls that list this process's threads and their
// names (libSystem; types as in <mach/mach_types.h> and <pthread.h>).
extern "C" {
    static mach_task_self_: u32;
    fn task_threads(task: u32, threads: *mut *mut u32, count: *mut u32) -> i32;
    fn pthread_from_mach_thread_np(port: u32) -> usize;
    fn pthread_getname_np(thread: usize, name: *mut std::ffi::c_char, len: usize) -> i32;
    fn mach_port_deallocate(task: u32, name: u32) -> i32;
    fn vm_deallocate(task: u32, address: usize, size: usize) -> i32;
}

/// Threads of this process with the given name.
fn threads_named(name: &str) -> usize {
    // SAFETY: a variable set up by libSystem before main.
    let task = unsafe { mach_task_self_ };
    let mut list: *mut u32 = std::ptr::null_mut();
    let mut count: u32 = 0;
    // SAFETY: valid out-pointers; the task is this process.
    let kr = unsafe { task_threads(task, &mut list, &mut count) };
    assert_eq!(kr, 0, "task_threads failed: {kr}");
    let mut n = 0;
    for i in 0..count as usize {
        // SAFETY: task_threads returned `count` thread ports at `list`.
        let port = unsafe { *list.add(i) };
        let mut buf = [0 as std::ffi::c_char; 64];
        // SAFETY: a thread port of this process; the buffer is 64 bytes.
        let named = unsafe {
            let thread = pthread_from_mach_thread_np(port);
            thread != 0 && pthread_getname_np(thread, buf.as_mut_ptr(), buf.len()) == 0
        };
        if named {
            // SAFETY: pthread_getname_np wrote a NUL-terminated name.
            let got = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
            if got.to_bytes() == name.as_bytes() {
                n += 1;
            }
        }
        // SAFETY: each port from task_threads is released once.
        unsafe { mach_port_deallocate(task, port) };
    }
    // SAFETY: the array task_threads allocated, released once.
    unsafe {
        vm_deallocate(
            task,
            list as usize,
            count as usize * std::mem::size_of::<u32>(),
        )
    };
    n
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn five_seconds_of_data() -> Result<(), Error> {
    five_second_session(1)
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn ten_sessions_in_a_row() -> Result<(), Error> {
    for round in 1..=10 {
        five_second_session(round)?;
    }
    Ok(())
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn open_right_after_process_start() -> Result<(), Error> {
    let transport = MacTransport::open(None)?;
    let headset = Headset::start(Box::new(transport))?;
    let got = collect(&headset, Duration::from_secs(2));
    headset.close()?;
    assert!(got.failure.is_none(), "stream failed: {:?}", got.failure);
    assert!(got.samples > 0, "no data arrived");
    Ok(())
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn second_write_is_refused() -> Result<(), Error> {
    let mut transport = MacTransport::open(None)?;
    transport.write_start_byte()?;
    assert!(transport.write_start_byte().is_err());
    transport.close()
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn close_twice_is_ok() -> Result<(), Error> {
    let mut transport = MacTransport::open(None)?;
    transport.close()?;
    transport.close()
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn read_after_close_is_disconnected() -> Result<(), Error> {
    let mut transport = MacTransport::open(None)?;
    transport.close()?;
    let mut buf = [0u8; 64];
    match transport.read(&mut buf, Duration::from_millis(100)) {
        Err(Error::Disconnected(_)) => Ok(()),
        other => panic!("expected Disconnected, got {other:?}"),
    }
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn thread_ends_on_close() -> Result<(), Error> {
    let mut transport = MacTransport::open(None)?;
    // Also shows the count can see the worker at all.
    assert_eq!(threads_named(WORKER_THREAD_NAME), 1, "worker while open");
    transport.close()?;
    assert_eq!(threads_named(WORKER_THREAD_NAME), 0, "worker after close");
    Ok(())
}

#[test]
#[ignore = "needs a paired, connected enophone"]
fn power_off_mid_stream() -> Result<(), Error> {
    let headset = Headset::start(Box::new(MacTransport::open(None)?))?;
    let mut stream = headset.stream(10_000);
    println!("switch the headset off now");
    let give_up = Instant::now() + Duration::from_secs(120);
    let mut last_data = Instant::now();
    let failure = loop {
        let left = give_up
            .checked_duration_since(Instant::now())
            .expect("the headset was not switched off within 120 s");
        match stream.next_timeout(left.min(Duration::from_secs(1))) {
            Wait::Item(Ok(_)) => last_data = Instant::now(),
            Wait::Item(Err(e)) => break e,
            Wait::TimedOut => {}
            Wait::End => panic!("the stream ended without a failure"),
        }
    };
    let after_last = last_data.elapsed();
    assert!(
        matches!(failure, Error::Disconnected(_)),
        "expected Disconnected, got {failure:?}"
    );
    assert!(
        after_last <= Duration::from_secs(10),
        "Disconnected {after_last:?} after the last data"
    );
    let closing = Instant::now();
    let _ = headset.close();
    assert!(
        closing.elapsed() <= Duration::from_secs(5),
        "close took {:?}",
        closing.elapsed()
    );
    Ok(())
}
