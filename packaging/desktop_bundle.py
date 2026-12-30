"""Assemble the Windows or macOS archive from the plugins just built."""
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import subprocess as sp
import sys
import zipfile

system, work = sys.argv[1], Path(sys.argv[2]).resolve()
common = runpy.run_path(str(Path(__file__).with_name("build-deb.py")))
meta = json.loads(common["output"]("cargo", "metadata", "--locked", "--format-version", "1",
                                   "--manifest-path", "lv2/Cargo.toml"))
version = next(p["version"] for p in meta["packages"] if p["name"] == "plettro-lv2")
windows = system == "windows"
ext, ui_class = ("dll", "WindowsUI") if windows else ("dylib", "CocoaUI")
name = f"plettro-plugins_{version}_" + ("windows-x64" if windows else "macos-universal")

pkg = work / "Plettro"
shutil.rmtree(pkg, ignore_errors=True)
built = work / "vst"
lv2 = pkg / "LV2/Plettro.lv2"
shutil.copytree(built / "Plettro.lv2", lv2)
shutil.copyfile("lv2/plettro.ttl", lv2 / "plettro.ttl")
manifest = Path("lv2/manifest.ttl").read_text()
for old, new in [
    ("<plettro.so>", f"<plettro.{ext}>"), ("<plettro_ui.so>", f"<plettro_ui.{ext}>"),
    ("ui:X11UI", f"ui:{ui_class}"),
    # The window built with DPF asks for these two, as every DPF plugin does.
    ("lv2:requiredFeature ui:parent ;", "lv2:requiredFeature ui:parent, "
     "<http://lv2plug.in/ns/ext/options#options>, <http://lv2plug.in/ns/ext/urid#map> ;"),
]:
    if manifest.count(old) != 1:
        raise SystemExit(f"Unexpected manifest: {old}")
    manifest = manifest.replace(old, new)
(lv2 / "manifest.ttl").write_text(manifest)
shutil.copytree(built / "Plettro.vst3", pkg / "VST3/Plettro.vst3")
if windows:
    (pkg / "VST2").mkdir()
    shutil.copyfile(built / "Plettro-vst.dll", pkg / "VST2/Plettro.dll")
    for path in pkg.rglob("*"):
        if path.suffix in (".dll", ".vst3") and path.is_file():
            sp.run(["x86_64-w64-mingw32-strip", "--strip-unneeded", path], check=True)
else:
    shutil.copytree(built / "Plettro.vst", pkg / "VST2/Plettro.vst")
    # Apple Silicon only loads signed code: a local signature, without an Apple certificate.
    for path in [*lv2.glob("*.dylib"), *pkg.glob("VST*/*/Contents/MacOS/Plettro")]:
        sp.run(["install_name_tool", "-id", path.name, path], check=True)
    for path in [*lv2.glob("*.dylib"), pkg / "VST2/Plettro.vst", pkg / "VST3/Plettro.vst3"]:
        sp.run(["codesign", "--force", "--sign", "-", path], check=True)
        sp.run(["codesign", "--verify", "--strict", path], check=True)

folders = {
    "windows": [r"C:\Program Files\Common Files\LV2", r"C:\Program Files\VstPlugins",
                r"C:\Program Files\Common Files\VST3"],
    "macos": ["~/Library/Audio/Plug-Ins/LV2", "~/Library/Audio/Plug-Ins/VST",
              "~/Library/Audio/Plug-Ins/VST3"],
}[system]
notes = {
    "windows": ("I file non hanno una firma digitale: Windows può mostrare un avviso.",
                "The files are not digitally signed: Windows may show a warning."),
    "macos": ("I plugin non hanno un certificato Apple. Se macOS li blocca, dopo la copia esegui nel Terminale:",
              "The plugins have no Apple certificate. If macOS blocks them, copy them and then run in Terminal:"),
}[system]
command = "" if windows else (
    "\n\n  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/LV2/Plettro.lv2 "
    "~/Library/Audio/Plug-Ins/VST/Plettro.vst ~/Library/Audio/Plug-Ins/VST3/Plettro.vst3")
need = "Windows 10/11 x64" if windows else "macOS 11+, Intel / Apple Silicon"
suffix = ["Plettro.lv2", "Plettro.dll" if windows else "Plettro.vst", "Plettro.vst3"]
paths = "\n".join(f"  {kind}/{item}  ->  {folder}" for kind, item, folder in
                  zip(["LV2", "VST2", "VST3"], suffix, folders))
readme = f"""Plettro Plugins {version} - {need}

ITALIANO
Allena la precisione delle pennate. Copia il formato che usa il tuo programma
(ne basta uno) nella cartella indicata, poi aggiorna la ricerca dei plugin:

{paths}

{notes[0]}{command}

ENGLISH
Trains your picking accuracy. Copy the format your host uses (one is enough)
into the folder shown above, then rescan the plugins.

{notes[1]}{command}

Plettro: Fabrizio's Guitar Space, https://github.com/fabsguitarspace/Plettro
Plugin: Guido Rizzi, https://github.com/somotechsrl/Plettro
GPL-3.0
"""
(pkg / ("LEGGIMI-README.txt")).write_bytes(
    readme.replace("\n", "\r\n" if windows else "\n").encode())
doc = pkg / "doc"
doc.mkdir()
shutil.copyfile("LICENSE", doc / "LICENSE.txt")
dpf, src = work / "DPF", work / "src"
text = common["notices"]([p for p in meta["packages"] if p["source"]])
for path in [dpf / "LICENSE", dpf / "distrho/src/xaymar-vst2/LICENSE", dpf / "dgl/src/pugl-upstream/COPYING",
             src / "cairo-1.18.2/COPYING", src / "cairo-1.18.2/COPYING-LGPL-2.1",
             src / "cairo-1.18.2/COPYING-MPL-1.1", src / "pixman-0.44.2/COPYING"]:
    text += f"\n\n{path.relative_to(work)}\n{path.read_text(errors='replace')}"
(doc / "THIRD-PARTY.txt").write_text(text, encoding="utf-8")

dest = Path("dist")
dest.mkdir(exist_ok=True)
archive = dest / f"{name}.zip"
with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
    for path in sorted(pkg.rglob("*")):
        out.write(path, path.relative_to(work))
(dest / f"{name}.sha256").write_text(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
print(archive, archive.stat().st_size)
