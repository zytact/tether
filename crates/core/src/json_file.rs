use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use anyhow::Context;
use serde::Serialize;
use serde_json::Value;
use tempfile::NamedTempFile;

pub fn read_json_file(path: &Path) -> Option<Value> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(error) => {
            eprintln!("Failed to read {}: {error}", path.display());
            return None;
        }
    };
    serde_json::from_str(&text)
        .inspect_err(|error| eprintln!("Failed to read {}: {error}", path.display()))
        .ok()
}

pub fn write_json_file(path: &Path, value: &impl Serialize) -> anyhow::Result<()> {
    let directory = path.parent().context("the file has no directory")?;
    fs::create_dir_all(directory)?;
    let mut file = NamedTempFile::new_in(directory)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    file.flush()?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
