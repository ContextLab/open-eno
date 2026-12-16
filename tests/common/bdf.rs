//! A minimal BDF+ reader for the tests. It parses the file from its bytes
//! alone and does not use the library's writer.
#![allow(dead_code)] // not every test binary uses every helper

use std::path::Path;

pub struct Bdf {
    pub header: Vec<u8>,
    pub records: usize,
    /// All signals, the annotation signal included.
    pub signals: usize,
    /// Samples per record of the first signal.
    pub spr: usize,
    /// Label of every signal.
    pub labels: Vec<String>,
    /// Physical dimension of every signal.
    pub dimensions: Vec<String>,
    /// (physical min, physical max, digital min, digital max) of every signal.
    pub ranges: Vec<(f64, f64, f64, f64)>,
    /// Every data signal (all but the annotation signal), as 24-bit values,
    /// padding included.
    pub data: Vec<Vec<i32>>,
    pub annotations: Vec<Vec<u8>>,
}

impl Bdf {
    /// A signal's values in its physical unit, as a reader applies the header.
    pub fn physical(&self, signal: usize) -> Vec<f64> {
        let (pmin, pmax, dmin, dmax) = self.ranges[signal];
        let gain = (pmax - pmin) / (dmax - dmin);
        self.data[signal]
            .iter()
            .map(|&d| pmin + (f64::from(d) - dmin) * gain)
            .collect()
    }

    /// Samples per signal without the padding the last record was filled
    /// with: the onset of the `padding` annotation times the sample rate, or
    /// all of them when there is none.
    pub fn real_len(&self, rate: f64) -> usize {
        let padding = all_labels(self)
            .into_iter()
            .find(|(_, text)| text == "padding");
        match padding {
            Some((onset, _)) => (onset * rate).round() as usize,
            None => self.data.first().map_or(0, Vec::len),
        }
    }
}

pub fn read_bdf(path: &Path) -> Bdf {
    let bytes = std::fs::read(path).unwrap();
    let text = |a: usize, b: usize| String::from_utf8_lossy(&bytes[a..b]).trim().to_string();
    let header_len: usize = text(184, 192).parse().unwrap();
    let records: i64 = text(236, 244).parse().unwrap();
    let signals: usize = text(252, 256).parse().unwrap();
    assert_eq!(header_len, 256 * (signals + 1));
    // Per-signal fields follow the main header one field at a time:
    // label 16, transducer 80, dimension 8, pmin 8, pmax 8, dmin 8, dmax 8,
    // prefilter 80, samples per record 8, reserved 32.
    let widths = [16, 80, 8, 8, 8, 8, 8, 80, 8, 32];
    let field = |f: usize, s: usize| -> String {
        let before: usize = widths[..f].iter().map(|w| w * signals).sum();
        let at = 256 + before + s * widths[f];
        text(at, at + widths[f])
    };
    let number = |f: usize, s: usize| -> f64 { field(f, s).parse().unwrap() };
    let labels = (0..signals).map(|s| field(0, s)).collect();
    let dimensions = (0..signals).map(|s| field(2, s)).collect();
    let ranges = (0..signals)
        .map(|s| (number(3, s), number(4, s), number(5, s), number(6, s)))
        .collect();
    let nsamp = |s: usize| -> usize { field(8, s).parse().unwrap() };
    let spr = nsamp(0);
    let ann_len = nsamp(signals - 1) * 3;
    let record_len = (signals - 1) * spr * 3 + ann_len;
    assert_eq!((bytes.len() - header_len) % record_len, 0);
    let n = (bytes.len() - header_len) / record_len;
    assert_eq!(records, n as i64, "record count patched");
    let mut data = vec![Vec::new(); signals - 1];
    let mut annotations = Vec::new();
    for r in 0..n {
        let rec = &bytes[header_len + r * record_len..][..record_len];
        for (s, col) in data.iter_mut().enumerate() {
            for i in 0..spr {
                let b = &rec[(s * spr + i) * 3..][..3];
                let v =
                    i32::from_le_bytes([b[0], b[1], b[2], if b[2] & 0x80 != 0 { 255 } else { 0 }]);
                col.push(v);
            }
        }
        annotations.push(rec[(signals - 1) * spr * 3..].to_vec());
    }
    Bdf {
        header: bytes[..header_len].to_vec(),
        records: n,
        signals,
        spr,
        labels,
        dimensions,
        ranges,
        data,
        annotations,
    }
}

/// Parse the TALs of one record into (onset, text); the time-keeping TAL gives an empty text.
pub fn tals(block: &[u8]) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for tal in block.split(|&b| b == 0).filter(|t| !t.is_empty()) {
        let parts: Vec<&[u8]> = tal.split(|&b| b == 0x14).collect();
        let onset = String::from_utf8(parts[0].to_vec()).unwrap();
        let onset: f64 = onset.split('\x15').next().unwrap().parse().unwrap();
        for text in &parts[1..parts.len() - 1] {
            out.push((onset, String::from_utf8(text.to_vec()).unwrap()));
        }
    }
    out
}

/// Every annotation but the time-keeping ones, checking those come first.
pub fn all_labels(bdf: &Bdf) -> Vec<(f64, String)> {
    let mut v = Vec::new();
    for (r, block) in bdf.annotations.iter().enumerate() {
        let t = tals(block);
        assert_eq!(
            t[0],
            (r as f64, String::new()),
            "time-keeping first in record {r}"
        );
        v.extend(t.into_iter().skip(1));
    }
    v
}
