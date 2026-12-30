#!/bin/sh
set -eu
cd "$(dirname "$0")"
target=../lv2/target
dpf="$target/DPF"
rev=b2db699be0a10fb06690313ac5e097bfb4fe5d66
mkdir -p "$target/vst-build"
if [ ! -d "$dpf" ]; then
    git clone --no-checkout https://github.com/DISTRHO/DPF.git "$dpf"
    git -C "$dpf" checkout --detach "$rev"
    git -C "$dpf" submodule update --init --recursive
fi
test "$(git -C "$dpf" rev-parse HEAD)" = "$rev"
make -C "$dpf/dgl" -j4 cairo
cargo rustc --manifest-path ../lv2/Cargo.toml --target-dir "$target" --release --locked --crate-type staticlib
python3 parameters.py > "$target/vst-build/ports.inc"
python3 parameters.py map > "$target/vst-build/portmap.inc"
make -j4 vst2 vst3
