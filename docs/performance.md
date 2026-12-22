# Performance

Measured 2026-12-21 (file operations, menu bar and tooltips) on the development machine (Ryzen 7 7735HS, NVMe), release build, headless software renderer.

| Folder | First list | Whole folder | RSS | CPU ticks in 5 s idle |
|---|---|---|---|---|
| 1,000 items | 194 ms | 197 ms | 27.3 MB | 0 |
| 100,000 items | 47 ms | 200 ms | 60.1 MB | 0 |

In a 100,000-item folder (release, `app/tests/rows.rs`): switching the sort to Type < 100 ms, 200 column-width changes < 100 ms, 100 single-file changes < 200 ms.

Release binary: 20 MB (`scripts/size-check.sh`; unchanged by the tree, menus and drag and drop; 19 MB before the file operations branch, 17 MB before Miller/inspector).

Targets (design): first list < 300 ms; RSS < 60 MB (1k) and < 200 MB (100k); binary < 25 MB; no CPU while idle.

The 1,000-item run went first and includes a cold font cache, which is why its first list is slower than the 100,000-item run.

Reproduce:

    cargo build --release -p stoa-files --example measure --features slint/mcp
    SLINT_BACKEND=headless target/release/examples/measure 1000
    SLINT_BACKEND=headless target/release/examples/measure 100000
    scripts/size-check.sh
