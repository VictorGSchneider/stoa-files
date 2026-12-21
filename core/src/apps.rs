//! "Open with": the apps that handle a MIME type, from the .desktop files and
//! mimeapps.list, and the command line an app's Exec gives for a file.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    /// The desktop file id, like `org.gnome.Loupe.desktop`.
    pub id: String,
    pub name: String,
    pub exec: String,
    pub terminal: bool,
    pub mimes: Vec<String>,
}

/// The `[Desktop Entry]` group of a .desktop file; None for what a menu hides.
pub fn parse_desktop(id: &str, text: &str) -> Option<App> {
    let (mut inside, mut app) = (
        false,
        App {
            id: id.into(),
            name: String::new(),
            exec: String::new(),
            terminal: false,
            mimes: vec![],
        },
    );
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        match (k.trim(), v.trim()) {
            ("Type", t) if t != "Application" => return None,
            ("NoDisplay" | "Hidden", "true") => return None,
            ("Name", v) => app.name = v.into(),
            ("Exec", v) => app.exec = v.into(),
            ("Terminal", v) => app.terminal = v == "true",
            ("MimeType", v) => app.mimes = list(v),
            _ => {}
        }
    }
    (!app.exec.is_empty()).then_some(app)
}

fn list(v: &str) -> Vec<String> {
    v.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// The entries of `group` for `mime` across mimeapps.list files, first file first.
fn assoc(lists: &[String], group: &str, mime: &str) -> Vec<String> {
    let mut out = vec![];
    for text in lists {
        let mut inside = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                inside = line == group;
            } else if let Some((k, v)) = line.split_once('=').filter(|_| inside)
                && k.trim() == mime
            {
                out.extend(list(v));
            }
        }
    }
    out
}

/// Apps for `mime`: defaults, added associations, then every app listing it
/// (text/* also gets text/plain's apps). Removed associations drop out.
pub fn apps_for(mime: &str, apps: &[App], lists: &[String]) -> Vec<App> {
    let removed = assoc(lists, "[Removed Associations]", mime);
    let mut ids = assoc(lists, "[Default Applications]", mime);
    ids.extend(assoc(lists, "[Added Associations]", mime));
    fn listing(apps: &[App], m: &str) -> Vec<String> {
        apps.iter()
            .filter(|a| a.mimes.iter().any(|x| x == m))
            .map(|a| a.id.clone())
            .collect()
    }
    ids.extend(listing(apps, mime));
    if mime.starts_with("text/") {
        ids.extend(listing(apps, "text/plain"));
    }
    let mut out: Vec<App> = vec![];
    for id in ids {
        if removed.contains(&id) || out.iter().any(|a| a.id == id) {
            continue;
        }
        if let Some(a) = apps.iter().find(|a| a.id == id) {
            out.push(a.clone());
        }
    }
    out
}

/// The argv `exec` gives for `path`: split per the Desktop Entry spec's
/// quoting, `%f %F` → the path, `%u %U` → its file:// URI, `%%` → `%`, other
/// field codes dropped. No shell anywhere.
pub fn command(exec: &str, path: &Path) -> Vec<OsString> {
    // Value-level escapes first, then the Exec quoting.
    let exec = exec.replace("\\s", " ").replace("\\\\", "\\");
    let (mut words, mut cur, mut quoted, mut any) = (vec![], String::new(), false, false);
    let mut it = exec.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            '\\' if quoted => cur.extend(it.next()),
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        words.push(cur);
    }
    let uri = || {
        let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        OsString::from(format!("file://{}", crate::trash::encode_path(&abs)))
    };
    let mut out = vec![];
    for w in words {
        match w.as_str() {
            "%f" | "%F" => out.push(path.as_os_str().to_owned()),
            "%u" | "%U" => out.push(uri()),
            _ => {
                let (mut s, mut it) = (String::new(), w.chars());
                while let Some(c) = it.next() {
                    if c != '%' {
                        s.push(c);
                    } else if it.next() == Some('%') {
                        s.push('%');
                    }
                }
                if !s.is_empty() || !w.starts_with('%') {
                    out.push(s.into());
                }
            }
        }
    }
    out
}

fn env_dir(var: &str, home_rel: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(home_rel)
        })
}

fn env_dirs(var: &str, default: &str) -> Vec<PathBuf> {
    let v = std::env::var(var).ok().filter(|v| !v.is_empty());
    v.as_deref()
        .unwrap_or(default)
        .split(':')
        .map(PathBuf::from)
        .collect()
}

fn data_dirs() -> Vec<PathBuf> {
    let mut d = vec![env_dir("XDG_DATA_HOME", ".local/share")];
    d.extend(env_dirs("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    d
}

/// Every .desktop app; the first one with an id wins, as the spec says.
pub fn installed() -> Vec<App> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<App>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if p.extension().is_some_and(|x| x == "desktop") {
                let rel = p
                    .strip_prefix(base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('/', "-");
                if out.iter().all(|a| a.id != rel)
                    && let Some(a) = std::fs::read_to_string(&p)
                        .ok()
                        .and_then(|t| parse_desktop(&rel, &t))
                {
                    out.push(a);
                }
            }
        }
    }
    let mut out = vec![];
    for d in data_dirs() {
        let base = d.join("applications");
        walk(&base, &base, &mut out);
    }
    out
}

/// The mimeapps.list files, most important first.
pub fn mimeapps_lists() -> Vec<String> {
    let mut files = vec![env_dir("XDG_CONFIG_HOME", ".config").join("mimeapps.list")];
    files.extend(
        env_dirs("XDG_CONFIG_DIRS", "/etc/xdg")
            .into_iter()
            .map(|d| d.join("mimeapps.list")),
    );
    files.extend(
        data_dirs()
            .into_iter()
            .map(|d| d.join("applications/mimeapps.list")),
    );
    files
        .iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect()
}

/// Apps on this system for `mime`, default first.
pub fn for_mime(mime: &str) -> Vec<App> {
    apps_for(mime, &installed(), &mimeapps_lists())
}
