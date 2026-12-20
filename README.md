# stoa-files

A light file manager for StoaLinux, in Rust with a Slint UI, made to run on old hardware too: the software renderer is the default, there is no async runtime, and nothing wakes the CPU while it sits idle.

Phase 1 (this branch) works: tabs, back/forward/up, an editable path bar, a sidebar with home, XDG folders, bookmarks, mounts and trash, list/icons/compact views, columns you choose, order and resize, a view fixed per folder, `Ctrl+K` command palette, opening files and the system's terminal (`Ctrl+'`), and a phosphor look. A folder of 100,000 items shows its first rows in about 70 ms and holds in 46 MB (`docs/performance.md`).

Run it (software renderer):

    SLINT_BACKEND=winit-software cargo run --release -p stoa-files -- [FOLDER]

Design: `2026-12-20-stoa-files-design.md`. Plan: `2026-12-20-fase1-plan.md`.

License: GPL-3.0-or-later.
