# Performance

Measured 2026-12-20 on the development machine (Ryzen 7 7735HS, NVMe), release build, headless software renderer.

| Folder | First list | Whole folder | RSS | CPU ticks in 5 s idle |
|---|---|---|---|---|
| 1,000 items | 228 ms | 235 ms | 20.7 MB | 0 |
| 100,000 items | 70 ms | 230 ms | 46.1 MB | 0 |

Release binary: 17 MB (`scripts/size-check.sh`).

Targets (design): first list < 300 ms; RSS < 60 MB (1k) and < 200 MB (100k); binary < 25 MB; no CPU while idle.

The 1,000-item run went first and includes a cold font cache, which is why its first list is slower than the 100,000-item run.

Reproduce:

    cargo build --release -p stoa-files --example measure --features slint/mcp
    SLINT_BACKEND=headless target/release/examples/measure 1000
    SLINT_BACKEND=headless target/release/examples/measure 100000
    scripts/size-check.sh
