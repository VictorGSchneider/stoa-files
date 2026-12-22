use crate::names::{exists, free_name};
use crate::{Choice, Hooks, Job, Options, Progress, Report, Undo};
use files_core::fsx::{is_cross_device, rename_noreplace};
use files_core::trash::{Trashed, restore, trash};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const CHUNK: usize = 1 << 20;

pub fn run(job: &Job, hooks: &mut dyn Hooks) -> Report {
    run_with(job, hooks, Options::default())
}

pub fn run_with(job: &Job, hooks: &mut dyn Hooks, opts: Options) -> Report {
    let mut r = Runner {
        hooks,
        opts,
        report: Report::default(),
        p: Progress::default(),
        all: None,
    };
    match job {
        Job::Copy { sources, dest } => r.transfer(sources, dest, false),
        Job::Move { sources, dest } => r.transfer(sources, dest, true),
        Job::Trash(items) => r.trash_all(items),
        Job::Undo(u) => r.undo(u),
    }
    r.report
}

struct Runner<'a> {
    hooks: &'a mut dyn Hooks,
    opts: Options,
    report: Report,
    p: Progress,
    /// A "for all" answer.
    all: Option<Choice>,
}

/// Bytes in regular files under `p`, not following links.
fn size_of(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return 0;
    };
    if m.is_dir() {
        std::fs::read_dir(p)
            .map(|rd| rd.flatten().map(|e| size_of(&e.path())).sum())
            .unwrap_or(0)
    } else if m.is_file() {
        m.len()
    } else {
        0
    }
}

fn name_of(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl Runner<'_> {
    fn stop(&mut self) -> bool {
        if !self.report.cancelled && self.hooks.cancelled() {
            self.report.cancelled = true;
        }
        self.report.cancelled
    }

    fn err(&mut self, p: &Path, e: impl std::fmt::Display) {
        self.report.errors.push(format!("{}: {e}", name_of(p)));
    }

    fn tick(&mut self, current: &Path, bytes: u64) {
        self.p.done_bytes += bytes;
        self.p.current = current.to_path_buf();
        self.hooks.progress(&self.p);
    }

    fn begin(&mut self, items: &[PathBuf], bytes: bool) {
        self.p.total_items = items.len();
        self.p.total_bytes = if bytes {
            items.iter().map(|s| size_of(s)).sum()
        } else {
            0
        };
    }

    fn item_done(&mut self, p: &Path) {
        self.p.done_items += 1;
        self.tick(p, 0);
    }

    fn ask(&mut self, src: &Path, dst: &Path, dir: bool) -> Choice {
        if let Some(c) = self.all {
            return c;
        }
        let (c, all) = self.hooks.conflict(src, dst, dir);
        if all {
            self.all = Some(c);
        }
        if c == Choice::Cancel {
            self.report.cancelled = true;
        }
        c
    }

    fn trash_all(&mut self, items: &[PathBuf]) {
        self.begin(items, false);
        for it in items {
            if self.stop() {
                return;
            }
            match trash(it) {
                Ok(Trashed::Bin(to)) => {
                    let abs = std::path::absolute(it).unwrap_or_else(|_| it.clone());
                    self.report.undo.trashed.push((abs, to));
                }
                Ok(Trashed::Remote(_)) => self.report.in_cloud_trash.push(it.clone()),
                Err(e) => self.err(it, e),
            }
            self.item_done(it);
        }
    }
}

impl Runner<'_> {
    fn transfer(&mut self, sources: &[PathBuf], dest: &Path, mv: bool) {
        self.begin(sources, true);
        for src in sources {
            if self.stop() {
                return;
            }
            let Some(name) = src.file_name() else {
                self.err(src, "nothing to copy");
                continue;
            };
            self.place(src, dest.join(name), mv, true);
            self.item_done(src);
        }
    }

    /// Puts `src` at `target`, settling a conflict first.
    fn place(&mut self, src: &Path, mut target: PathBuf, mv: bool, top: bool) {
        if mv && src == target {
            return;
        }
        let src_dir = std::fs::symlink_metadata(src).is_ok_and(|m| m.is_dir());
        if src_dir && target.starts_with(src) {
            return self.err(src, "a folder cannot go inside itself");
        }
        if exists(&target) {
            let dst_dir = std::fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir());
            let choice = if !mv && top && src.parent() == target.parent() {
                Choice::KeepBoth
            } else {
                self.ask(src, &target, src_dir && dst_dir)
            };
            match choice {
                Choice::Skip | Choice::Cancel => return,
                Choice::KeepBoth => target = free_name(&target, src_dir),
                Choice::Replace if src_dir && dst_dir => return self.merge(src, &target, mv),
                Choice::Replace => match trash(&target) {
                    Ok(Trashed::Bin(to)) => self.report.undo.trashed.push((target.clone(), to)),
                    Ok(Trashed::Remote(_)) => self.report.in_cloud_trash.push(target.clone()),
                    Err(e) => return self.err(&target, e),
                },
            }
        }
        let r = if mv {
            self.move_item(src, &target)
        } else {
            self.copy_item(src, &target)
        };
        match r {
            Ok(()) if mv => self.report.undo.moved.push((src.to_path_buf(), target)),
            Ok(()) => self.report.undo.made.push(target),
            Err(e) => {
                // `target` was free before: a half copy there is ours. A
                // move cleans up after itself (see move_item).
                if !mv && e.kind() != std::io::ErrorKind::AlreadyExists {
                    let _ = remove_all(&target);
                }
                if !self.report.cancelled {
                    self.err(src, e);
                }
            }
        }
    }

    fn merge(&mut self, src: &Path, target: &Path, mv: bool) {
        let rd = match std::fs::read_dir(src) {
            Ok(rd) => rd,
            Err(e) => return self.err(src, e),
        };
        for e in rd.flatten() {
            if self.stop() {
                return;
            }
            self.place(&e.path(), target.join(e.file_name()), mv, false);
        }
        if mv {
            let _ = std::fs::remove_dir(src);
        }
    }

    fn move_item(&mut self, src: &Path, target: &Path) -> std::io::Result<()> {
        if !self.opts.force_copy {
            match rename_noreplace(src, target) {
                Ok(()) => {
                    let n = size_of(target);
                    self.tick(target, n);
                    return Ok(());
                }
                Err(e) if !is_cross_device(&e) => return Err(e),
                Err(_) => {}
            }
        }
        if let Err(e) = self.copy_item(src, target) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                let _ = remove_all(target);
            }
            return Err(e);
        }
        // The copy is whole: if removing the source fails, both stay.
        remove_all(src)
    }

    fn copy_item(&mut self, src: &Path, target: &Path) -> std::io::Result<()> {
        let m = std::fs::symlink_metadata(src)?;
        let ft = m.file_type();
        if ft.is_symlink() {
            std::os::unix::fs::symlink(std::fs::read_link(src)?, target)
        } else if ft.is_dir() {
            std::fs::create_dir(target)?;
            for e in std::fs::read_dir(src)? {
                let e = e?;
                if self.stop() {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                self.copy_item(&e.path(), &target.join(e.file_name()))?;
            }
            std::fs::set_permissions(target, m.permissions())?;
            let _ = std::fs::File::open(target).and_then(|f| f.set_modified(m.modified()?));
            Ok(())
        } else if ft.is_file() {
            self.copy_file(src, target, &m)
        } else {
            Err(std::io::Error::other("special file: not copied"))
        }
    }

    /// Data goes to a hidden name first, so a cancelled copy leaves nothing.
    fn copy_file(
        &mut self,
        src: &Path,
        target: &Path,
        m: &std::fs::Metadata,
    ) -> std::io::Result<()> {
        let mut part = std::ffi::OsString::from(".");
        part.push(target.file_name().unwrap_or_default());
        part.push(".stoa-part");
        let part = target.with_file_name(part);
        let r = (|| {
            let mut from = std::fs::File::open(src)?;
            let mut to = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)?;
            let mut buf = vec![0u8; CHUNK];
            loop {
                let n = from.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                to.write_all(&buf[..n])?;
                self.tick(src, n as u64);
                if self.stop() {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
            }
            to.set_permissions(m.permissions())?;
            to.set_modified(m.modified()?)?;
            drop(to);
            rename_noreplace(&part, target)
        })();
        if r.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        r
    }

    fn undo(&mut self, u: &Undo) {
        self.p.total_items = u.made.len() + u.moved.len() + u.trashed.len();
        for p in u.made.iter().rev() {
            if let Err(e) = trash(p) {
                self.err(p, e);
            }
            self.item_done(p);
        }
        for (from, to) in u.moved.iter().rev() {
            if exists(from) {
                self.err(from, "something new is in its old place; left where it is");
            } else {
                let r = from
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|_| self.move_item(to, from));
                if let Err(e) = r {
                    self.err(to, e);
                }
            }
            self.item_done(from);
        }
        for (orig, bin) in u.trashed.iter().rev() {
            let r = orig
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| restore(bin, orig));
            if let Err(e) = r {
                self.err(orig, e);
            }
            self.item_done(orig);
        }
    }
}

fn remove_all(p: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(p)?.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}
