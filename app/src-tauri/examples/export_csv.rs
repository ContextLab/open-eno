//! Write the CSV of every session saved in a sessions folder, with no window.
//!
//!     cargo run --example export_csv -- <sessions folder>
//!
//! The file is `open-eno-work-log.csv` in that folder, one row for each task stretch. Its
//! path is printed.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [sessions] = args.as_slice() else {
        eprintln!("usage: export_csv <sessions folder>");
        return ExitCode::FAILURE;
    };
    match open_eno_app::log::export_csv(Path::new(sessions), None) {
        Ok(written) => {
            println!("{}", written.path);
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
