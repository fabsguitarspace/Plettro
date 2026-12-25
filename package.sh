#!/bin/zsh
set -eu
cd "${0:A:h}"
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release --locked
mkdir -p Plettro.app/Contents/MacOS
mkdir -p Plettro.app/Contents/Resources
cp -R assets/*.lproj assets/Plettro.icns Plettro.app/Contents/Resources/
cp Info.plist Plettro.app/Contents/
cp target/release/plettro Plettro.app/Contents/MacOS/plettro.new
mv Plettro.app/Contents/MacOS/plettro.new Plettro.app/Contents/MacOS/plettro
codesign --force --sign - Plettro.app
codesign --verify --strict Plettro.app
