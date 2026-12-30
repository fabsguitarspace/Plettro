#!/bin/sh
# Fetch the pinned DISTRHO Plugin Framework into the given folder.
set -eu
dpf=$1
patch=$(cd "$(dirname "$0")" && pwd)/pugl-mac.patch
rev=b2db699be0a10fb06690313ac5e097bfb4fe5d66
if [ ! -d "$dpf" ]; then
    git clone --no-checkout https://github.com/DISTRHO/DPF.git "$dpf"
    git -C "$dpf" checkout --detach "$rev"
    git -C "$dpf" submodule update --init --recursive
fi
test "$(git -C "$dpf" rev-parse HEAD)" = "$rev"
pugl=$dpf/dgl/src/pugl-upstream
grep -q "wrapperView setReshaped" "$pugl/src/mac.m" || git -C "$pugl" apply "$patch"
