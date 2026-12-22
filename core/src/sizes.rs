//! Folder sizes remembered next to the per-folder views. A size stays good
//! while no folder in its tree changed (an entry created, removed or renamed
//! anywhere changes that folder's mtime) and it is under a day old; checking
//! the tree walks folders only. A file rewritten in place changes no folder:
//! the app forgets sizes above what it changes itself or sees change, and
//! age catches the rest.

use crate::footprint::{self, Cancelled};
use rusqlite::{Connection, OptionalExtension, params};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// How long a size holds without being measured again.
pub const MAX_AGE: f64 = 86400.0;

pub struct SizeCache {
    db: Connection,
}

fn key(p: &Path) -> &[u8] {
    p.as_os_str().as_bytes()
}

impl SizeCache {
    pub fn open(db: &Path) -> rusqlite::Result<SizeCache> {
        if let Some(dir) = db.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(db)?;
        db.execute_batch(
            "PRAGMA busy_timeout = 2000;
             CREATE TABLE IF NOT EXISTS sizes (path BLOB PRIMARY KEY, size INTEGER, stamp INTEGER, at REAL);",
        )?;
        // Tables made before `at` existed get it now (an error means it is there).
        let _ = db.execute("ALTER TABLE sizes ADD COLUMN at REAL", []);
        Ok(SizeCache { db })
    }

    /// (size, stamp, when measured) as last measured.
    pub fn get(&self, dir: &Path) -> Option<(u64, i64, f64)> {
        self.db
            .query_row(
                "SELECT size, stamp, at FROM sizes WHERE path = ?1",
                params![key(dir)],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)? as u64,
                        r.get(1)?,
                        r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                    ))
                },
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn put(&self, dir: &Path, size: u64, stamp: i64, at: f64) {
        let _ = self.db.execute(
            "INSERT OR REPLACE INTO sizes (path, size, stamp, at) VALUES (?1, ?2, ?3, ?4)",
            params![key(dir), size as i64, stamp, at],
        );
    }

    /// Something changed at `path`: it and every folder above it lose their size.
    pub fn forget_up(&self, path: &Path) {
        for p in path.ancestors() {
            let _ = self
                .db
                .execute("DELETE FROM sizes WHERE path = ?1", params![key(p)]);
        }
    }
}

fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    m.mtime()
        .saturating_mul(1_000_000_000)
        .saturating_add(m.mtime_nsec())
}

/// The newest mtime among `top` and every folder under it, on `top`'s file
/// system. Stops early once something newer than `known` turns up.
pub fn tree_stamp(
    top: &Path,
    known: Option<i64>,
    cancel: &dyn Fn() -> bool,
) -> Result<i64, Cancelled> {
    let m = std::fs::symlink_metadata(top).map_err(|_| Cancelled)?;
    let (dev, mut newest) = (m.dev(), mtime_ns(&m));
    let mut stack = vec![top.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if cancel() {
            return Err(Cancelled);
        }
        if known.is_some_and(|k| newest > k) {
            return Ok(newest);
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if m.dev() == dev {
                newest = newest.max(mtime_ns(&m));
                stack.push(e.path());
            }
        }
    }
    Ok(newest)
}

/// `dir`'s total size: from the cache while its tree is unchanged and the
/// number is under a day old, measured otherwise.
pub fn measure(
    dir: &Path,
    cache: &SizeCache,
    cancel: &dyn Fn() -> bool,
    now: f64,
) -> Result<u64, Cancelled> {
    let known = cache.get(dir).filter(|k| now - k.2 < MAX_AGE);
    let quick = tree_stamp(dir, known.map(|k| k.1), cancel)?;
    if let Some((size, s, _)) = known
        && s == quick
    {
        return Ok(size);
    }
    // `quick` stopped at the first change; the cache needs the full stamp.
    let stamp = if known.is_some() {
        tree_stamp(dir, None, cancel)?
    } else {
        quick
    };
    let size = footprint::scan(dir, cancel)?.size;
    cache.put(dir, size, stamp, now);
    Ok(size)
}
