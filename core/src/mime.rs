//! File type from the name, using shared-mime-info's globs2 (read once).
use std::collections::HashMap;
use std::ffi::OsStr;
use std::sync::OnceLock;

struct Globs {
    suffix: HashMap<String, (u32, usize, &'static str)>,
    literal: HashMap<String, &'static str>,
}

fn load() -> Globs {
    let mut g = Globs {
        suffix: HashMap::new(),
        literal: HashMap::new(),
    };
    let dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for dir in dirs.split(':').rev() {
        let Ok(text) = std::fs::read_to_string(format!("{dir}/mime/globs2")) else {
            continue;
        };
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut f = line.splitn(4, ':');
            let (Some(w), Some(m), Some(p)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            let Ok(w) = w.parse::<u32>() else { continue };
            let mime: &'static str = Box::leak(m.to_owned().into_boxed_str());
            if let Some(ext) = p
                .strip_prefix("*.")
                .filter(|e| !e.contains(['*', '?', '[']))
            {
                let key = ext.to_lowercase();
                let new = (w, key.len(), mime);
                let keep = g
                    .suffix
                    .get(&key)
                    .is_some_and(|old| (old.0, old.1) >= (w, new.1));
                if !keep {
                    g.suffix.insert(key, new);
                }
            } else if !p.contains(['*', '?', '[']) {
                g.literal.entry(p.to_lowercase()).or_insert(mime);
            }
        }
    }
    g
}

/// `application/octet-stream` when nothing matches.
pub fn mime_of(name: &OsStr) -> &'static str {
    static GLOBS: OnceLock<Globs> = OnceLock::new();
    let g = GLOBS.get_or_init(load);
    let name = name.to_string_lossy();
    if !g.literal.is_empty()
        && let Some(m) = g.literal.get(&name.to_lowercase())
    {
        return m;
    }
    let mut best: Option<(u32, usize, &'static str)> = None;
    let mut key = String::new();
    for (i, _) in name.match_indices('.') {
        key.clear();
        key.extend(name[i + 1..].chars().flat_map(char::to_lowercase));
        if let Some(&hit) = g.suffix.get(&key)
            && best.is_none_or(|b| (hit.0, hit.1) > (b.0, b.1))
        {
            best = Some(hit);
        }
    }
    best.map_or("application/octet-stream", |b| b.2)
}
