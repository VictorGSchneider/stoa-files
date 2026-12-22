//! Folders visited, ranked like zoxide: visits weighted by how recent the
//! last one was. Kept in the views database.

use rusqlite::{Connection, params};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub struct History {
    db: Connection,
}

/// Seconds since 1970, as stored.
pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl History {
    pub fn open(db: &Path) -> rusqlite::Result<History> {
        if let Some(dir) = db.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(db)?;
        db.execute_batch(
            "PRAGMA busy_timeout = 2000;
             CREATE TABLE IF NOT EXISTS visits (path BLOB PRIMARY KEY, count INTEGER, last REAL);",
        )?;
        Ok(History { db })
    }

    pub fn visit(&self, dir: &Path, at: f64) {
        let _ = self.db.execute(
            "INSERT INTO visits (path, count, last) VALUES (?1, 1, ?2)
             ON CONFLICT(path) DO UPDATE SET count = count + 1, last = ?2",
            params![dir.as_os_str().as_bytes(), at],
        );
    }

    /// The best `n` folders whose path contains `query` (case ignored),
    /// skipping and forgetting ones that are gone.
    pub fn top(&self, query: &str, n: usize, now: f64) -> Vec<PathBuf> {
        let Ok(mut st) = self.db.prepare("SELECT path, count, last FROM visits") else {
            return vec![];
        };
        let rows = st.query_map([], |r| {
            Ok((
                PathBuf::from(std::ffi::OsString::from_vec(r.get::<_, Vec<u8>>(0)?)),
                r.get::<_, i64>(1)?,
                r.get::<_, f64>(2)?,
            ))
        });
        let q = query.to_lowercase();
        let mut scored: Vec<(f64, PathBuf)> = rows
            .into_iter()
            .flatten()
            .flatten()
            .filter(|(p, _, _)| q.is_empty() || p.to_string_lossy().to_lowercase().contains(&q))
            .map(|(p, count, last)| {
                let age = now - last;
                let w = if age < 3600.0 {
                    4.0
                } else if age < 86400.0 {
                    2.0
                } else if age < 604_800.0 {
                    0.5
                } else {
                    0.25
                };
                (count as f64 * w, p)
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out = vec![];
        for (_, p) in scored {
            if out.len() == n {
                break;
            }
            if p.is_dir() {
                out.push(p);
            } else {
                let _ = self.db.execute(
                    "DELETE FROM visits WHERE path = ?1",
                    params![p.as_os_str().as_bytes()],
                );
            }
        }
        out
    }
}
