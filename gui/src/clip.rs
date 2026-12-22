//! Copy and paste of files: our own clipboard plus the Wayland one, through
//! wl-copy/wl-paste, as `text/uri-list` (and GNOME's copy/cut list on paste).
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub paths: Vec<PathBuf>,
    /// Cut: the paste moves instead of copying.
    pub cut: bool,
}

pub fn uri_list(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| format!("file://{}\r\n", files_core::trash::encode_path(p)))
        .collect()
}

pub fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://"))
        .map(|l| l.strip_prefix("localhost").unwrap_or(l))
        .filter(|l| l.starts_with('/'))
        .map(|l| PathBuf::from(std::ffi::OsString::from_vec(unescape(l))))
        .collect()
}

fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => (out.push(v), i += 3),
            (c, _) => (out.push(c), i += 1),
        };
    }
    out
}

/// What a paste takes, given the types on offer and a way to fetch one.
pub fn from_system(
    types: &[String],
    fetch: impl Fn(&str) -> Option<String>,
    ours: Option<&Clip>,
) -> Option<Clip> {
    let has = |t: &str| types.iter().any(|x| x == t);
    if has("x-special/gnome-copied-files") {
        let t = fetch("x-special/gnome-copied-files")?;
        let (verb, rest) = t.split_once('\n').unwrap_or((&t, ""));
        return Some(Clip {
            paths: parse_uri_list(rest),
            cut: verb.trim() == "cut",
        });
    }
    if has("text/uri-list") {
        let paths = parse_uri_list(&fetch("text/uri-list")?);
        let cut = ours.is_some_and(|o| o.cut && o.paths == paths);
        return (!paths.is_empty()).then_some(Clip { paths, cut });
    }
    None
}

/// Offers `paths` to other apps; false when wl-copy is missing.
pub fn publish(paths: &[PathBuf]) -> bool {
    let mut c = std::process::Command::new("wl-copy");
    c.args(["--type", "text/uri-list"])
        .stdin(std::process::Stdio::piped());
    let Ok(mut child) = c
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    use std::io::Write;
    let ok = child
        .stdin
        .take()
        .is_some_and(|mut i| i.write_all(uri_list(paths).as_bytes()).is_ok());
    std::thread::spawn(move || child.wait());
    ok
}

/// The system clipboard's files, or `ours` without wl-paste. Blocks: call off the UI thread.
pub fn read(ours: Option<Clip>) -> Option<Clip> {
    let run = |args: &[&str]| {
        let o = std::process::Command::new("wl-paste")
            .args(args)
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let Some(types) = run(&["--list-types"]) else {
        return ours;
    };
    let types: Vec<String> = types.lines().map(String::from).collect();
    from_system(
        &types,
        |t| run(&["--no-newline", "--type", t]),
        ours.as_ref(),
    )
}
