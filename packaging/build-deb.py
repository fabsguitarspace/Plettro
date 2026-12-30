#!/usr/bin/env python3
"""Build a Linux amd64 package from the locked Cargo project, without root."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def notices(packages):
    files = {}
    for package in packages:
        if package["name"] == "plettro":
            continue
        directory = Path(package["manifest_path"]).parent
        licenses = sorted(directory.glob("LICENSE*"))
        if package["source"] and "github.com/anomalyco/rune" in package["source"]:
            rune = directory.parents[1]
            licenses.extend([rune / "LICENSE", rune / "THIRD_PARTY_NOTICES.md"])
            if package["name"] == "rune-text-fonts":
                licenses.extend(sorted((directory / "assets").glob("*LICENSE*")))
        if package["name"] == "dasp_sample" and "Apache-2.0" in package["license"]:
            licenses.append(Path("/usr/share/common-licenses/Apache-2.0"))
        if not licenses:
            raise SystemExit(f"Missing license for {package['name']}")
        for path in licenses:
            files.setdefault(path, []).append(f"{package['name']} {package['version']}")
    return "\n\n".join(", ".join(names) + "\n\n" + path.read_text()
                       for path, names in files.items())


def build():
    if output("dpkg", "--print-architecture") != "amd64":
        raise SystemExit("This package requires an amd64 build host")
    subprocess.run(["cargo", "build", "--release", "--locked"], check=True)
    metadata = json.loads(output("cargo", "metadata", "--locked", "--format-version",
                                 "1", "--filter-platform", "x86_64-unknown-linux-gnu"))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "plettro")
    # Debian sorts ~ before the final release.
    version = version.replace("-rc.", "~rc.")
    binary = Path(metadata["target_directory"]) / "release/plettro"
    dest = ROOT / "dist"
    dest.mkdir(exist_ok=True)
    deb = dest / f"plettro_{version}_amd64.deb"
    with tempfile.TemporaryDirectory() as work:
        root = Path(work) / "pkg"

        def install(source, path, mode=0o644):
            target = root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            target.chmod(mode)
            return target

        exe = install(binary, "usr/bin/plettro", 0o755)
        subprocess.run(["strip", "--strip-unneeded", exe], check=True)
        desktop = install("packaging/plettro.desktop", "usr/share/applications/plettro.desktop")
        subprocess.run(["desktop-file-validate", desktop], check=True)
        install("assets/mark.png", "usr/share/icons/hicolor/64x64/apps/plettro.png")
        doc = Path("usr/share/doc/plettro")
        install("LICENSE", doc / "copyright")
        for name in ("NOTE-LINUX.md", "esercizi.md", "ingresso.png", "risultati.png"):
            install(Path("docs") / name, doc / name)
        (root / doc / "THIRD-PARTY.txt").write_text(notices(metadata["packages"]))
        # dpkg-shlibdeps resolves linked libraries. Rune and JACK also load
        # several libraries dynamically, so declare those explicitly below.
        (Path(work) / "debian").mkdir()
        (Path(work) / "debian/control").write_text("Source: plettro\n\nPackage: plettro\nArchitecture: amd64\n")
        deps = subprocess.check_output(["dpkg-shlibdeps", "-O", "-S"+str(root), exe], cwd=work,
                                       text=True).strip().removeprefix("shlibs:Depends=")
        size = sum((p.stat().st_size + 1023) // 1024 if p.is_file() else 1
                   for p in root.rglob("*"))
        (root / "DEBIAN").mkdir()
        (root / "DEBIAN/control").write_text(f"""Package: plettro
Version: {version}
Architecture: amd64
Section: sound
Priority: optional
Installed-Size: {size}
Maintainer: Fabrizio Guitar Space <fabsguitarspace@users.noreply.github.com>
Homepage: https://github.com/fabsguitarspace/Plettro
Depends: {deps}, libvulkan1, libwayland-client0, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1
Suggests: jackd2, qjackctl, zita-ajbridge, alsa-utils, util-linux, libglib2.0-bin
Recommends: xdg-utils, mesa-vulkan-drivers | vulkan-icd
Description: Guitar picking and timing trainer with ALSA or JACK routing
 Practice rhythmic subdivisions with a metronome and measure picking
 accuracy over sixteen bars. Includes USB and HDMI device discovery.
""")
        subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "-z6",
                        "--build", root, deb], check=True)
    digest = hashlib.sha256(deb.read_bytes()).hexdigest()
    deb.with_suffix(".deb.sha256").write_text(f"{digest}  {deb.name}\n")


if __name__ == "__main__":
    build()
