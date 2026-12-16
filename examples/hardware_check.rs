//! Check the library against a real headset over its serial port.
//!
//!     cargo run --features serial --example hardware_check -- <port> <rounds> <seconds>
//!
//! Each round opens the port, starts the headset (this writes the start byte,
//! 0xAA, and nothing else), counts the samples and lost samples received for
//! `<seconds>`, and closes. One line per round:
//!
//!     round k: samples N lost L rate R
//!     round k: FAILED <error>
//!
//! where R is samples received per second of the round. The exit status is 0
//! only if every round got samples.

use open_eno::error::Error;
use open_eno::headset::Headset;
use open_eno::transport::SerialTransport;
use std::time::{Duration, Instant};

const USAGE: &str = "usage: hardware_check <port> <rounds> <seconds>";

struct Round {
    samples: u64,
    lost: u64,
    rate: f64,
}

fn round(port: &str, seconds: f64) -> Result<Round, Error> {
    let transport = SerialTransport::open(port)?;
    let headset = Headset::start(Box::new(transport))?;
    let began = Instant::now();
    let deadline = began + Duration::from_secs_f64(seconds);
    let (mut samples, mut lost) = (0u64, 0u64);
    // Chunks come every 0.1 s, and a dropped link ends the stream within
    // about 5 s, so this loop cannot hang.
    for item in headset.stream(1000) {
        let chunk = item?;
        samples += chunk.data.len() as u64;
        lost += chunk.lost;
        if Instant::now() >= deadline {
            break;
        }
    }
    let elapsed = began.elapsed().as_secs_f64();
    headset.close()?;
    Ok(Round {
        samples,
        lost,
        rate: samples as f64 / elapsed,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let parsed = match args.as_slice() {
        [_, port, rounds, seconds] => match (rounds.parse::<u32>(), seconds.parse::<f64>()) {
            (Ok(rounds), Ok(seconds)) if seconds > 0.0 && seconds.is_finite() => {
                Some((port.clone(), rounds, seconds))
            }
            _ => None,
        },
        _ => None,
    };
    let Some((port, rounds, seconds)) = parsed else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let mut every_round_got_samples = rounds > 0;
    for k in 1..=rounds {
        match round(&port, seconds) {
            Ok(r) => {
                println!(
                    "round {k}: samples {} lost {} rate {:.1}",
                    r.samples, r.lost, r.rate
                );
                every_round_got_samples &= r.samples > 0;
            }
            Err(e) => {
                println!("round {k}: FAILED {e}");
                every_round_got_samples = false;
            }
        }
    }
    std::process::exit(if every_round_got_samples { 0 } else { 1 });
}
