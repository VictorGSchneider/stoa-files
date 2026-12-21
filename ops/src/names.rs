use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// `a.txt` → `a (2).txt`, `a (3).txt`… the first free one. Folders and
/// dotfiles keep their whole name as the stem.
pub fn free_name(p: &Path, is_dir: bool) -> PathBuf {
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => (&name[..i], &name[i..]),
        _ => (name.as_str(), ""),
    };
    // Keep the bytes of a non-UTF-8 name when there is no split to make.
    let raw = p.file_name().map(OsString::from).unwrap_or_default();
    for n in 2u32.. {
        let mut new = if ext.is_empty() {
            raw.clone()
        } else {
            OsString::from(stem)
        };
        new.push(format!(" ({n})"));
        new.push(ext);
        let c = p.with_file_name(new);
        if !exists(&c) {
            return c;
        }
    }
    unreachable!()
}
