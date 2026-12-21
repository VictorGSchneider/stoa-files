//! The freedesktop.org Trash: files go where the desktop's own Trash finds
//! them, with a .trashinfo so they can be restored.
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// `$XDG_DATA_HOME/Trash`, or `~/.local/share/Trash`.
pub fn home_trash() -> PathBuf {
    match std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d).join("Trash"),
        None => {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share/Trash")
        }
    }
}

/// Moves `path` to the Trash of its own disk: the home Trash when it is on
/// the same filesystem, otherwise `<top of the mount>/.Trash-<uid>`.
/// Returns where it now lies.
pub fn trash(path: &Path) -> std::io::Result<PathBuf> {
    let home = home_trash();
    let dev = std::fs::symlink_metadata(path)?.dev();
    let home_dev = home
        .ancestors()
        .find_map(|a| std::fs::metadata(a).ok())
        .map(|m| m.dev());
    if home_dev == Some(dev) {
        return trash_into(path, &home);
    }
    let abs = std::path::absolute(path)?;
    let mut top = abs.parent().unwrap_or(Path::new("/")).to_path_buf();
    while let Some(up) = top.parent() {
        if std::fs::metadata(up).ok().map(|m| m.dev()) != Some(dev) {
            break;
        }
        top = up.to_path_buf();
    }
    // SAFETY: getuid cannot fail.
    let uid = unsafe { libc::getuid() };
    trash_into(path, &top.join(format!(".Trash-{uid}")))
}

/// Moves `path` into the Trash folder `bin` (made if missing).
pub fn trash_into(path: &Path, bin: &Path) -> std::io::Result<PathBuf> {
    let (files, info) = (bin.join("files"), bin.join("info"));
    for d in [bin, &files, &info] {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(d)?;
    }
    std::fs::symlink_metadata(path)?;
    let abs = std::path::absolute(path)?;
    let base = abs
        .file_name()
        .ok_or_else(|| std::io::Error::other("nothing to trash"))?
        .to_owned();
    let date = deletion_date();
    for n in 1u32.. {
        let mut name = base.clone();
        if n > 1 {
            name.push(format!(".{n}"));
        }
        let mut info_name = name.clone();
        info_name.push(".trashinfo");
        let info_path = info.join(&info_name);
        // The .trashinfo is claimed first (create_new): that reserves the name.
        let mut f = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info_path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let to = files.join(&name);
        if std::fs::symlink_metadata(&to).is_ok() {
            continue; // a file without its info: leave it, take another name
        }
        let wrote = write!(
            f,
            "[Trash Info]\nPath={}\nDeletionDate={date}\n",
            encode_path(&abs)
        );
        match wrote.and_then(|_| std::fs::rename(&abs, &to)) {
            Ok(()) => return Ok(to),
            Err(e) => {
                let _ = std::fs::remove_file(&info_path);
                return Err(e);
            }
        }
    }
    unreachable!()
}

/// Percent-encodes a path as the Trash spec wants (RFC 2396, `/` kept).
pub fn encode_path(p: &Path) -> String {
    let mut s = String::new();
    for &b in p.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

fn deletion_date() -> String {
    // SAFETY: time and localtime_r with valid pointers.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}
