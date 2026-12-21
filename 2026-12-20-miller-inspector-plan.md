# Miller columns and inspector panel

Asked by Vick on 2026-12-20: Miller columns first, then the right-hand panel
with Footprint, Sift and whatever else is relevant. Phosphor is the reference
for behaviour and look (`~/Documents/Claude/phosphor-brief.md`); its code is
not copied (no licence). Sift, Footprint and Inspect are ports of Vick's own
Python in `~/StoaLinux`, keeping the same files.

## Global constraints
- Same as `AGENTS.md`: no async, `PathBuf` everywhere, tests set `XDG_*`.
- Every gesture added goes into `gui/examples/ui_sim.rs`.
- Sift keeps its promises: never overwrite, skip hidden/partial/just-changed
  files, journal before every move. Same files: `~/.config/stoa/sift.json`,
  `~/.local/state/stoa/sift/journal.jsonl`, lock `~/.local/state/stoa/sift/lock`.
- Footprint history: `~/.local/state/stoa/footprint/<sha256(path)[:16]>.json`.

## Task 1: Inspect (`core/src/inspect.rs`)
Port of `stoa-inspect.py`: `signature(&[u8]) -> String`, `is_text`,
`entropy(&[u64;256]) -> f64`, `verdict`, `look` (14 text lines or 10 hex rows),
`inspect_file(path) -> FileReport`, `sums(path, cancel) -> Vec<(name, hex)>`
(MD5, SHA-1, SHA-256, BLAKE2b; crates md-5, sha1, sha2, blake2: small, pure Rust,
and the only way to keep the four sums without spawning four programs).
Tests: PNG/ELF/zip-docx/script signatures, text vs binary, entropy of zeros and
of all bytes, known sums of "abc".

## Task 2: Footprint (`core/src/footprint.rs`)
Port of `stoa_footprint/core.py`: `scan(top, cancel) -> Node` (iterative,
st_blocks*512, hard links once, no other filesystems, files under 1 MiB
summed), `remember`, `previous`, `change`, `kind`, `suggestions`, `protected`,
`squarify`. Tests: sizes and hard links, same-device rule, history file format
read by the Python version, squarify areas, suggestions for node_modules/target.

## Task 3: Sift (`sift/`, crate `files-sift`)
Port of `stoa_sift/core.py`: `Rule` (serde, same JSON), `check`, `sentence`,
`load/save`, `kind_of`, `mismatch`, `destination`, `free_name`, `plan`,
`run`, `undo`, `history`. Port the Python tests in `tests/stoa_sift_test.py`.

## Task 4: Miller columns (view mode 3, "Columns")
- Columns = the chain from the column root to the cursor's folder. Each column
  is its own engine listing (own TabId) with its own `Rows` and selection.
- Moving the cursor onto a folder opens its column to the right after 110 ms
  (debounce); a file closes the columns after it. Double-click / Enter / →
  moves focus into the child column; ← back. Typing a path or Back/Up sets a
  new chain.
- Width = available / floor(available / 228); the columns that fit, scrolled
  to the last. A column waiting for its child is dimmed after 160 ms.
- ui_sim: click a folder opens the next column, arrows move across, Enter.

## Task 5: Inspector panel (right, 384 px, toggled with `i` and a toolbar button)
- Header: name, "Folder · N items · size" or "type · size"; buttons Open,
  Copy path, Terminal here.
- File: Inspect (signature, verdict, histogram of 64 bars, first look),
  checksums on demand (cancellable), Info (where, size, modified, created, mode).
- Folder: Footprint — "Measure" runs `scan` in a thread; then a squarified
  space map of the children (click a tile = select it), "By kind" bar, what grew
  since the last scan, and cleaning tips. Sift — the rules for this folder as
  sentences and the plan preview (file → target or why not); "Run" with the
  moves listed and "Undo" per move.
- ui_sim: toggle panel, select file shows signature, Measure fills the map.

## Task 6: Context menu (right click, Slint `ContextMenuArea`)
On the empty area of a column/list: New folder, New tab, Find here, Open
terminal here, Measure sizes, Copy path, Sort by Name/Size/Date/Kind (current
marked), Show/Hide dotfiles. On an item: Open, Open with terminal here, Copy
path, Rename, Move to Trash, Measure (folders). Seen in Phosphor (print sent by
Vick on 2026-12-20).

## Task 7: Keys sheet, command line, quick look (from Phosphor prints)
`?` shows the keys sheet; `:` opens a command line over the status bar (cd,
mkdir, touch, mv, cp, rm, find, open, sort, hidden, du, sha, tab, term, undo);
space shows a quick look (`ls -l` style for folders, first look for files).
hjkl move like the arrows in the columns view.
