#!/bin/sh
set -eu
cd "$(dirname "$0")"
target=../lv2/target
mkdir -p "$target/vst-build"
./dpf.sh "$target/DPF"
make -C "$target/DPF/dgl" -j4 cairo
cargo rustc --manifest-path ../lv2/Cargo.toml --target-dir "$target" --release --locked --crate-type staticlib
python3 parameters.py > "$target/vst-build/ports.inc"
make -j4 vst2 vst3
