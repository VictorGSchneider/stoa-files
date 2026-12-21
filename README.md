# stoa-files

A light file manager for StoaLinux, in Rust with a Slint UI, made to run on old hardware too: the software renderer is the default, there is no async runtime, and nothing wakes the CPU while it sits idle.

It has tabs, back/forward/up, an editable path bar, a sidebar with home, XDG folders, bookmarks, mounts and trash, and list, icons, compact and Miller columns views, each fixed per folder, with columns you choose, order and resize. A panel on the right (`i`) inspects files (signature, entropy, first look, checksums), maps a folder's space (Footprint) and runs Sift's folder rules with preview and undo. Right click opens a menu, `:` a command line, `?` the keys, space a quick look (text or picture), and `Ctrl+K` a command palette. Files go to the desktop's Trash, or to the Drive's own trash on an rclone mount of Google Drive. A folder of 100,000 items shows its first rows in about 70 ms and holds in 46 MB (`docs/performance.md`).

Run it (software renderer):

    SLINT_BACKEND=winit-software cargo run --release -p stoa-files -- [FOLDER]

Design: `docs/design/`. Plans: `docs/plans/`. Phosphor, the reference for look and feel: `docs/reference/phosphor-brief.md`.

License: GPL-3.0-or-later.
