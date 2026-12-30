"""Build the three Plettro formats as a script-free Linux package."""
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import subprocess as sp
import tempfile
import tarfile

common = runpy.run_path(str(Path(__file__).with_name("build-deb.py")))
output = common["output"]
if output("dpkg", "--print-architecture") != "amd64":
    raise SystemExit("amd64 required")
# Carla drops the whole plugin card, name included, when the author is not ASCII.
for line in Path("lv2/plettro.ttl").read_text().splitlines():
    if ("foaf:name" in line or "doap:name" in line) and not line.isascii():
        raise SystemExit(f"ASCII only in LV2 names: {line.strip()}")
for build in ["lv2/build.sh", "vst/build.sh"]:
    sp.run([build], check=True)
meta = json.loads(output("cargo", "metadata", "--locked", "--format-version", "1",
                         "--manifest-path", "lv2/Cargo.toml"))
version = next(p["version"] for p in meta["packages"] if p["name"] == "plettro-lv2")
name = "plettro-plugins"
dest = Path("dist")
dest.mkdir(exist_ok=True)
base = dest / f"{name}_{version}_amd64"
target = Path("lv2/target")
dpf = target / "DPF"
with tempfile.TemporaryDirectory() as work:
    root = Path(work) / "pkg"
    lib = root / "usr/lib"
    shutil.copytree(target / "bundles/Plettro.lv2", lib / "lv2/Plettro.lv2")
    shutil.copytree(target / "vst/Plettro.vst3", lib / "vst3/Plettro.vst3")
    (lib / "vst").mkdir()
    shutil.copyfile(target / "vst/Plettro-vst.so", lib / "vst/Plettro.so")
    binaries = sorted(lib.rglob("*.so"))
    for binary in binaries:
        binary.chmod(0o755)
        sp.run(["strip", "--strip-unneeded", binary], check=True)
    doc = root / "usr/share/doc" / name
    doc.mkdir(parents=True)
    shutil.copyfile("docs/plugin.md", doc / "README.md")
    shutil.copyfile("LICENSE", doc / "copyright")
    text = common["notices"]([p for p in meta["packages"] if p["source"]])
    for path in [Path("/usr/share/doc/lv2-dev/copyright"), dpf / "LICENSE",
                 dpf / "distrho/src/xaymar-vst2/LICENSE", dpf / "dgl/src/pugl-upstream/COPYING"]:
        text += f"\n\n{path}\n{path.read_text()}"
    (doc / "THIRD-PARTY.txt").write_text(text)
    (root / "DEBIAN").mkdir()
    debian = Path(work) / "debian"
    debian.mkdir()
    (debian / "control").write_text(f"Source: {name}\n\nPackage: {name}\nArchitecture: amd64\n")
    deps = sp.check_output(["dpkg-shlibdeps", "-O", *binaries], cwd=work, text=True)
    deps = deps.strip().removeprefix("shlibs:Depends=")
    (root / "DEBIAN/control").write_text(f"""Package: {name}
Version: {version}
Architecture: amd64
Section: sound
Priority: optional
Maintainer: Guido Rizzi <guido-rizzi@localhost.invalid>
Depends: {deps}
Description: Plettro guitar timing trainer for LV2, VST2 and VST3
 Original by Fabrizio's Guitar Space. Plugin port by Guido Rizzi.
 Includes a bilingual Italian and English X11 editor.
""")
    deb, archive = Path(str(base)+".deb"), Path(str(base)+".tar.gz")
    sp.run(["dpkg-deb", "--root-owner-group", "--build", root, deb], check=True)
    with tarfile.open(archive, "w:gz") as tar:
        tar.add(lib, arcname="Plettro")
        tar.add(doc, arcname="Plettro/doc")
    Path(str(base)+".sha256").write_text("".join(
        f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in [deb, archive]))
