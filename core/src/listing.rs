//! Reading a folder in batches, so the list shows before the folder is done.
use crate::entry::Entry;
use std::io;
use std::path::Path;

/// Calls `sink` every `batch` entries (and once more for the rest); `sink`
/// returns false to stop. One entry that cannot be read does not stop the rest.
pub fn read_dir(
    dir: &Path,
    batch: usize,
    mut sink: impl FnMut(Vec<Entry>) -> bool,
) -> io::Result<()> {
    let batch = batch.max(1);
    let mut buf = Vec::with_capacity(batch);
    for item in std::fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        buf.push(Entry::from_path(&item.path()));
        if buf.len() == batch && !sink(std::mem::replace(&mut buf, Vec::with_capacity(batch))) {
            return Ok(());
        }
    }
    if !buf.is_empty() {
        sink(buf);
    }
    Ok(())
}
