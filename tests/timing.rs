mod common;

use common::{fixture, PushAll};
use open_eno::packet::{Decoder, Event};
use open_eno::timing::ClockModel;

/// Fixed jitter, within +-0.01 s, added to each push's arrival time.
const JITTER: [f64; 8] = [0.0, 0.007, -0.004, 0.01, -0.01, 0.003, -0.007, 0.005];

#[test]
fn bursty_arrivals_give_even_times_and_nominal_rate() {
    let t0 = 1.0e9;
    let mut decoder = Decoder::new();
    let mut clock = ClockModel::new();
    let mut seen = 0;
    for (k, part) in fixture("worn_cues_40s.bin").chunks(400).enumerate() {
        let arrival = t0 + 0.08 * (k + 1) as f64 + JITTER[k % JITTER.len()];
        for event in decoder.push_all(part.to_vec()) {
            if let Event::Sample(s) = event {
                clock.observe(s.index, arrival);
                seen += 1;
            }
        }
    }
    assert_eq!(seen, 9996);
    let t = clock.time_of(5000);
    assert!((t - (t0 + 20.0)).abs() < 0.02, "time_of(5000) = {}", t - t0);
    assert!((clock.rate() - 250.0).abs() < 0.5, "rate {}", clock.rate());
}
