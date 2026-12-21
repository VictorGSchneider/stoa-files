use std::path::{Component, Path, PathBuf};

pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// `~` expanded and `.`/`..` folded, like `os.path.normpath(expanduser(p))`.
pub fn expand(p: &str, home: &Path) -> PathBuf {
    if p.is_empty() {
        return PathBuf::new();
    }
    let raw = match p.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(r) if r.starts_with('/') => home.join(&r[1..]),
        _ => PathBuf::from(p),
    };
    let mut out = PathBuf::new();
    for c in raw.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            Component::ParentDir if out.has_root() => {}
            c => out.push(c),
        }
    }
    out
}

pub fn tilde(p: &str, home: &Path) -> String {
    let h = home.to_string_lossy();
    if p == h {
        "~".into()
    } else if let Some(r) = p.strip_prefix(&format!("{h}/")) {
        format!("~/{r}")
    } else {
        p.into()
    }
}

/// Python's `fnmatch.fnmatchcase`: `*`, `?`, `[...]` with `!` negation.
pub fn fnmatch(name: &str, pat: &str) -> bool {
    let (n, p): (Vec<char>, Vec<char>) = (name.chars().collect(), pat.chars().collect());
    fn go(n: &[char], p: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|i| go(&n[i..], &p[1..])),
            Some('?') => !n.is_empty() && go(&n[1..], &p[1..]),
            Some('[') => match class(p) {
                Some((set, len)) => !n.is_empty() && set(n[0]) && go(&n[1..], &p[len..]),
                None => n.first() == Some(&'[') && go(&n[1..], &p[1..]),
            },
            Some(c) => n.first() == Some(c) && go(&n[1..], &p[1..]),
        }
    }
    go(&n, &p)
}

type Class = Box<dyn Fn(char) -> bool>;

fn class(p: &[char]) -> Option<(Class, usize)> {
    let mut i = 1;
    let neg = matches!(p.get(i), Some('!'));
    if neg {
        i += 1;
    }
    if p.get(i) == Some(&']') {
        i += 1;
    }
    let end = i + p[i..].iter().position(|&c| c == ']')?;
    let body: Vec<char> = p[1 + neg as usize..end].to_vec();
    let f = move |c: char| {
        let mut k = 0;
        let mut hit = false;
        while k < body.len() {
            if k + 2 < body.len() && body[k + 1] == '-' {
                hit |= body[k] <= c && c <= body[k + 2];
                k += 3;
            } else {
                hit |= body[k] == c;
                k += 1;
            }
        }
        hit != neg
    };
    Some((Box::new(f), end + 1))
}
