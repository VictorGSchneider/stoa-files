//! One item of a folder, with everything the cheap columns need.
use std::ffi::OsString;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    Symlink { to_dir: bool, broken: bool },
    Other,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: OsString,
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub blocks: u64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub mtime: i64,
    pub atime: i64,
    pub ctime: i64,
    pub btime: Option<i64>,
    pub dev: u64,
    pub ino: u64,
    pub hidden: bool,
    pub error: Option<String>,
    /// A folder's entry count, once counted (local disks only).
    pub items: Option<u32>,
    /// A folder's total size in bytes, everything inside it, once measured.
    pub deep: Option<u64>,
}

impl Entry {
    /// The name as text; bytes that are not UTF-8 become U+FFFD.
    pub fn display_name(&self) -> String {
        self.name.to_string_lossy().into_owned()
    }

    pub fn is_dir(&self) -> bool {
        matches!(self.kind, Kind::Dir | Kind::Symlink { to_dir: true, .. })
    }

    /// Never fails: a stat error is kept in `error`.
    pub fn from_path(p: &Path) -> Entry {
        let name = p
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_else(|| p.as_os_str().to_os_string());
        let hidden = name.as_encoded_bytes().first() == Some(&b'.');
        let mut e = Entry {
            name,
            path: p.to_path_buf(),
            kind: Kind::Other,
            size: 0,
            blocks: 0,
            mode: 0,
            uid: 0,
            gid: 0,
            mtime: 0,
            atime: 0,
            ctime: 0,
            btime: None,
            dev: 0,
            ino: 0,
            hidden,
            error: None,
            items: None,
            deep: None,
        };
        let md = match std::fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(err) => {
                e.error = Some(err.to_string());
                return e;
            }
        };
        let ft = md.file_type();
        e.kind = if ft.is_symlink() {
            match std::fs::metadata(p) {
                Ok(t) => Kind::Symlink {
                    to_dir: t.is_dir(),
                    broken: false,
                },
                Err(_) => Kind::Symlink {
                    to_dir: false,
                    broken: true,
                },
            }
        } else if ft.is_dir() {
            Kind::Dir
        } else if ft.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        e.size = md.size();
        e.blocks = md.blocks();
        e.mode = md.mode();
        e.uid = md.uid();
        e.gid = md.gid();
        e.mtime = md.mtime();
        e.atime = md.atime();
        e.ctime = md.ctime();
        e.dev = md.dev();
        e.ino = md.ino();
        e.btime = md
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        e
    }
}
