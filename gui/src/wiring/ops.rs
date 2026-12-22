//! The file operation queue, the clipboard and Open with, on the App.
use super::{App, with};
use crate::command::Undo;
use files_core::view::ViewMode;
use files_ops::{Choice, Job, OpEvent};
use slint::ComponentHandle;
use std::path::PathBuf;

impl App {
    /// What an operation acts on, in the folder that has the keyboard.
    pub(super) fn targets(&self) -> Vec<PathBuf> {
        let t = self.tab();
        if t.view.mode == ViewMode::Columns {
            t.col(t.focus).targets()
        } else {
            t.targets()
        }
    }

    pub(super) fn copy_files(&mut self, cut: bool) {
        let paths = self.targets();
        if paths.is_empty() {
            return;
        }
        let n = paths.len();
        let shared = crate::clip::publish(&paths);
        self.clip = Some(crate::clip::Clip { paths, cut });
        let verb = if cut { "Cut" } else { "Copied" };
        self.status = format!(
            "{verb} {}{}",
            items(n),
            if shared {
                ""
            } else {
                " (wl-copy is missing: only here)"
            }
        );
    }

    /// Reads the clipboard off the UI thread, then queues the copy or move.
    pub(super) fn paste(&mut self) {
        let (ours, dest) = (self.clip.clone(), self.shown_folder());
        std::thread::spawn(move || {
            let got = crate::clip::read(ours);
            let _ = slint::invoke_from_event_loop(move || {
                with(|a| {
                    match got {
                        Some(c) if c.cut => {
                            a.clip = None;
                            a.push_job(Job::Move {
                                sources: c.paths,
                                dest,
                            });
                        }
                        Some(c) => {
                            a.push_job(Job::Copy {
                                sources: c.paths,
                                dest,
                            });
                        }
                        None => a.status = "Nothing to paste".into(),
                    }
                    a.refresh();
                });
            });
        });
    }

    pub(super) fn trash_selection(&mut self) {
        let paths = self.targets();
        if !paths.is_empty() {
            self.push_job(Job::Trash(paths));
        }
    }

    /// Ctrl+Z and `:undo`: the newest thing done, queue job or command.
    pub(super) fn undo_last(&mut self) -> Result<String, String> {
        match self.undo.pop().ok_or("nothing to undo")? {
            Undo::Op(u) => {
                self.push_job(Job::Undo(u));
                Ok(String::new())
            }
            u => {
                let paths = match &u {
                    Undo::Renamed { from, to } => vec![from.clone(), to.clone()],
                    Undo::Created(p) => vec![p.clone()],
                    Undo::Op(_) => vec![],
                };
                self.forget_sizes(&paths);
                crate::command::undo(&u)
                    .map(|_| "Undone".into())
                    .map_err(|e| {
                        self.undo.push(u);
                        e.to_string()
                    })
            }
        }
    }
}

fn items(n: usize) -> String {
    if n == 1 {
        "1 item".into()
    } else {
        format!("{n} items")
    }
}

fn done_verb(verb: &str) -> &'static str {
    match verb {
        "Copying" => "Copied",
        "Moving" => "Moved",
        "Undoing" => "Undone:",
        _ => "Moved to the Trash:",
    }
}

fn describe(p: &std::path::Path) -> String {
    let m = std::fs::symlink_metadata(p);
    let size = m.as_ref().map_or(0, |m| m.len());
    let when = m.ok().and_then(|m| m.modified().ok()).map(|t| {
        let s = t
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        files_core::columns::date(s)
    });
    format!(
        "{} · {}",
        crate::state::short_size(size),
        when.unwrap_or_default()
    )
}

impl App {
    pub(super) fn op_event(&mut self, ev: OpEvent) {
        let Some(ui) = self.ui.upgrade() else { return };
        match ev {
            OpEvent::Started { id, verb, items: n } => {
                self.job = Some((id, verb, n));
                ui.set_op_busy(true);
                ui.set_op_frac(0.0);
                ui.set_op_text(format!("{verb} {}…", items(n)).into());
            }
            OpEvent::Progress { progress: p, .. } => {
                let Some((_, verb, n)) = self.job else { return };
                let frac = if p.total_bytes > 0 {
                    p.done_bytes as f32 / p.total_bytes as f32
                } else {
                    p.done_items as f32 / p.total_items.max(1) as f32
                };
                let name = p.current.file_name().unwrap_or_default().to_string_lossy();
                ui.set_op_frac(frac);
                ui.set_op_text(
                    format!("{verb} {} · {:.0}% · {name}", items(n), frac * 100.0).into(),
                );
            }
            OpEvent::Conflict { src, dst, dir, .. } => {
                let name = dst.file_name().unwrap_or_default().to_string_lossy();
                let folder = dst
                    .parent()
                    .map_or(String::new(), |p| p.display().to_string());
                let what = if dir { "A folder" } else { "A file" };
                ui.set_conflict_title(
                    format!("{what} named “{name}” is already in {folder}").into(),
                );
                let mut lines = vec![
                    format!("there now: {}", describe(&dst)),
                    format!("incoming:  {}", describe(&src)),
                ];
                if let Some(r) = files_core::trash::rclone_remote_of(&dst) {
                    lines.push(format!(
                        "⚠ rclone mount “{r}”: Replace sends the old one to the cloud's own trash"
                    ));
                    lines.push("  (or fails if it has none); Ctrl+Z will not bring it back".into());
                }
                let lines: Vec<slint::SharedString> = lines.into_iter().map(Into::into).collect();
                ui.set_conflict_lines(slint::ModelRc::new(slint::VecModel::from(lines)));
                ui.set_conflict_dir(dir);
                ui.set_conflict_open(true);
            }
            OpEvent::Done { report: r, .. } => {
                // Sizes measured while the job ran are dropped once more.
                let paths = std::mem::take(&mut self.touched);
                self.forget_sizes(&paths);
                let (_, verb, n) = self.job.take().unwrap_or((0, "", 0));
                ui.set_op_busy(false);
                ui.set_conflict_open(false);
                if !r.undo.is_empty() && verb != "Undoing" {
                    self.undo.push(Undo::Op(r.undo));
                }
                self.status = match (r.cancelled, r.errors.first()) {
                    (_, Some(e)) => format!("{} problem(s): {e}", r.errors.len()),
                    (true, None) => "Cancelled".into(),
                    (false, None) => format!("{} {}", done_verb(verb), items(n)),
                };
                if !r.in_cloud_trash.is_empty() {
                    self.status.push_str(&format!(
                        " · ⚠ {} in the cloud's trash (rclone): undo cannot bring {} back",
                        items(r.in_cloud_trash.len()),
                        if r.in_cloud_trash.len() == 1 {
                            "it"
                        } else {
                            "them"
                        }
                    ));
                }
                self.refresh();
            }
        }
    }

    pub(super) fn conflict_answer(&mut self, c: i32, all: bool) {
        let choice = [
            Choice::Skip,
            Choice::KeepBoth,
            Choice::Replace,
            Choice::Cancel,
        ][c.clamp(0, 3) as usize];
        self.ops.resolve(choice, all);
    }

    pub(super) fn op_cancel(&mut self) {
        if let Some((id, ..)) = self.job {
            self.ops.cancel(id);
        }
    }
}

impl App {
    pub(super) fn open_with(&mut self) {
        let Some(path) = self.targets().into_iter().next() else {
            return;
        };
        let Some(ui) = self.ui.upgrade() else { return };
        let mime = if path.is_dir() {
            "inode/directory"
        } else {
            files_core::mime::mime_of(path.file_name().unwrap_or_default())
        };
        let apps = files_core::apps::for_mime(mime);
        let names: Vec<slint::SharedString> = apps.iter().map(|a| a.name.clone().into()).collect();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        ui.set_ow_title(format!("Open “{name}” with").into());
        ui.set_ow_items(slint::ModelRc::new(slint::VecModel::from(names)));
        ui.set_ow_open(true);
        self.ow = (apps, path);
    }

    pub(super) fn ow_run(&mut self, i: usize) {
        let Some(app) = self.ow.0.get(i).cloned() else {
            return;
        };
        let mut argv = files_core::apps::command(&app.exec, &self.ow.1);
        if app.terminal {
            let cfg = files_core::config::Config::load();
            match files_app::launch::terminal_command(&cfg, files_app::launch::on_path) {
                Some(t) => {
                    let mut full: Vec<std::ffi::OsString> = t.into_iter().map(Into::into).collect();
                    full.push("-e".into());
                    full.append(&mut argv);
                    argv = full;
                }
                None => {
                    self.status = "No terminal found for this app".into();
                    return self.refresh();
                }
            }
        }
        let Some((bin, args)) = argv.split_first() else {
            return;
        };
        let mut c = std::process::Command::new(bin);
        c.args(args);
        if let Some(dir) = self.ow.1.parent() {
            c.current_dir(dir);
        }
        self.status = match files_app::launch::spawn(c) {
            Ok(()) => format!("Opened with {}", app.name),
            Err(e) => format!("Could not start {}: {e}", app.name),
        };
        self.refresh();
    }
}

/// Puts the settings on screen.
pub(super) fn show_settings(ui: &crate::AppWindow, cfg: &files_core::config::Config) {
    ui.global::<crate::Theme>().set_phosphor(cfg.phosphor);
    ui.set_set_phosphor(cfg.phosphor);
    ui.set_set_hidden(cfg.default_view.show_hidden);
    ui.set_set_tree(!cfg.flat_sidebar);
    ui.set_set_si(cfg.si_units);
    files_core::units::set_si(cfg.si_units);
    ui.set_set_terminal(cfg.terminal.clone().unwrap_or_default().into());
}

impl App {
    /// Queues a file job; the folder sizes above what it changes are dropped
    /// now and again when it ends.
    pub(super) fn push_job(&mut self, job: Job) -> u64 {
        let paths = crate::state::touched(&job);
        self.forget_sizes(&paths);
        self.touched.extend(paths);
        self.ops.push(job)
    }

    pub(super) fn forget_sizes(&self, paths: &[PathBuf]) {
        if let Some(c) = &self.sizes {
            for p in paths {
                c.forget_up(p);
            }
        }
    }

    /// Ctrl+H: dotfiles on or off everywhere, saved as a setting.
    pub(super) fn toggle_hidden(&mut self) {
        let on = self.tab().view.show_hidden;
        self.setting("hidden", if on { "false" } else { "true" });
    }

    /// One setting changed: saved to config.toml at once, and applied.
    pub(super) fn setting(&mut self, key: &str, value: &str) {
        let mut cfg = files_core::config::Config::load();
        match key {
            "phosphor" => cfg.phosphor = value == "true",
            "hidden" => cfg.default_view.show_hidden = value == "true",
            "si" => {
                cfg.si_units = value == "true";
                files_core::units::set_si(cfg.si_units);
            }
            "tree" => {
                cfg.flat_sidebar = value != "true";
                self.flat_side = cfg.flat_sidebar;
            }
            "terminal" => cfg.terminal = Some(value.trim().to_string()).filter(|t| !t.is_empty()),
            _ => return,
        }
        self.status = match cfg.save() {
            Ok(()) => "Settings saved".into(),
            Err(e) => format!("Could not save the settings: {e}"),
        };
        if let Some(ui) = self.ui.upgrade() {
            show_settings(&ui, &cfg);
        }
        if key == "hidden" {
            let on = cfg.default_view.show_hidden;
            if self.status == "Settings saved" {
                self.status = if on {
                    "Dotfiles shown"
                } else {
                    "Dotfiles hidden"
                }
                .into();
            }
            let (cap, per) = (self.capacity, self.per_row);
            for (_, t) in &mut self.tabs {
                for k in 0..=t.children.len() {
                    let c = t.col_mut(k);
                    let mut v = c.view.clone();
                    v.show_hidden = on;
                    c.set_view(v);
                    c.clamp_first(cap, per);
                }
            }
        }
        self.engine.send(files_app::engine::Command::SetConfig(cfg));
        self.refresh();
    }
}
