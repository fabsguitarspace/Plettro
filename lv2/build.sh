#!/bin/sh
set -eu
cd "$(dirname "$0")"
bundle=target/bundles/Plettro.lv2
mkdir -p "$bundle"
cargo build --release --locked --target-dir target
install -m755 target/release/libplettro_lv2.so "$bundle/plettro.so"
cc -O2 -Wall -Wextra -Werror -fPIC -shared -Wl,-z,defs ui.c -o "$bundle/plettro_ui.so" $(pkg-config --cflags --libs lv2 cairo-xlib) -lm
install -m644 *.ttl "$bundle/"
cc -O2 -Wall -Wextra -Werror check.c $(pkg-config --cflags lv2) -lm -ldl -o target/check
target/check "$bundle/plettro.so"
