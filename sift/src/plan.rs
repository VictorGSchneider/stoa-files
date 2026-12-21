use crate::paths::{expand, fnmatch};
use crate::rule::{Rule, TYPES};
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const PARTIAL: &[&str] = &[
    ".part",
    ".partial",
    ".crdownload",
    ".tmp",
    ".download",
    ".aria2",
    ".!qb",
    ".opdownload",
];
/// Seconds without a change before a file counts as finished.
pub const SETTLE: f64 = 10.0;

#[derive(Debug, Clone)]
pub struct Step {
    pub source: PathBuf,
    pub rule: Option<Rule>,
    pub target: PathBuf,
    /// When no rule takes it.
    pub why_not: String,
}

fn ext_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn kind_of(name: &str) -> &'static str {
    let ext = ext_of(name);
    TYPES
        .iter()
        .find(|(_, exts)| exts.split(' ').any(|e| e == ext))
        .map_or("file", |(k, _)| k)
}

/// Why the rule does not take this file; empty when it does.
pub fn mismatch(rule: &Rule, name: &str, size: u64, mtime: f64, now: f64) -> String {
    let ext = ext_of(name);
    if !rule.types.is_empty()
        && !rule
            .types
            .iter()
            .any(|t| t == kind_of(name) || t.to_lowercase().trim_start_matches('.') == ext)
    {
        return format!("not {}", rule.types.join(" or "));
    }
    let globs: Vec<String> = rule
        .pattern
        .split(';')
        .map(|g| g.trim().to_lowercase())
        .filter(|g| !g.is_empty())
        .collect();
    let low = name.to_lowercase();
    if !globs.is_empty()
        && !globs.iter().any(|g| {
            if g.contains(['*', '?', '[']) {
                fnmatch(&low, g)
            } else {
                low.contains(g.as_str())
            }
        })
    {
        return format!("name is not like {}", rule.pattern);
    }
    if rule.larger_mb > 0 && size <= rule.larger_mb * 1_000_000 {
        return format!("under {} MB", rule.larger_mb);
    }
    if rule.older_days > 0 && now - mtime < rule.older_days as f64 * 86400.0 {
        return format!("changed in the last {} days", rule.older_days);
    }
    String::new()
}

/// Stem and extension, keeping ".tar.gz" together.
fn split(name: &str) -> (String, String) {
    let p = Path::new(name);
    let (mut stem, mut ext) = match (p.file_stem(), p.extension()) {
        (Some(s), Some(e)) => (
            s.to_string_lossy().into_owned(),
            format!(".{}", e.to_string_lossy()),
        ),
        _ => (name.to_string(), String::new()),
    };
    if let Some(s) = stem.strip_suffix(".tar") {
        ext = format!(".tar{ext}");
        stem = s.to_string();
    }
    (stem, ext)
}

fn local(t: f64) -> (i32, i32, i32) {
    let secs = t as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for the call.
    unsafe { libc::localtime_r(&secs, &mut tm) };
    (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
}

pub fn destination(rule: &Rule, source: &Path, mtime: f64, home: &Path) -> PathBuf {
    let mut folder = source.parent().unwrap_or(Path::new("/")).to_path_buf();
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (mut stem, ext) = split(&name);
    let (y, m, d) = local(mtime);
    let values = [
        ("name", stem.clone()),
        ("ext", ext.trim_start_matches('.').to_lowercase()),
        ("type", kind_of(&name).to_string()),
        ("year", y.to_string()),
        ("month", format!("{m:02}")),
        ("day", format!("{d:02}")),
        ("date", format!("{y}-{m:02}-{d:02}")),
    ];
    let fill = |text: &str| {
        let mut out = text.to_string();
        for (k, v) in &values {
            out = out.replace(&format!("{{{k}}}"), v);
        }
        out
    };
    if !rule.move_to.is_empty() {
        let to = expand(&fill(&rule.move_to), home);
        folder = expand(&folder.join(to).to_string_lossy(), home);
    }
    if !rule.rename.is_empty() {
        let s = fill(&rule.rename)
            .trim()
            .replace('/', "-")
            .trim_start_matches('.')
            .to_string();
        if !s.is_empty() {
            stem = s;
        }
    }
    folder.join(stem + &ext)
}

fn lexists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// `path`, or "name (2).ext" and so on when something is there.
pub fn free_name(path: &Path, taken: &HashSet<PathBuf>) -> PathBuf {
    if !taken.contains(path) && !lexists(path) {
        return path.to_path_buf();
    }
    let folder = path.parent().unwrap_or(Path::new("/"));
    let (stem, ext) = split(
        &path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    (2..)
        .map(|n| folder.join(format!("{stem} ({n}){ext}")))
        .find(|p| !taken.contains(p) && !lexists(p))
        .expect("some number is free")
}

/// `path` is "x (2).pdf" for target "x.pdf": filed before, not again.
fn numbered(path: &Path, target: &Path) -> bool {
    let name = |p: &Path| {
        split(
            &p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
    };
    let ((s1, e1), (s2, e2)) = (name(path), name(target));
    if path.parent() != target.parent() || e1 != e2 {
        return false;
    }
    s1.strip_prefix(&format!("{s2} ("))
        .and_then(|r| r.strip_suffix(')'))
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// What these rules would do to the files in `folder`, in name order.
pub fn plan(rules: &[Rule], folder: &Path, now: f64, home: &Path) -> Vec<Step> {
    plan_with(rules, folder, now, home, SETTLE)
}

pub fn plan_with(rules: &[Rule], folder: &Path, now: f64, home: &Path, settle: f64) -> Vec<Step> {
    let folder = expand(&folder.to_string_lossy(), home);
    let mine: Vec<&Rule> = rules
        .iter()
        .filter(|r| expand(&r.folder, home) == folder)
        .collect();
    let Ok(rd) = std::fs::read_dir(&folder) else {
        return vec![];
    };
    let mut entries: Vec<_> = rd
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e))
        .collect();
    entries.sort_by_key(|(n, _)| n.to_lowercase());
    let names: HashSet<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    let (mut steps, mut taken) = (vec![], HashSet::new());
    for (name, e) in &entries {
        let Ok(st) = std::fs::symlink_metadata(e.path()) else {
            continue;
        };
        if name.starts_with('.') || !st.is_file() {
            continue;
        }
        let mut step = Step {
            source: e.path(),
            rule: None,
            target: PathBuf::new(),
            why_not: String::new(),
        };
        let low = name.to_lowercase();
        let mtime = st.mtime() as f64 + st.mtime_nsec() as f64 / 1e9;
        let ctime = st.ctime() as f64 + st.ctime_nsec() as f64 / 1e9;
        if PARTIAL
            .iter()
            .any(|p| low.ends_with(p) || names.contains(format!("{name}{p}").as_str()))
        {
            step.why_not = "still downloading".into();
        } else if now - mtime.max(ctime) < settle {
            step.why_not = "just changed".into();
        } else {
            for r in &mine {
                let why = mismatch(r, name, st.len(), mtime, now);
                if !why.is_empty() {
                    if step.why_not.is_empty() {
                        step.why_not = why;
                    }
                    continue;
                }
                let target = destination(r, &step.source, mtime, home);
                if target == step.source || numbered(&step.source, &target) {
                    step.why_not = "already in place".into();
                    break;
                }
                step.rule = Some((*r).clone());
                step.why_not.clear();
                step.target = free_name(&target, &taken);
                taken.insert(step.target.clone());
                break;
            }
        }
        steps.push(step);
    }
    steps
}

/// Move without ever replacing an existing file. `try_link` false skips the
/// hard-link path, as across disks.
pub fn move_file(source: &Path, target: &Path, try_link: bool) -> std::io::Result<()> {
    if try_link {
        match std::fs::hard_link(source, target) {
            Ok(()) => return std::fs::remove_file(source),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(e),
            Err(e)
                if !matches!(
                    e.raw_os_error(),
                    Some(
                        libc::EXDEV | libc::EPERM | libc::EOPNOTSUPP | libc::ENOSYS | libc::EMLINK
                    )
                ) =>
            {
                return Err(e);
            }
            Err(_) => {}
        }
    }
    use std::os::unix::fs::OpenOptionsExt;
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(target)?;
    let copy = (|| {
        let mut inp = std::fs::File::open(source)?;
        std::io::copy(&mut inp, &mut out)?;
        let m = inp.metadata()?;
        out.set_permissions(m.permissions())?;
        out.set_modified(m.modified()?)?;
        if out.metadata()?.len() != m.len() {
            return Err(std::io::Error::other("the copy came out incomplete"));
        }
        Ok(())
    })();
    if let Err(e) = copy {
        let _ = std::fs::remove_file(target);
        return Err(e);
    }
    std::fs::remove_file(source)
}
