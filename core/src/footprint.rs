//! Measuring, remembering and suggesting: a port of StoaLinux's
//! `stoa_footprint/core.py`, reading and writing the same history files.
use std::collections::{BTreeMap, HashSet};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Files under 1 MiB are summed per folder, not listed.
pub const SMALL: u64 = 1 << 20;
const KEEP_SCANS: usize = 10;
const DEPTH_REMEMBERED: usize = 4;

#[derive(Debug, Default, Clone)]
pub struct Node {
    pub path: PathBuf,
    pub size: u64,
    /// The folder entry's own blocks.
    pub own: u64,
    pub is_dir: bool,
    pub mtime: f64,
    pub children: Vec<Node>,
    pub small: u64,
    pub unreadable: u32,
}

impl Node {
    pub fn name(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        )
    }
}

#[derive(Debug)]
pub struct Cancelled;

fn mtime(m: &std::fs::Metadata) -> f64 {
    m.mtime() as f64 + m.mtime_nsec() as f64 / 1e9
}

/// Measure `top`. Iterative (node_modules nests deep); hard links once; stays
/// on `top`'s filesystem. `cancel` is polled per folder.
pub fn scan(top: &Path, cancel: &dyn Fn() -> bool) -> Result<Node, Cancelled> {
    let st = std::fs::symlink_metadata(top).map_err(|_| Cancelled)?;
    let dev = st.dev();
    let mut seen = HashSet::new();
    // Arena of (node, parent index); built top-down, folded bottom-up.
    let mut arena: Vec<(Node, usize)> = vec![(
        Node {
            path: top.to_path_buf(),
            own: st.blocks() * 512,
            is_dir: true,
            mtime: mtime(&st),
            ..Default::default()
        },
        usize::MAX,
    )];
    let mut stack = vec![0usize];
    while let Some(i) = stack.pop() {
        if cancel() {
            return Err(Cancelled);
        }
        let Ok(rd) = std::fs::read_dir(&arena[i].0.path) else {
            arena[i].0.unreadable += 1;
            continue;
        };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            let is_dir = m.is_dir();
            if m.dev() != dev {
                continue; // another filesystem: a mount point or something under one
            }
            let size = m.blocks() * 512;
            if is_dir {
                arena.push((
                    Node {
                        path: e.path(),
                        own: size,
                        is_dir: true,
                        mtime: mtime(&m),
                        ..Default::default()
                    },
                    i,
                ));
                stack.push(arena.len() - 1);
                continue;
            }
            if m.nlink() > 1 && !seen.insert((m.dev(), m.ino())) {
                continue;
            }
            if size >= SMALL {
                arena.push((
                    Node {
                        path: e.path(),
                        size,
                        own: size,
                        mtime: mtime(&m),
                        ..Default::default()
                    },
                    i,
                ));
            } else {
                arena[i].0.small += size;
            }
        }
    }
    // Children always come after their parent: fold from the end.
    let mut kids: Vec<Vec<Node>> = vec![Vec::new(); arena.len()];
    for i in (0..arena.len()).rev() {
        let (mut n, parent) = std::mem::take(&mut arena[i]);
        let mut ch = std::mem::take(&mut kids[i]);
        if n.is_dir {
            n.size = n.own + n.small + ch.iter().map(|c| c.size).sum::<u64>();
            n.unreadable += ch.iter().map(|c| c.unreadable).sum::<u32>();
        }
        ch.sort_by_key(|c| std::cmp::Reverse(c.size));
        n.children = ch;
        if parent == usize::MAX {
            return Ok(n);
        }
        kids[parent].push(n);
    }
    unreachable!("the root is index 0")
}

fn state_home() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
}

/// The history file, named like the Python version names it.
pub fn store(path: &Path) -> PathBuf {
    use sha2::Digest;
    let h = sha2::Sha256::digest(path.as_os_str().as_bytes());
    let hex: String = h.iter().take(8).map(|b| format!("{b:02x}")).collect();
    state_home()
        .join("stoa/footprint")
        .join(format!("{hex}.json"))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Scan {
    pub at: f64,
    pub sizes: BTreeMap<String, u64>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct History {
    path: String,
    scans: Vec<Scan>,
}

fn load(path: &Path) -> Vec<Scan> {
    let Ok(b) = std::fs::read(store(path)) else {
        return vec![];
    };
    match serde_json::from_slice::<History>(&b) {
        Ok(h) if h.path == path.to_string_lossy() => h.scans,
        _ => vec![],
    }
}

fn rel(p: &Path, root: &Path) -> String {
    match p.strip_prefix(root) {
        Ok(r) if r.as_os_str().is_empty() => ".".into(),
        Ok(r) => r.to_string_lossy().into_owned(),
        Err(_) => p.to_string_lossy().into_owned(),
    }
}

/// Keep the sizes down to a few levels, one scan per 12 hours, the last ten.
pub fn remember(root: &Node, now: f64) -> std::io::Result<()> {
    let mut sizes = BTreeMap::new();
    let mut level = vec![root];
    for _ in 0..DEPTH_REMEMBERED {
        for n in &level {
            sizes.insert(rel(&n.path, &root.path), n.size);
        }
        level = level
            .iter()
            .flat_map(|n| n.children.iter())
            .filter(|c| c.is_dir && c.size >= 10 * SMALL)
            .collect();
    }
    let mut scans = load(&root.path);
    if scans.len() > 1 && scans.last().is_some_and(|s| now - s.at < 12.0 * 3600.0) {
        scans.pop();
    }
    scans.push(Scan { at: now, sizes });
    let keep = scans.len().saturating_sub(KEEP_SCANS);
    let h = History {
        path: root.path.to_string_lossy().into_owned(),
        scans: scans.split_off(keep),
    };
    let f = store(&root.path);
    std::fs::create_dir_all(f.parent().expect("has a parent"))?;
    let tmp = f.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(&h)?)?;
    std::fs::rename(tmp, f)
}

pub struct Previous {
    pub scan: Scan,
    pub path: PathBuf,
}

/// The scan to compare with: the newest from 12 h or more ago, else the oldest.
pub fn previous(path: &Path, now: f64) -> Option<Previous> {
    let scans = load(path);
    let old = scans.iter().rev().find(|s| now - s.at >= 12.0 * 3600.0);
    let scan = old.or(scans.first())?.clone();
    Some(Previous {
        scan,
        path: path.to_path_buf(),
    })
}

pub fn change(node: &Node, then: Option<&Previous>) -> Option<i64> {
    let then = then.filter(|_| node.is_dir)?;
    let was = then.scan.sizes.get(&rel(&node.path, &then.path))?;
    Some(node.size as i64 - *was as i64)
}

const MEDIA: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "webm", "jpg", "jpeg", "png", "heic", "raw", "flac", "mp3", "wav",
    "ogg", "gif",
];
const PACKED: &[&str] = &[
    "zip", "tar", "gz", "xz", "zst", "7z", "rar", "iso", "img", "qcow2", "bz2",
];
const MODELS: &[&str] = &["gguf", "safetensors", "ckpt", "pt", "pth", "onnx"];
const CODE_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".git",
    ".venv",
    "venv",
    ".cargo",
    ".rustup",
    ".npm",
    ".gradle",
    "Development",
    "build",
    ".dart_tool",
    ".nvm",
    "flutter",
    "site-packages",
];

pub fn kind(node: &Node, inherited: &'static str) -> &'static str {
    let name = node.name();
    let low = name.to_lowercase();
    if !node.is_dir {
        let ext = Path::new(&low)
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        for (exts, k) in [(MODELS, "models"), (MEDIA, "media"), (PACKED, "archives")] {
            if exts.contains(&ext.as_str()) {
                return k;
            }
        }
        return inherited;
    }
    if ["cache", ".cache", "caches", "cacheddata"].contains(&low.as_str())
        || node.path.ends_with("share/Trash")
    {
        return "cache";
    }
    if CODE_DIRS.contains(&name.as_str()) {
        return "code";
    }
    if name == "Models" {
        return "models";
    }
    if [
        "Pictures", "Videos", "Music", "Imagens", "Vídeos", "Músicas",
    ]
    .contains(&name.as_str())
    {
        return "media";
    }
    if inherited == "other" && name.starts_with('.') {
        return "apps";
    }
    inherited
}

pub struct Tip {
    pub title: &'static str,
    pub why: &'static str,
    pub size: u64,
    pub paths: Vec<PathBuf>,
    pub command: &'static str,
}

/// Only what the owning tool can make again, or is already in the Trash.
pub fn suggestions(root: &Node) -> Vec<Tip> {
    let (mut rebuilt, mut caches, mut trash) = (vec![], vec![], vec![]);
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        for c in n.children.iter().filter(|c| c.is_dir) {
            let name = c.name();
            if name == "node_modules" && n.path.join("package.json").is_file()
                || name == "target" && n.path.join("Cargo.toml").is_file()
            {
                rebuilt.push(c);
            } else if c.path.ends_with(".local/share/Trash") {
                trash.push(c);
            } else if n.name() == ".cache" && c.size >= 200 * SMALL && !name.contains("huggingface")
            {
                caches.push(c);
            } else if !c.children.is_empty() || c.small > 0 {
                stack.push(c);
            }
        }
    }
    let month = now() - 30.0 * 86400.0;
    let idle: Vec<&Node> = rebuilt
        .into_iter()
        .filter(|n| n.mtime < month && n.size >= 50 * SMALL)
        .collect();
    let mut tips = vec![];
    if let Some(t) = trash.first().filter(|t| t.size >= 50 * SMALL) {
        tips.push(Tip {
            title: "Empty the Trash",
            why: "Already thrown away; emptying it is final.",
            size: t.size,
            paths: vec![],
            command: "gio trash --empty",
        });
    }
    if !caches.is_empty() {
        tips.push(Tip {
            title: "Application caches",
            why: "Made again when the app needs them. Close the app first.",
            size: caches.iter().map(|n| n.size).sum(),
            paths: caches.iter().map(|n| n.path.clone()).collect(),
            command: "",
        });
    }
    if !idle.is_empty() {
        tips.push(Tip { title: "Build folders of idle projects", why: "node_modules and target untouched for a month; installing or building brings them back.", size: idle.iter().map(|n| n.size).sum(), paths: idle.iter().map(|n| n.path.clone()).collect(), command: "" });
    }
    tips.sort_by_key(|t| std::cmp::Reverse(t.size));
    tips
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Why this must not go to the Trash, or "".
pub fn protected(path: &Path, root: &Path, home: &Path) -> &'static str {
    if path == root {
        return "the folder being looked at";
    }
    if path == home || home.starts_with(path) {
        return "your home folder is inside it";
    }
    let Ok(rel) = path.strip_prefix(home) else {
        return "outside your home folder";
    };
    let r = rel.to_string_lossy();
    let vital = [
        ".config",
        ".local",
        ".local/share",
        ".local/state",
        ".local/bin",
        ".ssh",
        ".gnupg",
        ".local/share/Trash",
        ".local/share/keyrings",
        "Drive",
    ];
    if vital.contains(&r.as_ref()) || r.starts_with("Drive/") {
        return "your session or accounts depend on it";
    }
    ""
}

/// Rectangles (x, y, w, h) for sizes sorted large to small, as square as they
/// get (Bruls, Huizing and van Wijk).
pub fn squarify(
    sizes: &[f64],
    mut x: f64,
    mut y: f64,
    mut w: f64,
    mut h: f64,
) -> Vec<(f64, f64, f64, f64)> {
    let total: f64 = sizes.iter().sum();
    if total <= 0.0 || w <= 0.0 || h <= 0.0 {
        return vec![(x, y, 0.0, 0.0); sizes.len()];
    }
    let areas: Vec<f64> = sizes.iter().map(|s| s * w * h / total).collect();
    let worst = |sum: f64, big: f64, small: f64, side: f64| {
        (side * side * big / (sum * sum)).max(sum * sum / (side * side * small))
    };
    let (mut out, mut i) = (Vec::with_capacity(sizes.len()), 0);
    while i < areas.len() {
        if areas[i] <= 0.0 {
            out.extend(std::iter::repeat_n((x, y, 0.0, 0.0), areas.len() - i));
            break;
        }
        let side = w.min(h);
        let (mut j, mut row) = (i + 1, areas[i]);
        while j < areas.len()
            && areas[j] > 0.0
            && side > 0.0
            && worst(row + areas[j], areas[i], areas[j], side)
                <= worst(row, areas[i], areas[j - 1], side)
        {
            row += areas[j];
            j += 1;
        }
        let thick = if side > 0.0 { row / side } else { 0.0 };
        let mut at = 0.0;
        for a in &areas[i..j] {
            let len = if thick > 0.0 { a / thick } else { 0.0 };
            out.push(if w >= h {
                (x, y + at, thick, len)
            } else {
                (x + at, y, len, thick)
            });
            at += len;
        }
        if w >= h {
            x += thick;
            w = (w - thick).max(0.0);
        } else {
            y += thick;
            h = (h - thick).max(0.0);
        }
        i = j;
    }
    out
}

/// Sizes as Footprint writes them: "12 KiB", "3.4 GiB" (or kB, GB).
pub fn human(n: f64) -> String {
    let (k, names) = crate::units::scale();
    let mut n = n.abs();
    for unit in ["B", names[0], names[1], names[2]] {
        if n < k {
            return if unit == "B" || unit == names[0] || n >= 100.0 {
                format!("{n:.0} {unit}")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= k;
    }
    format!("{n:.1} {}", names[3])
}
