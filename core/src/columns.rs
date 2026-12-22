//! The columns that cost nothing beyond the stat already done, and sorting.
use crate::entry::{Entry, Kind};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColumnId {
    Name,
    Size,
    Modified,
    Created,
    Accessed,
    Permissions,
    Owner,
    Group,
    Mime,
    Extension,
    /// Filled by the size index (phase 3).
    DeepSize,
    Items,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SortSpec {
    pub col: ColumnId,
    pub desc: bool,
    pub dirs_first: bool,
}

pub fn human_size(n: u64) -> String {
    let (k, names) = crate::units::scale();
    if (n as f64) < k {
        return format!("{n} B");
    }
    let mut v = n as f64;
    for unit in names {
        v /= k;
        if v < k {
            return format!("{v:.1} {unit}");
        }
    }
    format!("{v:.1} EiB")
}

/// A local date and time, as the Modified column shows it.
pub fn date(secs: i64) -> String {
    let t = secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: localtime_r writes only into `tm`.
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return String::new();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

/// Permissions as `ls -l` writes them, like `rwxr-xr--`.
pub fn perms(mode: u32) -> String {
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o40, 'r'),
        (0o20, 'w'),
        (0o10, 'x'),
        (0o4, 'r'),
        (0o2, 'w'),
        (0o1, 'x'),
    ];
    bits.iter()
        .map(|&(b, c)| if mode & b != 0 { c } else { '-' })
        .collect()
}

fn extension(e: &Entry) -> String {
    if e.is_dir() {
        return String::new();
    }
    let n = e.display_name();
    n.rfind('.')
        .filter(|&i| i > 0)
        .map(|i| n[i + 1..].to_owned())
        .unwrap_or_default()
}

pub fn cell(col: ColumnId, e: &Entry) -> String {
    match col {
        ColumnId::Name => e.display_name(),
        ColumnId::Size => {
            if e.is_dir() {
                match (e.deep, e.items) {
                    (Some(b), Some(n)) => format!("{} ({n})", human_size(b)),
                    (Some(b), None) => human_size(b),
                    (None, Some(1)) => "1 item".into(),
                    (None, Some(n)) => format!("{n} items"),
                    (None, None) => String::new(),
                }
            } else {
                human_size(e.size)
            }
        }
        ColumnId::Modified => date(e.mtime),
        ColumnId::Created => e.btime.map(date).unwrap_or_default(),
        ColumnId::Accessed => date(e.atime),
        ColumnId::Permissions => human_perms(e.mode, e.is_dir()),
        ColumnId::Owner => crate::users::user_name(e.uid),
        ColumnId::Group => crate::users::group_name(e.gid),
        ColumnId::Mime => match e.kind {
            Kind::Dir => "inode/directory".into(),
            Kind::Symlink { to_dir: true, .. } => "inode/directory".into(),
            _ => crate::mime::mime_of(&e.name).into(),
        },
        ColumnId::Extension => extension(e),
        ColumnId::Items => e.items.map_or_else(|| "—".into(), |n| n.to_string()),
        ColumnId::DeepSize if e.is_dir() => e.deep.map_or_else(|| "—".into(), human_size),
        ColumnId::DeepSize => human_size(e.size),
    }
}

/// Case-insensitive, with digit runs compared as numbers: a2 < a10.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return natural_ascii(a.as_bytes(), b.as_bytes()).then_with(|| a.cmp(b));
    }
    natural_chars(a, b)
}

fn natural_ascii(a: &[u8], b: &[u8]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (x, y) = (a[i], b[j]);
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let p = trim_zeros(&a[si..i]);
            let q = trim_zeros(&b[sj..j]);
            let o = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if o != Ordering::Equal {
                return o;
            }
        } else {
            let o = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
            if o != Ordering::Equal {
                return o;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

fn trim_zeros(s: &[u8]) -> &[u8] {
    let k = s.iter().position(|&c| c != b'0').unwrap_or(s.len());
    &s[k..]
}

fn natural_chars(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (p, q) = (take(&mut x), take(&mut y));
                let (pt, qt) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
                let o = pt.len().cmp(&qt.len()).then_with(|| pt.cmp(qt));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

fn by(col: ColumnId, a: &Entry, b: &Entry) -> Ordering {
    let name = || natural_cmp(&a.name.to_string_lossy(), &b.name.to_string_lossy());
    let o = match col {
        ColumnId::Name => Ordering::Equal,
        ColumnId::Size | ColumnId::DeepSize if a.is_dir() && b.is_dir() => {
            (a.deep, a.items).cmp(&(b.deep, b.items))
        }
        ColumnId::Size => a.size.cmp(&b.size),
        ColumnId::Modified => a.mtime.cmp(&b.mtime),
        ColumnId::Created => a.btime.cmp(&b.btime),
        ColumnId::Accessed => a.atime.cmp(&b.atime),
        ColumnId::Permissions => (a.mode & 0o7777).cmp(&(b.mode & 0o7777)),
        ColumnId::Items => a.items.cmp(&b.items),
        ColumnId::DeepSize => a.deep.unwrap_or(a.size).cmp(&b.deep.unwrap_or(b.size)),
        other => cell(other, a).cmp(&cell(other, b)),
    };
    o.then_with(name)
}

pub fn compare(spec: &SortSpec, a: &Entry, b: &Entry) -> Ordering {
    if spec.dirs_first && a.is_dir() != b.is_dir() {
        return if a.is_dir() {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    let o = by(spec.col, a, b);
    if spec.desc { o.reverse() } else { o }
}

pub fn sort(entries: &mut [Entry], spec: &SortSpec) {
    entries.sort_by(|a, b| compare(spec, a, b));
}

/// Permissions as words: "Owner: read & write · others: read". On folders
/// the x bit is "open" (enter and list), on files "run".
pub fn human_perms(mode: u32, dir: bool) -> String {
    let words = |bits: u32| -> &'static str {
        match (bits & 4 != 0, bits & 2 != 0, bits & 1 != 0) {
            (true, true, true) => "full",
            (true, true, false) => "read & write",
            (true, false, true) if dir => "read & open",
            (true, false, true) => "read & run",
            (true, false, false) => "read",
            (false, true, true) => "write & run",
            (false, true, false) => "write",
            (false, false, true) if dir => "open",
            (false, false, true) => "run",
            (false, false, false) => "no access",
        }
    };
    let (o, g, t) = (words(mode >> 6 & 7), words(mode >> 3 & 7), words(mode & 7));
    if o == g && g == t {
        format!("Everyone: {o}")
    } else if g == t {
        format!("Owner: {o} · others: {t}")
    } else {
        format!("Owner: {o} · group: {g} · others: {t}")
    }
}
