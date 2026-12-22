//! The log file. Two runs are kept: `potoa.log` and `potoa.previous.log`.
//!
//! Never log paths, file names, tag values, people, accounts, places or searches: ids,
//! counts, codes and durations are enough (PRD 2, privacy).

use std::{fs, io, path::Path, sync::Mutex};

pub fn start(data: &Path) -> io::Result<()> {
    let folder = data.join("logs");
    fs::create_dir_all(&folder)?;
    let current = folder.join("potoa.log");
    if current.exists() {
        fs::rename(&current, folder.join("potoa.previous.log"))?;
    }
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(Mutex::new(fs::File::create(current)?))
        .init();
    Ok(())
}
