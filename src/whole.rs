//! Writing a file whole: under a temporary name beside it, then renamed.
//!
//! The temporary file is always created new, which fails on anything already
//! at the name instead of opening it, so nothing is ever written through a
//! symbolic link; and the rename replaces a link at the final name instead of
//! following it.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Temporary names tried for one file: `<name>.tmp`, then `<name>.1.tmp` to
/// `<name>.7.tmp`.
const TEMP_NAMES: u32 = 8;

/// Create `path`, failing if it exists. A symbolic link at `path` counts as
/// existing and is not followed.
pub(crate) fn create_new(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Create the temporary file for `path`, new and empty, in the same
/// directory; returns it with its path.
///
/// The name is `<name>.tmp`. A file or a symbolic link already there is
/// removed first (removing a link leaves its target alone). What cannot be
/// removed that way, a directory above all, is left as it is and the next
/// name is tried: `<name>.1.tmp`, and so on.
pub(crate) fn create_temp(path: &Path) -> io::Result<(File, PathBuf)> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} does not name a file", path.display()),
        )
    })?;
    let mut last = None;
    for n in 0..TEMP_NAMES {
        let mut temp_name: OsString = name.to_os_string();
        if n > 0 {
            temp_name.push(format!(".{n}"));
        }
        temp_name.push(".tmp");
        let temp = path.with_file_name(temp_name);
        match fs::remove_file(&temp) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                last = Some(e);
                continue;
            }
        }
        match create_new(&temp) {
            Ok(file) => return Ok((file, temp)),
            // Something appeared there since the line above.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    let cause = last.map_or(String::new(), |e| format!(": {e}"));
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "no temporary name beside {} could be used{cause}",
            path.display()
        ),
    ))
}

/// Write the file at `path` whole: `fill` gets the temporary file of
/// [`create_temp`], which is then renamed to `path`. A failure removes the
/// temporary file and leaves `path` as it was.
pub(crate) fn write_whole(
    path: &Path,
    fill: impl FnOnce(File) -> io::Result<()>,
) -> io::Result<()> {
    let (file, temp) = create_temp(path)?;
    let result = fill(file).and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
