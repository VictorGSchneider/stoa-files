# Agent Instructions

stoa-files is a light file manager for StoaLinux, in Rust with a Slint UI. Design: `2026-12-20-stoa-files-design.md`; current plan: `2026-12-20-fase1-plan.md`.

- Never run the GUI with the default renderer: it has frozen this machine (NVIDIA EGL). Interactive runs are `SLINT_BACKEND=winit-software` and are done by the user; agents look at the UI through the headless examples in `gui/examples/`, which write PNGs.
- Tests override `XDG_CONFIG_HOME` and `XDG_STATE_HOME` with temporary folders.
- Paths stay `PathBuf`/`OsString`; only displayed text is lossy.
- No tokio, no async: std threads and channels. Every new crate must justify its size.
- Public repository: no personal data in fixtures or screenshots.
- Tests: `cargo test --workspace`; lint: `cargo clippy --workspace --all-targets -- -D warnings`.
