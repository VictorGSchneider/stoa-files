use crate::paths::{expand, tilde};
use std::path::Path;

pub const TYPES: &[(&str, &str)] = &[
    (
        "image",
        "jpg jpeg png gif webp heic avif svg bmp tiff raw cr2 nef",
    ),
    ("video", "mp4 mkv mov avi webm m4v"),
    ("audio", "mp3 flac ogg opus wav m4a"),
    ("document", "pdf doc docx odt rtf txt md epub"),
    ("spreadsheet", "xls xlsx ods csv"),
    ("presentation", "ppt pptx odp"),
    ("archive", "zip tar gz tgz bz2 xz zst 7z rar"),
    ("disk image", "iso img"),
    ("package", "deb rpm appimage flatpakref apk exe msi dmg"),
];
pub const FIELDS: &[&str] = &["name", "ext", "type", "year", "month", "day", "date"];

/// What is wrong with a rule, worded for the person who wrote it.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleError(pub String);

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for RuleError {}

fn new_id() -> String {
    let mut b = [0u8; 4];
    use std::io::Read;
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b));
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// When a file directly inside `folder` meets every condition, rename and/or
/// move it. The same JSON as stoa-sift; unknown keys are ignored.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Rule {
    pub name: String,
    pub folder: String,
    pub types: Vec<String>,
    pub pattern: String,
    pub older_days: u64,
    pub larger_mb: u64,
    pub rename: String,
    pub move_to: String,
    pub enabled: bool,
    pub id: String,
}

impl Default for Rule {
    fn default() -> Self {
        Rule {
            name: String::new(),
            folder: String::new(),
            types: vec![],
            pattern: String::new(),
            older_days: 0,
            larger_mb: 0,
            rename: String::new(),
            move_to: String::new(),
            enabled: false,
            id: new_id(),
        }
    }
}

fn err(s: impl Into<String>) -> Result<(), RuleError> {
    Err(RuleError(s.into()))
}

fn real(p: &Path) -> std::path::PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

impl Rule {
    pub fn check(&self, home: &Path) -> Result<(), RuleError> {
        if self.name.trim().is_empty() {
            return err("Give the rule a name");
        }
        let f = expand(&self.folder, home);
        if self.folder.is_empty() || !f.is_absolute() {
            return err("Choose the folder to watch");
        }
        if real(&f) == Path::new("/") || real(&f) == real(home) {
            return err("Your whole home is too wide: choose a folder inside it");
        }
        if self.types.is_empty()
            && self.pattern.is_empty()
            && self.older_days == 0
            && self.larger_mb == 0
        {
            return err("Add at least one condition, or the rule would take every file");
        }
        if self.rename.is_empty() && self.move_to.is_empty() {
            return err("Say what to do: rename, move, or both");
        }
        if self.rename.contains('/') {
            return err("A name cannot have “/”: use “Move to” for folders");
        }
        for text in [&self.rename, &self.move_to] {
            for word in fields_in(text) {
                if !FIELDS.contains(&word) {
                    let all: Vec<String> = FIELDS.iter().map(|f| format!("{{{f}}}")).collect();
                    return err(format!("{{{word}}} is not a field. Use: {}", all.join(" ")));
                }
            }
        }
        Ok(())
    }

    /// The rule as a person would say it.
    pub fn sentence(&self, home: &Path) -> String {
        let what = if self.types.is_empty() {
            "any file".to_string()
        } else {
            self.types.join(" or ")
        };
        let mut parts = vec![];
        if !self.pattern.is_empty() {
            parts.push(format!("is named like {}", self.pattern));
        }
        if self.larger_mb > 0 {
            parts.push(format!("is over {} MB", self.larger_mb));
        }
        if self.older_days > 0 {
            parts.push(format!("has not changed for {} days", self.older_days));
        }
        let mut then = vec![];
        if !self.rename.is_empty() {
            then.push(format!("rename it to {}", self.rename));
        }
        if !self.move_to.is_empty() {
            then.push(format!("move it to {}", tilde(&self.move_to, home)));
        }
        let head = format!("When {what} in {}", tilde(&self.folder, home));
        let mid = if parts.is_empty() {
            String::new()
        } else {
            format!(" {}", parts.join(" and "))
        };
        format!("{head}{mid}: {}.", then.join(" and "))
    }
}

/// The words inside `{...}`, like `re.findall(r"\{([^}]*)\}")`.
pub(crate) fn fields_in(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(a) = rest.find('{') {
        let Some(b) = rest[a + 1..].find('}') else {
            break;
        };
        out.push(&rest[a + 1..a + 1 + b]);
        rest = &rest[a + 2 + b..];
    }
    out
}
