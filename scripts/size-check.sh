#!/bin/sh
# Fails when the release binary is over 25 MB.
set -eu
cargo build -q --release -p stoa-files
size=$(stat -c %s target/release/stoa-files)
echo "stoa-files release: $((size / 1024 / 1024)) MB ($size bytes)"
[ "$size" -le $((25 * 1024 * 1024)) ]
