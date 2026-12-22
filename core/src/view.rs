//! How each folder is shown, fixed per folder, kept in one SQLite file.
//!
//! A row is found by path when the folder there is still the same one
//! (same device, inode and birth time); otherwise by (dev, ino, birth), which
//! means the folder was renamed. A folder that only reuses an inode is new.
use crate::columns::{ColumnId, SortSpec};
use crate::config::Config;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ViewMode {
    #[default]
    List,
    Icons,
    Compact,
    /// Miller columns: each folder opens in a column to the right.
    Columns,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ColumnSpec {
    pub id: ColumnId,
    pub width: u32,
    pub visible: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct ViewConfig {
    pub mode: ViewMode,
    pub columns: Vec<ColumnSpec>,
    pub sort: SortSpec,
    pub show_hidden: bool,
    pub zoom: u8,
}

impl Default for ViewConfig {
    fn default() -> Self {
        let col = |id, width| ColumnSpec {
            id,
            width,
            visible: true,
        };
        ViewConfig {
            mode: ViewMode::List,
            columns: vec![
                col(ColumnId::Name, 320),
                col(ColumnId::Size, 130),
                col(ColumnId::Modified, 140),
                col(ColumnId::Mime, 160),
            ],
            sort: SortSpec {
                col: ColumnId::Name,
                desc: false,
                dirs_first: true,
            },
            show_hidden: false,
            zoom: 100,
        }
    }
}

pub struct ViewStore {
    db: Connection,
    path: std::path::PathBuf,
}

fn identity(dir: &Path) -> Option<(i64, i64, i64)> {
    let m = std::fs::metadata(dir).ok()?;
    let birth = m
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64);
    Some((m.dev() as i64, m.ino() as i64, birth))
}

impl ViewStore {
    /// The database file, to open more connections from other threads.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn open(db: &Path) -> rusqlite::Result<ViewStore> {
        let path = db.to_path_buf();
        if let Some(p) = db.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let db = Connection::open(db)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS views (path BLOB PRIMARY KEY, dev INTEGER, ino INTEGER, birth INTEGER, json TEXT);
            CREATE INDEX IF NOT EXISTS views_id ON views(dev, ino, birth);")?;
        Ok(ViewStore { db, path })
    }

    pub fn get(&self, dir: &Path) -> Option<ViewConfig> {
        self.get_at(dir, identity(dir)?)
    }

    /// `get` with the folder's (dev, ino, birth) already known. Birth 0 means
    /// the filesystem has no birth time: then only the path can match, since
    /// a reused inode would look exactly like a rename.
    pub fn get_at(&self, dir: &Path, id: (i64, i64, i64)) -> Option<ViewConfig> {
        let key = dir.as_os_str().as_bytes();
        let by_path: Option<(i64, i64, i64, String)> = self
            .db
            .query_row(
                "SELECT dev, ino, birth, json FROM views WHERE path = ?1",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .ok()?;
        if let Some((dev, ino, birth, json)) = by_path {
            if (dev, ino, birth) == id {
                return serde_json::from_str(&json).ok();
            }
            let _ = self
                .db
                .execute("DELETE FROM views WHERE path = ?1", params![key]);
        }
        if id.2 == 0 {
            return None;
        }
        let json: String = self
            .db
            .query_row(
                "SELECT json FROM views WHERE dev = ?1 AND ino = ?2 AND birth = ?3",
                params![id.0, id.1, id.2],
                |r| r.get(0),
            )
            .optional()
            .ok()??;
        let _ = self.db.execute(
            "UPDATE views SET path = ?1 WHERE dev = ?2 AND ino = ?3 AND birth = ?4",
            params![key, id.0, id.1, id.2],
        );
        serde_json::from_str(&json).ok()
    }

    pub fn put(&self, dir: &Path, v: &ViewConfig) -> rusqlite::Result<()> {
        match identity(dir) {
            Some(id) => self.put_at(dir, id, v),
            None => Ok(()),
        }
    }

    pub fn put_at(&self, dir: &Path, id: (i64, i64, i64), v: &ViewConfig) -> rusqlite::Result<()> {
        let json = serde_json::to_string(v).expect("view serializes");
        if id.2 != 0 {
            self.db.execute(
                "DELETE FROM views WHERE dev = ?1 AND ino = ?2 AND birth = ?3",
                params![id.0, id.1, id.2],
            )?;
        }
        self.db.execute(
            "INSERT OR REPLACE INTO views VALUES (?1, ?2, ?3, ?4, ?5)",
            params![dir.as_os_str().as_bytes(), id.0, id.1, id.2, json],
        )?;
        Ok(())
    }

    pub fn resolve(&self, dir: &Path, cfg: &Config) -> ViewConfig {
        self.get(dir).unwrap_or_else(|| cfg.default_view.clone())
    }

    /// A one-time copy into every folder below `dir` that exists now; links are not followed.
    pub fn apply_to_subfolders(&self, dir: &Path, v: &ViewConfig) -> rusqlite::Result<usize> {
        self.db.execute_batch("BEGIN")?;
        let r = self.apply_inner(dir, v);
        self.db
            .execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        r
    }

    fn apply_inner(&self, dir: &Path, v: &ViewConfig) -> rusqlite::Result<usize> {
        let mut n = 0;
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            let Ok(items) = std::fs::read_dir(&d) else {
                continue;
            };
            for item in items.flatten() {
                if item.file_type().is_ok_and(|t| t.is_dir()) {
                    self.put(&item.path(), v)?;
                    n += 1;
                    stack.push(item.path());
                }
            }
        }
        Ok(n)
    }
}
