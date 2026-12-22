//! The freedesktop.org Trash: files go where the desktop's own Trash finds
//! them, with a .trashinfo so they can be restored.
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// Where a trashed item went.
#[derive(Debug, PartialEq)]
pub enum Trashed {
    /// Into a desktop Trash folder; this is its new path.
    Bin(PathBuf),
    /// Deleted on this rclone remote, which keeps it in its own trash.
    Remote(String),
}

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
///
/// On an rclone mount the desktop Trash would be a hidden folder uploaded
/// to the cloud, so there: a Google Drive remote deletes through the mount,
/// which rclone sends to the Drive's own trash (its `use_trash`, on unless
/// turned off); any other remote is refused and nothing moves.
pub fn trash(path: &Path) -> std::io::Result<Trashed> {
    let abs = std::path::absolute(path)?;
    let info = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    if let Some(remote) = rclone_remote(&info, &abs) {
        let conf = rclone_conf()
            .and_then(|c| std::fs::read_to_string(c).ok())
            .unwrap_or_default();
        if !remote_has_trash(&conf, &remote) {
            return Err(std::io::Error::other(format!(
                "{remote}: this cloud folder has no trash stoa-files can use; nothing was moved"
            )));
        }
        if std::fs::symlink_metadata(&abs)?.is_dir() {
            std::fs::remove_dir_all(&abs)?;
        } else {
            std::fs::remove_file(&abs)?;
        }
        return Ok(Trashed::Remote(remote));
    }
    let home = home_trash();
    let dev = std::fs::symlink_metadata(path)?.dev();
    let home_dev = home
        .ancestors()
        .find_map(|a| std::fs::metadata(a).ok())
        .map(|m| m.dev());
    if home_dev == Some(dev) {
        return trash_into(path, &home).map(Trashed::Bin);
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
    trash_into(path, &top.join(format!(".Trash-{uid}"))).map(Trashed::Bin)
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

/// Takes `in_bin` (a path inside a Trash's `files/`) back to `to`, which
/// must be free, and drops its `.trashinfo`.
pub fn restore(in_bin: &Path, to: &Path) -> std::io::Result<()> {
    crate::fsx::rename_noreplace(in_bin, to)?;
    if let (Some(files), Some(name)) = (in_bin.parent(), in_bin.file_name())
        && let Some(bin) = files.parent()
    {
        let mut info = name.to_owned();
        info.push(".trashinfo");
        let _ = std::fs::remove_file(bin.join("info").join(info));
    }
    Ok(())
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

/// The rclone remote `path` lives on, read from this process's mounts.
pub fn rclone_remote_of(path: &Path) -> Option<String> {
    let abs = std::path::absolute(path).ok()?;
    let info = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    rclone_remote(&info, &abs)
}

/// The rclone remote whose mount holds `path` (deepest mount wins).
pub fn rclone_remote(mountinfo: &str, path: &Path) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for line in mountinfo.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let Some(dash) = f.iter().position(|x| *x == "-") else {
            continue;
        };
        let (Some(point), Some(fstype), Some(source)) =
            (f.get(4), f.get(dash + 1), f.get(dash + 2))
        else {
            continue;
        };
        let point = unescape(point);
        if *fstype != "fuse.rclone" || !path.starts_with(&point) {
            continue;
        }
        let depth = point.components().count();
        if best.as_ref().is_none_or(|b| depth > b.0) {
            let remote = source.split(':').next().unwrap_or_default().to_string();
            best = Some((depth, remote));
        }
    }
    best.map(|b| b.1)
}

/// Mount points in mountinfo write space, tab, newline and \\ as \ooo.
fn unescape(s: &str) -> PathBuf {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c))
        {
            out.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    PathBuf::from(std::ffi::OsString::from(std::ffi::OsStr::from_bytes(&out)))
}

/// Whether deleting on `remote` lands in its own trash: a Google Drive
/// remote, unless its section says `use_trash = false`.
pub fn remote_has_trash(conf: &str, remote: &str) -> bool {
    let (mut inside, mut drive, mut trash) = (false, false, true);
    for line in conf.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if inside {
                break;
            }
            inside = name == remote;
        } else if inside && let Some((k, v)) = line.split_once('=') {
            match (k.trim(), v.trim()) {
                ("type", v) => drive = v == "drive",
                ("use_trash", v) => trash = !v.eq_ignore_ascii_case("false"),
                _ => {}
            }
        }
    }
    drive && trash
}

/// rclone's config file: $RCLONE_CONFIG, else $XDG_CONFIG_HOME/rclone, else ~/.config/rclone.
fn rclone_conf() -> Option<PathBuf> {
    if let Some(c) = std::env::var_os("RCLONE_CONFIG").filter(|v| !v.is_empty()) {
        return Some(c.into());
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("rclone/rclone.conf"))
}
