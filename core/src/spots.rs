//! Where each folder was left: scroll, selected item and the folders
//! expanded in the list. Kept in the views database.

use rusqlite::{Connection, OptionalExtension, params};
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spot {
    pub first: usize,
    pub selected: Option<PathBuf>,
    pub open: Vec<PathBuf>,
}

pub struct Spots {
    db: Connection,
}

fn bytes(p: &Path) -> &[u8] {
    p.as_os_str().as_bytes()
}

impl Spots {
    pub fn open(db: &Path) -> rusqlite::Result<Spots> {
        if let Some(dir) = db.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(db)?;
        db.execute_batch(
            "PRAGMA busy_timeout = 2000;
             CREATE TABLE IF NOT EXISTS spots (path BLOB PRIMARY KEY, first INTEGER, selected BLOB, open BLOB);",
        )?;
        Ok(Spots { db })
    }

    pub fn save(&self, dir: &Path, s: &Spot) {
        // Paths never hold NUL, so it separates the expanded folders.
        let open = s
            .open
            .iter()
            .map(|p| bytes(p))
            .collect::<Vec<_>>()
            .join(&0u8);
        let _ = self.db.execute(
            "INSERT OR REPLACE INTO spots (path, first, selected, open) VALUES (?1, ?2, ?3, ?4)",
            params![
                bytes(dir),
                s.first as i64,
                s.selected.as_deref().map(bytes),
                open
            ],
        );
    }

    pub fn get(&self, dir: &Path) -> Option<Spot> {
        self.db
            .query_row(
                "SELECT first, selected, open FROM spots WHERE path = ?1",
                params![bytes(dir)],
                |r| {
                    let open: Vec<u8> = r.get(2)?;
                    Ok(Spot {
                        first: r.get::<_, i64>(0)? as usize,
                        selected: r
                            .get::<_, Option<Vec<u8>>>(1)?
                            .map(|b| PathBuf::from(OsString::from_vec(b))),
                        open: open
                            .split(|&b| b == 0)
                            .filter(|b| !b.is_empty())
                            .map(|b| PathBuf::from(OsString::from_vec(b.to_vec())))
                            .collect(),
                    })
                },
            )
            .optional()
            .ok()
            .flatten()
    }
}
