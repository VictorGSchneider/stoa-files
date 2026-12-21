# File operations, selection, clipboard and Open with (phase 2, part 1)

Design items 8 and 12. Phase 2 also has drag and drop on Wayland: that is part 2, its own branch, because it needs our own `wl_data_device` code.

## Global constraints
- No new crates beyond `libc` in `ops/`. No tokio: one worker thread, std channels.
- Nothing is destroyed without trace: a file replaced in a conflict goes to the Trash first, so undo can bring it back.
- Paths stay `PathBuf`; only the text on screen is lossy.
- Tests use temporary folders and set `XDG_DATA_HOME` (Trash) and `XDG_CONFIG_HOME`/`XDG_DATA_DIRS` (apps) to them.

## Task 1: `ops/` crate (`files-ops`)
- `Queue::start() -> (Queue, Receiver<OpEvent>)`. Jobs run one after another on one thread.
- `Job::{Copy, Move, Trash}` with `sources` and `dest`. Events: `Queued`, `Progress { done_bytes, total_bytes, current }`, `Conflict { src, dst, dir }` (the job waits for `Queue::resolve`), `Done { undo, errors }`.
- Copy: recursive, symlinks copied as links, mode and mtime kept, data in 1 MiB chunks so progress and cancel work on big files; a file is written to a hidden temporary name and renamed into place, so a cancelled copy leaves no half file.
- Move: `renameat2(RENAME_NOREPLACE)`; on `EXDEV`, copy then remove the source of that item.
- Copy into the folder it came from: no conflict, the copy is named `name (2)`. Move into the same folder: nothing to do. A folder into itself: refused.
- Conflicts: Skip, Keep both (`name (2)`), Replace (a folder over a folder merges), Cancel, each "for all". Replace trashes the old item first.
- Undo record per job: copy → the items made (undo trashes them); move → `(from, to)` pairs (undo moves back); trash → the trash paths (undo restores and removes the `.trashinfo`); replaced items are restored as well. Undo runs as a job.
- Tests: copy file/tree/symlink, progress totals, cancel mid-file leaves nothing, cross-device fallback (simulated with a forced flag), every conflict choice with and without "for all", same-folder copy, folder into itself, undo of each kind.

## Task 2: Open with (`core/src/apps.rs`)
- Read `.desktop` files from `$XDG_DATA_HOME/applications` and `$XDG_DATA_DIRS/*/applications` (first id wins), skipping `Hidden`/`NoDisplay`.
- Apps for a MIME type: the default from `mimeapps.list` (`$XDG_CONFIG_HOME`, `$XDG_CONFIG_DIRS`, the data dirs), added associations, then every app that lists the type, then `text/plain` apps for `text/*`. Removed associations drop out.
- `Exec` split per the spec's quoting, field codes expanded (`%f %F %u %U` → the path or its `file://` URI; `%i %c %k` dropped). Run without a shell, `Terminal=true` through the system terminal.

## Task 3: Selection, clipboard, keys (gui)
- `TabState` gains a marked set (by path). Ctrl+click toggles, Shift+click extends from the cursor, Ctrl+A marks all, Escape clears. Operations act on the marked set, or on the cursor when nothing is marked. The columns view keeps a single cursor.
- Ctrl+C / Ctrl+X: an internal clipboard plus `wl-copy --type text/uri-list`. Ctrl+V: `wl-paste --list-types`; `x-special/gnome-copied-files` gives copy or cut from other file managers, `text/uri-list` gives copy, and our own list keeps our cut flag. Without `wl-paste`, the internal clipboard.
- Delete trashes the selection through the queue; Ctrl+Z undoes the last operation (queue job or `:` command); F2 opens `:mv <name>`.
- Context menu: Cut, Copy, Paste, Open with….

## Task 4: UI (gui)
- A progress strip above the status bar: verb, count, percent, current name, ✕ to cancel.
- A conflict dialog: "<name> already exists in <folder>", sizes and dates of both, Skip / Keep both / Replace (Merge for folders) / Cancel, and "Do this for all".
- An Open with list: the apps for the selection's type, default first.
- `snapshot` gains `conflict.png`, `progress.png`, `open-with.png`; `ui_sim` gains Ctrl/Shift click, Ctrl+A, Ctrl+C/V copying a file, Ctrl+X/V moving it, Delete, Ctrl+Z and the conflict dialog's buttons.

## Checks
`cargo test --workspace`, clippy `-D warnings`, `ui_sim`, the snapshots read by eye, `scripts/size-check.sh` against `docs/performance.md`.
