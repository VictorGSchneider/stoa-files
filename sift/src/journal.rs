use crate::paths::{expand, now, tilde};
use crate::plan::{Step, free_name, move_file, plan_with};
use crate::rule::{Rule, RuleError};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

/// Where the rules and the journal live; `from_env` gives stoa-sift's paths.
#[derive(Debug, Clone)]
pub struct Store {
    pub config: PathBuf,
    pub state: PathBuf,
    pub home: PathBuf,
}

/// One move from the journal.
#[derive(Debug, Clone)]
pub struct Move {
    pub id: String,
    pub at: f64,
    pub rule: String,
    pub from: PathBuf,
    pub to: PathBuf,
    pub undone: bool,
    pub undone_at: f64,
    pub failed: String,
}

fn new_id() -> String {
    let mut b = [0u8; 6];
    use std::io::Read;
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b));
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Store {
    pub fn from_env() -> Store {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let var = |k: &str, d: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(d))
        };
        Store {
            config: var("XDG_CONFIG_HOME", ".config").join("stoa/sift.json"),
            state: var("XDG_STATE_HOME", ".local/state").join("stoa/sift"),
            home,
        }
    }

    pub fn load(&self) -> Vec<Rule> {
        let Ok(b) = std::fs::read(&self.config) else {
            return vec![];
        };
        let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        v["rules"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|r| serde_json::from_value(r.clone()).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn save(&self, rules: &[Rule]) -> std::io::Result<()> {
        std::fs::create_dir_all(self.config.parent().expect("has a parent"))?;
        let tmp = self.config.with_extension("tmp");
        let mut text = serde_json::to_string_pretty(&json!({ "rules": rules }))?;
        text.push('\n');
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, &self.config)
    }

    /// The watcher and the window may act at the same moment.
    fn lock(&self) -> std::io::Result<std::fs::File> {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.state)?;
        let f = std::fs::File::create(self.state.join("lock"))?;
        // SAFETY: a valid descriptor; released when `f` is dropped.
        unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) };
        Ok(f)
    }

    fn log(&self, entry: &Value) -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.state.join("journal.jsonl"))?;
        writeln!(f, "{entry}")?;
        f.sync_all()
    }

    /// Moves, newest first.
    pub fn history(&self, limit: usize) -> Vec<Move> {
        let Ok(text) = std::fs::read_to_string(self.state.join("journal.jsonl")) else {
            return vec![];
        };
        let mut order = vec![];
        let mut moves: HashMap<String, Move> = HashMap::new();
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        for line in text.lines() {
            let Ok(e) = serde_json::from_str::<Value>(line) else {
                continue;
            }; // cut short by a crash
            let id = s(&e["id"]);
            match e["do"].as_str() {
                Some("move") => {
                    order.push(id.clone());
                    moves.insert(
                        id.clone(),
                        Move {
                            id,
                            at: e["at"].as_f64().unwrap_or(0.0),
                            rule: s(&e["rule"]),
                            from: s(&e["from"]).into(),
                            to: s(&e["to"]).into(),
                            undone: false,
                            undone_at: 0.0,
                            failed: String::new(),
                        },
                    );
                }
                Some("undo") => {
                    if let Some(m) = moves.get_mut(&id) {
                        m.undone = true;
                        m.undone_at = e["at"].as_f64().unwrap_or(0.0);
                    }
                }
                Some("failed") => {
                    if let Some(m) = moves.get_mut(&id) {
                        m.failed = s(&e["why"]);
                    }
                }
                _ => {}
            }
        }
        order
            .iter()
            .rev()
            .filter_map(|id| moves.get(id).cloned())
            .take(limit)
            .collect()
    }

    /// Carry out a plan. Returns (moves done, problems).
    pub fn run(&self, steps: &[Step]) -> (Vec<Move>, Vec<String>) {
        let (mut done, mut problems) = (vec![], vec![]);
        let Ok(_lock) = self.lock() else {
            return (done, vec!["could not take the Sift lock".into()]);
        };
        for s in steps {
            let Some(rule) = &s.rule else { continue };
            let mut id = new_id();
            for _ in 0..5 {
                let to = free_name(&s.target, &HashSet::new());
                let at = now();
                let entry = json!({"do": "move", "id": id, "at": at, "rule": rule.name, "from": s.source.to_string_lossy(), "to": to.to_string_lossy()});
                let r = std::fs::create_dir_all(to.parent().unwrap_or(Path::new("/")))
                    .and_then(|_| self.log(&entry))
                    .and_then(|_| move_file(&s.source, &to, true));
                match r {
                    Ok(()) => {
                        done.push(Move {
                            id: id.clone(),
                            at,
                            rule: rule.name.clone(),
                            from: s.source.clone(),
                            to,
                            undone: false,
                            undone_at: 0.0,
                            failed: String::new(),
                        });
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        let _ = self.log(&json!({"do": "failed", "id": id, "why": "name taken"}));
                        id = new_id();
                    }
                    Err(e) => {
                        let _ = self.log(&json!({"do": "failed", "id": id, "why": e.to_string()}));
                        problems.push(format!(
                            "{}: {e}",
                            s.source.file_name().unwrap_or_default().to_string_lossy()
                        ));
                        break;
                    }
                }
            }
        }
        (done, problems)
    }

    /// Put a file back. Returns where it went.
    pub fn undo(&self, id: &str) -> Result<PathBuf, RuleError> {
        let _lock = self.lock().map_err(|e| RuleError(e.to_string()))?;
        let m = self.history(usize::MAX).into_iter().find(|m| m.id == id);
        let Some(m) = m.filter(|m| !m.undone && m.failed.is_empty()) else {
            return Err(RuleError("Nothing to undo there".into()));
        };
        if !m.to.is_file() {
            return Err(RuleError(format!(
                "{} is not there any more",
                tilde(&m.to.to_string_lossy(), &self.home)
            )));
        }
        let back = free_name(&m.from, &HashSet::new());
        std::fs::create_dir_all(back.parent().unwrap_or(Path::new("/")))
            .and_then(|_| move_file(&m.to, &back, true))
            .map_err(|e| RuleError(format!("Could not move it back: {e}")))?;
        let _ = self.log(&json!({"do": "undo", "id": id, "at": now()}));
        Ok(back)
    }

    /// Run every enabled rule; a file the user put back stays put.
    pub fn run_enabled(&self, settle: f64) -> (Vec<Move>, Vec<String>) {
        let rules: Vec<Rule> = self.load().into_iter().filter(|r| r.enabled).collect();
        let mut folders: Vec<PathBuf> = vec![];
        for r in &rules {
            let f = expand(&r.folder, &self.home);
            if !folders.contains(&f) {
                folders.push(f);
            }
        }
        let (mut done, mut problems) = (vec![], vec![]);
        for folder in folders {
            let undone: BTreeMap<PathBuf, f64> = self
                .history(usize::MAX)
                .into_iter()
                .rev()
                .filter(|m| m.undone)
                .map(|m| (m.from, m.undone_at))
                .collect();
            let steps: Vec<Step> = plan_with(&rules, &folder, now(), &self.home, settle)
                .into_iter()
                .filter(|s| match std::fs::symlink_metadata(&s.source) {
                    Ok(st) => !undone
                        .get(&s.source)
                        .is_some_and(|at| (st.ctime() as f64) <= at + 2.0),
                    Err(_) => false,
                })
                .collect();
            let (d, p) = self.run(&steps);
            done.extend(d);
            problems.extend(p);
        }
        (done, problems)
    }
}
