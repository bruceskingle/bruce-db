//! Writing a file so that a crash leaves either the old or the new one whole, on every file system a store runs on,
//! FAT under ESP-IDF among them.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::Context;
use log::warn;

/// Writes a file to a temporary name and renames it over the old, so that a crash leaves one or the other whole.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    {
        let mut file = File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    replace(&temporary, path)
}

/// Puts the file temporary in place of path. A rename replaces a file on macOS and Linux, but not on FAT under
/// ESP-IDF, where it fails with "File exists", so there the old file is first moved aside, see aside, and deleted
/// once the new one is in place. A crash between the two renames leaves only the old file, aside, which restore puts
/// back, so that the file is never lost; the work being done, e.g. compaction, is then done again, as its journal is
/// only deleted once it has finished.
fn replace(temporary: &Path, path: &Path) -> anyhow::Result<()> {
    let context = || format!("Unable to write {}", path.display());
    match fs::rename(temporary, path) {
        Ok(()) => Ok(()),
        Err(_) if path.exists() => replace_by_moving_aside(temporary, path).with_context(context),
        Err(error) => Err(error).with_context(context),
    }
}

/// Puts temporary in place of path where a rename does not replace a file, see replace.
fn replace_by_moving_aside(temporary: &Path, path: &Path) -> std::io::Result<()> {
    let old = aside(path);
    if old.exists() {
        fs::remove_file(&old)?;
    }
    fs::rename(path, &old)?;
    fs::rename(temporary, path)?;
    if let Err(error) = fs::remove_file(&old) {
        warn!("Unable to delete {}, {error:#}", old.display());
    }
    Ok(())
}

/// Where replace moves a file aside while it puts another in its place, e.g. records.old for records.jsonl, which is
/// not read as a DataSet's file, as only .jsonl files are.
fn aside(path: &Path) -> PathBuf {
    path.with_extension("old")
}

/// Puts back a file which a crash in replace left aside, if path is not there, saying whether it did, for each place a
/// file which may have been replaced is read and found missing.
pub(crate) fn restore(path: &Path) -> bool {
    let old = aside(path);
    if path.exists() || !old.exists() {
        return false;
    }
    match fs::rename(&old, path) {
        Ok(()) => {
            warn!("Put back {}, which was left aside as it was replaced", path.display());
            true
        }
        Err(error) => {
            warn!("Unable to put back {}, {error:#}", path.display());
            false
        }
    }
}
