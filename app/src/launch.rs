//! Opening files and the system's own terminal. No shell: paths go as arguments.
use files_core::config::Config;
use std::path::Path;
use std::process::{Command, Stdio};

const TERMINALS: [&str; 7] = [
    "kitty",
    "foot",
    "wezterm",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "xterm",
];

/// Whether `bin` is an executable on $PATH.
pub fn on_path(bin: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p).any(|d| {
            std::fs::metadata(d.join(bin))
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}

/// The terminal to run: the one fixed in settings, else xdg-terminal-exec, $TERMINAL, then a known list.
pub fn terminal_command(cfg: &Config, which: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    if let Some(t) = &cfg.terminal {
        return Some(vec![t.clone()]);
    }
    if which("xdg-terminal-exec") {
        return Some(vec!["xdg-terminal-exec".into()]);
    }
    if let Some(t) = std::env::var("TERMINAL").ok().filter(|t| which(t)) {
        return Some(vec![t]);
    }
    TERMINALS
        .iter()
        .find(|t| which(t))
        .map(|t| vec![t.to_string()])
}

/// Starts `c` detached and reaps it on a thread, so it never lingers as a zombie.
pub fn spawn(mut c: Command) -> std::io::Result<()> {
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// What the user typed in the path bar: `~` is home, relative is from `cur`.
pub fn expand_input(input: &str, home: &Path, cur: &Path) -> std::path::PathBuf {
    let raw = if input == "~" {
        home.to_path_buf()
    } else if let Some(rest) = input.strip_prefix("~/") {
        home.join(rest)
    } else {
        cur.join(input)
    };
    let mut out = std::path::PathBuf::new();
    for c in raw.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

pub fn open_terminal(cfg: &Config, dir: &Path) -> Result<(), String> {
    let argv = terminal_command(cfg, on_path).ok_or("No terminal found: set one in Settings")?;
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..]).current_dir(dir);
    spawn(c).map_err(|e| format!("Could not start {}: {e}", argv[0]))
}

pub fn open(path: &Path) -> Result<(), String> {
    let mut c = Command::new("xdg-open");
    c.arg(path);
    spawn(c).map_err(|e| format!("Could not open: {e}"))
}
