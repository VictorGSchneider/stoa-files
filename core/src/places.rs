//! The sidebar: home, XDG folders, GTK bookmarks, real mounts and the trash.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    Home,
    XdgDir,
    Bookmark,
    Mount,
    Trash,
}

#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub kind: PlaceKind,
}

fn unescape(s: &str) -> String {
    // %XX in URIs; \040 octal in mountinfo.
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..(i + 3).min(s.len())], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        if b[i] == b'\\'
            && i + 3 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 4], 8)
        {
            out.push(v);
            i += 4;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn label(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

const SKIP_FS: [&str; 14] = [
    "proc",
    "sysfs",
    "tmpfs",
    "devtmpfs",
    "devpts",
    "cgroup",
    "cgroup2",
    "overlay",
    "securityfs",
    "debugfs",
    "tracefs",
    "pstore",
    "bpf",
    "mqueue",
];

/// Parses already-read file contents; `places()` reads the real ones.
pub fn places_from(home: &Path, user_dirs: &str, bookmarks: &str, mountinfo: &str) -> Vec<Place> {
    let mut v = vec![Place {
        name: "Home".into(),
        path: home.to_path_buf(),
        kind: PlaceKind::Home,
    }];
    let push = |v: &mut Vec<Place>, p: Place| {
        if !v.iter().any(|x| x.path == p.path) {
            v.push(p);
        }
    };
    for line in user_dirs.lines().filter(|l| l.starts_with("XDG_")) {
        let Some((_, val)) = line.split_once('=') else {
            continue;
        };
        let val = val
            .trim()
            .trim_matches('"')
            .replace("$HOME", &home.to_string_lossy());
        let p = PathBuf::from(val.trim_end_matches('/'));
        if p != home {
            push(
                &mut v,
                Place {
                    name: label(&p),
                    path: p,
                    kind: PlaceKind::XdgDir,
                },
            );
        }
    }
    for line in bookmarks.lines() {
        let (uri, name) = line.split_once(' ').unwrap_or((line, ""));
        let Some(rest) = uri.strip_prefix("file://") else {
            continue;
        };
        let p = PathBuf::from(unescape(rest));
        let name = if name.is_empty() {
            label(&p)
        } else {
            name.to_owned()
        };
        push(
            &mut v,
            Place {
                name,
                path: p,
                kind: PlaceKind::Bookmark,
            },
        );
    }
    for line in mountinfo.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let Some(dash) = f.iter().position(|x| *x == "-") else {
            continue;
        };
        let (Some(mp), Some(fs)) = (f.get(4), f.get(dash + 1)) else {
            continue;
        };
        let mp = PathBuf::from(unescape(mp));
        let s = mp.to_string_lossy();
        if SKIP_FS.contains(fs)
            || mp == Path::new("/")
            || s.starts_with("/run/")
            || s.starts_with("/boot")
            || s.starts_with("/sys")
            || s.starts_with("/proc")
            || s.starts_with("/dev")
        {
            continue;
        }
        if !(s.starts_with("/mnt/")
            || s.starts_with("/media/")
            || s.starts_with(&*home.to_string_lossy()))
        {
            continue;
        }
        push(
            &mut v,
            Place {
                name: label(&mp),
                path: mp,
                kind: PlaceKind::Mount,
            },
        );
    }
    v.push(Place {
        name: "Trash".into(),
        path: crate::trash::home_trash().join("files"),
        kind: PlaceKind::Trash,
    });
    v
}

pub fn places() -> Vec<Place> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    places_from(
        &home,
        &read(cfg.join("user-dirs.dirs")),
        &read(cfg.join("gtk-3.0/bookmarks")),
        &read("/proc/self/mountinfo".into()),
    )
}

/// The GTK bookmarks file without the line for `path`.
pub fn without_bookmark(text: &str, path: &Path) -> String {
    text.lines()
        .filter(|line| {
            let uri = line.split_once(' ').map_or(*line, |x| x.0);
            uri.strip_prefix("file://")
                .is_none_or(|rest| Path::new(&unescape(rest)) != path)
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

/// Takes `path` out of ~/.config/gtk-3.0/bookmarks.
pub fn unbookmark(path: &Path) -> std::io::Result<()> {
    let f = crate::config::config_dir()
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
        .join("gtk-3.0/bookmarks");
    let text = std::fs::read_to_string(&f)?;
    std::fs::write(&f, without_bookmark(&text, path))
}
