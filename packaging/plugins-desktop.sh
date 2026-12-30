#!/bin/bash
# Build the three plugin formats for Windows (from Linux, with MinGW-w64) or
# macOS (universal, on a Mac). Usage: plugins-desktop.sh windows|macos [work]
# Cairo is linked inside the plugins: nothing else has to be installed.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD system=$1
mkdir -p "${2:-lv2/target/$system}"
work=$(cd "${2:-lv2/target/$system}" && pwd)
export PLETTRO_TARGET=$work
jobs=$(getconf _NPROCESSORS_ONLN)
case $system in
windows)
    archs=x86_64 triple=x86_64-w64-mingw32 ext=dll
    export CC=$triple-gcc CXX=$triple-g++ AR=$triple-ar STRIP=$triple-strip WINDRES=$triple-windres
    ;;
macos)
    archs="x86_64 arm64" ext=dylib
    export MACOSX_DEPLOYMENT_TARGET=11.0 CC=clang CXX=clang++
    # DPF picks CPU options from the Mac it runs on; they must suit both architectures.
    export NOOPT=true
    ;;
*) echo "windows or macos" >&2; exit 2 ;;
esac

sources="pixman-0.44.2.tar.xz:50baf820dde0c5ff9714d03d2df4970f606a3d3b1024f5404c0398a9821cc4b0
cairo-1.18.2.tar.xz:a62b9bb42425e844cc3d6ddde043ff39dbabedd1542eba57a2eb79f85889d45a"
mkdir -p "$work/src"
for source in $sources; do
    file=${source%%:*}
    [ -f "$work/src/$file" ] || curl -fsSL "https://www.cairographics.org/releases/$file" -o "$work/src/$file"
    python3 - "$work/src/$file" "${source#*:}" <<'P'
import hashlib, sys
data = open(sys.argv[1], "rb").read()
if hashlib.sha256(data).hexdigest() != sys.argv[2]:
    raise SystemExit(f"Checksum mismatch: {sys.argv[1]}")
P
    [ -d "$work/src/${file%.tar.xz}" ] || tar -xf "$work/src/$file" -C "$work/src"
done

meson_library() { # arch, folder, options
    local arch=$1 name=$2; shift 2
    [ -f "$work/$arch/$name.done" ] && return
    PKG_CONFIG_PATH= PKG_CONFIG_LIBDIR="$work/$arch/lib/pkgconfig" meson setup "$work/$arch/build-$name" "$work/src/$name" \
        --cross-file "$work/$arch/cross.ini" --prefix "$work/$arch" --libdir lib --buildtype release \
        --default-library static --wrap-mode nofallback --auto-features disabled -Dtests=disabled "$@"
    ninja -C "$work/$arch/build-$name" install
    touch "$work/$arch/$name.done"
}
for arch in $archs; do
    mkdir -p "$work/$arch"
    if [ "$system" = windows ]; then
        cat > "$work/$arch/cross.ini" <<I
[binaries]
c = '$CC'
cpp = '$CXX'
ar = '$AR'
strip = '$STRIP'
windres = '$WINDRES'
pkg-config = 'pkg-config'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
I
    else
        family=$arch; [ "$arch" = arm64 ] && family=aarch64
        cat > "$work/$arch/cross.ini" <<I
[binaries]
c = ['clang', '-arch', '$arch']
cpp = ['clang++', '-arch', '$arch']
objc = ['clang', '-arch', '$arch']
ar = 'ar'
strip = 'strip'
pkg-config = 'pkg-config'
[host_machine]
system = 'darwin'
cpu_family = '$family'
cpu = '$family'
endian = 'little'
I
    fi
    meson_library "$arch" pixman-0.44.2
    options=()
    [ "$system" = macos ] && options=(-Dquartz=enabled)
    meson_library "$arch" cairo-1.18.2 ${options[@]+"${options[@]}"}
done

if [ "$system" = macos ]; then
    prefix=$work/universal
    mkdir -p "$prefix/lib/pkgconfig"
    cp -R "$work/x86_64/include" "$prefix/"
    for lib in pixman-1 cairo; do
        lipo -create "$work"/{x86_64,arm64}/lib/lib$lib.a -output "$prefix/lib/lib$lib.a"
    done
    for file in "$work"/x86_64/lib/pkgconfig/*.pc; do
        sed "s#$work/x86_64#$prefix#g" "$file" > "$prefix/lib/pkgconfig/$(basename "$file")"
    done
    export CFLAGS="-arch x86_64 -arch arm64"
    export LDFLAGS="$CFLAGS"
else
    prefix=$work/x86_64
    export CFLAGS="-DCAIRO_WIN32_STATIC_BUILD"
fi
export CFLAGS="$CFLAGS -I$prefix/include" CXXFLAGS="$CFLAGS -I$prefix/include"
export PKG_CONFIG_PATH= PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig" PKG_CONFIG="pkg-config --static"

vst/dpf.sh "$work/DPF"
# The LV2 header that DPF carries, at the path used by the Linux package.
mkdir -p "$work/include/lv2/core"
cp "$work/DPF/distrho/src/lv2/lv2.h" "$work/include/lv2/core/"
export CXXFLAGS="$CXXFLAGS -I$work/include"
mkdir -p "$work/vst-build" "$work/rust"
rust_library() { # crate type, output
    local built=() target name
    for arch in $archs; do
        case $system-$arch in
            windows-*) target=x86_64-pc-windows-gnu ;;
            macos-arm64) target=aarch64-apple-darwin ;;
            *) target=x86_64-apple-darwin ;;
        esac
        env -u CC -u CXX -u AR -u CFLAGS -u LDFLAGS \
            cargo rustc --manifest-path lv2/Cargo.toml --target-dir "$work/rust" --target "$target" --release --locked --crate-type "$1"
        name=libplettro_lv2.a
        [ "$1" = cdylib ] && { name=libplettro_lv2.dylib; [ "$system" = windows ] && name=plettro_lv2.dll; }
        built+=("$work/rust/$target/release/$name")
    done
    if [ "$system" = macos ]; then lipo -create "${built[@]}" -output "$2"; else cp "${built[0]}" "$2"; fi
}
rust_library staticlib "$work/libplettro_lv2.a"
bundle=$work/vst/Plettro.lv2
mkdir -p "$bundle"
rust_library cdylib "$bundle/plettro.$ext"
(cd vst && python3 parameters.py > "$work/vst-build/ports.inc")
CXXFLAGS="$CXXFLAGS -I$prefix/include/cairo -include $root/vst/no_png.h" make -C "$work/DPF/dgl" -j"$jobs" cairo
make -C vst -j"$jobs" vst2 vst3 lv2_window PLETTRO_LIB="$work/libplettro_lv2.a"
mv "$bundle/Plettro_ui.$ext" "$bundle/plettro_ui.$ext"

# The checks, to run on the target system.
mkdir -p "$work/checks"
exe=; [ "$system" = windows ] && exe=.exe
flags=(-O2 -Wall -I"$work/include")
window=(-std=c++17 -I"$work/DPF/distrho/src" -I"$work/DPF/distrho")
if [ "$system" = windows ]; then
    $CC "${flags[@]}" -static lv2/check.c -lm -o "$work/checks/check$exe"
    $CXX "${flags[@]}" "${window[@]}" -static vst/window.cpp -lgdi32 -o "$work/checks/window$exe"
else
    $CC "${flags[@]}" -arch x86_64 -arch arm64 lv2/check.c -o "$work/checks/check"
    $CXX "${flags[@]}" "${window[@]}" -arch x86_64 -arch arm64 -fobjc-arc -x objective-c++ vst/window.cpp \
        -framework Cocoa -o "$work/checks/window"
fi
python3 packaging/desktop_bundle.py "$system" "$work"
