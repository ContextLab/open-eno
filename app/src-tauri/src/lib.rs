//! The session engine of the open-eno Mac app and the files it writes.
//!
//! The program (`main.rs`) opens the window; this library holds what runs a session and what
//! reads saved sessions back, so that tests and examples can use it without a window.

pub mod chooser;
pub mod commands;
pub mod engine;
pub mod gaps;
pub mod log;
pub mod say;
pub mod session_files;
pub mod settings;
pub mod source;
pub mod summary;
