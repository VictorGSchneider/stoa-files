//! The `:` command line: parsing, and file operations that never replace.
use files_core::columns::ColumnId;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Cd(String),
    Mkdir(String),
    Touch(String),
    Mv(String),
    Cp(String),
    Rm,
    Open,
    Sort(ColumnId),
    Hidden,
    Du,
    Sha(Option<String>),
    Tab(Option<String>),
    Term,
    Undo,
}

/// What each command does, for the list shown while typing.
pub const COMMANDS: &[(&str, &str)] = &[
    ("cd <path>", "go to a folder; ~ and .. work"),
    ("mkdir <name>", "new folder here"),
    ("touch <name>", "new empty file"),
    ("mv <new name>", "rename the selection"),
    ("cp <new name>", "duplicate the selection"),
    ("rm", "move the selection to the Trash"),
    ("open", "open with the default app"),
    ("sort name|size|date|kind", "order this view"),
    ("hidden", "show or hide dotfiles"),
    ("du", "measure folder sizes here"),
    (
        "sha [expected]",
        "SHA-256 of the selection, checked against expected",
    ),
    ("tab [path]", "open a tab, here or at a path"),
    ("term", "open a terminal here"),
    ("undo", "undo the last rename or new item"),
];

pub fn suggest(prefix: &str) -> Vec<(&'static str, &'static str)> {
    let word = prefix.split_whitespace().next().unwrap_or("");
    COMMANDS
        .iter()
        .filter(|c| c.0.starts_with(word))
        .copied()
        .collect()
}

fn name(cmd: &str, arg: &str) -> Result<String, String> {
    match arg {
        "" => Err(format!("{cmd} needs a name")),
        "." | ".." => Err(format!("“{arg}” cannot be a name")),
        a if a.contains('/') => Err("a name, not a path: use cd to go elsewhere".into()),
        a => Ok(a.to_string()),
    }
}

pub fn parse(line: &str) -> Result<Cmd, String> {
    let line = line.trim();
    let (cmd, arg) = line
        .split_once(char::is_whitespace)
        .map_or((line, ""), |(c, a)| (c, a.trim()));
    let opt = || (!arg.is_empty()).then(|| arg.to_string());
    Ok(match cmd {
        "cd" => Cmd::Cd(if arg.is_empty() {
            "~".into()
        } else {
            arg.into()
        }),
        "mkdir" => Cmd::Mkdir(name(cmd, arg)?),
        "touch" => Cmd::Touch(name(cmd, arg)?),
        "mv" => Cmd::Mv(name(cmd, arg)?),
        "cp" => Cmd::Cp(name(cmd, arg)?),
        "rm" => Cmd::Rm,
        "open" => Cmd::Open,
        "sort" => Cmd::Sort(match arg {
            "name" => ColumnId::Name,
            "size" => ColumnId::Size,
            "date" => ColumnId::Modified,
            "kind" => ColumnId::Mime,
            _ => return Err("sort by name, size, date or kind".into()),
        }),
        "hidden" => Cmd::Hidden,
        "du" => Cmd::Du,
        "sha" => Cmd::Sha(opt()),
        "tab" => Cmd::Tab(opt()),
        "term" => Cmd::Term,
        "undo" => Cmd::Undo,
        "" => return Err("type a command; the list shows them".into()),
        c => return Err(format!("{c}: no such command")),
    })
}

/// What `undo` can take back.
#[derive(Debug, Clone, PartialEq)]
pub enum Undo {
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
    Created(PathBuf),
    /// A queue job; undone by another job.
    Op(files_ops::Undo),
}

pub fn make_dir(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let p = dir.join(name);
    std::fs::create_dir(&p)?;
    Ok(p)
}

pub fn touch(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let p = dir.join(name);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)?;
    Ok(p)
}

/// Rename in place; fails if the new name is taken (RENAME_NOREPLACE).
pub fn rename(path: &Path, new: &str) -> std::io::Result<PathBuf> {
    let to = path.with_file_name(new);
    no_replace(path, &to)?;
    Ok(to)
}

fn no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| {
        std::ffi::CString::new(p.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))
    };
    let (a, b) = (c(from)?, c(to)?);
    // SAFETY: two valid C strings; AT_FDCWD for relative paths.
    let r = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// A copy of a file next to it; fails if the new name is taken.
pub fn duplicate(path: &Path, new: &str) -> std::io::Result<PathBuf> {
    if path.is_dir() {
        return Err(std::io::Error::other("cp copies files, not folders"));
    }
    let to = path.with_file_name(new);
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&to)?;
    std::io::copy(&mut std::fs::File::open(path)?, &mut out)?;
    Ok(to)
}

pub fn undo(u: &Undo) -> std::io::Result<()> {
    match u {
        Undo::Op(_) => Err(std::io::Error::other("runs in the queue")),
        Undo::Renamed { from, to } => no_replace(to, from),
        Undo::Created(p) if p.is_dir() => std::fs::remove_dir(p),
        Undo::Created(p) => match std::fs::metadata(p) {
            Ok(m) if m.len() == 0 => std::fs::remove_file(p),
            Ok(_) => Err(std::io::Error::other("it has content now: left alone")),
            Err(e) => Err(e),
        },
    }
}
