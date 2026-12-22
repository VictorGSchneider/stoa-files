# Agent Instructions

stoa-files is a light file manager for StoaLinux, in Rust with a Slint UI. Design: `docs/design/2026-12-20-stoa-files-design.md`; plans: `docs/plans/` (latest: `2026-12-20-miller-inspector-plan.md`); Phosphor reference: `docs/reference/phosphor-brief.md`.

- Never run the GUI with the default renderer: it has frozen this machine (NVIDIA EGL). Interactive runs are `SLINT_BACKEND=winit-software` and are done by the user; agents look at the UI through the headless examples in `gui/examples/`, which write PNGs.
- Tests override `XDG_CONFIG_HOME` and `XDG_STATE_HOME` with temporary folders.
- Anything clickable gets a tooltip: `TipArea { tip: "…"; clicked => … }` from `gui/ui/tip.slint` instead of a bare `TouchArea`; the `Button`/`Btn` components take `tip`. File rows and tiles are the exception.
- Paths stay `PathBuf`/`OsString`; only displayed text is lossy.
- No tokio, no async: std threads and channels. Every new crate must justify its size.
- Public repository: no personal data in fixtures or screenshots.
- Tests: `cargo test --workspace`; lint: `cargo clippy --workspace --all-targets -- -D warnings`.

## Layout

Cargo workspace: `core/` (`files-core`: entries, listing, columns, MIME, users, places, per-folder views, config), `app/` (`files-app`: the `Engine` with Commands/Events, inotify, launching files and the terminal, the windowed `Rows` model), `gui/` (`stoa-files`: Slint UI in `gui/ui/`, `state.rs` for tab logic without UI, `wiring.rs` connecting window and engine), `sift/` (`files-sift`: the stoa-sift rules, same `sift.json` and journal as the Python tool; its `stoa-files-sift` binary has `list`, `preview`, `run`, `undo` and `watch`, the last for the `stoa-sift` user service). `spikes/` holds throwaway experiments outside the workspace.

## Looking at the UI

    SLINT_BACKEND=headless cargo run -p stoa-files --example snapshot --features slint/mcp -- OUT_DIR

writes list, icons, columns picker, palette, phosphor, two tabs and end-of-100k PNGs. The sidebar reads the machine's real mounts, so check the PNGs before publishing any.

Real mouse and keyboard input (clicks, double-clicks, drags, wheel, shortcuts) is driven by

    SLINT_BACKEND=headless cargo run -p stoa-files --example ui_sim --features slint/mcp

which prints one line per gesture and exits 1 if any fails. Run it after any UI change: the snapshots call the code directly and miss broken gestures.

## Performance gate

`docs/performance.md` has the targets, the latest numbers and the commands (`examples/measure.rs`, `scripts/size-check.sh`). A change that misses a target is reported, never accepted by loosening it.
