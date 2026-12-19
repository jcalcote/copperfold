#!/usr/bin/env python3
"""Build a transferable preview archive from a locked release executable."""
import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

from package_windows import example_documents, package as package_windows
from smoke_package import verify

ROOT = Path(__file__).resolve().parents[1]


def output(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf-8")


def write_notices(destination, target):
    metadata = json.loads(output("cargo", "metadata", "--locked", "--format-version", "1",
                                 "--filter-platform", target))
    tree = output("cargo", "tree", "-p", "copperfold", "--locked", "--target", target,
                  "-e", "normal", "--prefix", "none", "--format", "{p}")
    identities = {tuple(line.split()[:2]) for line in tree.splitlines()}
    with destination.open("w", encoding="utf-8") as notices:
        notices.write("Copperfold executable dependencies and bundled notices\n")
        for p in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
            if not p["source"] or (p["name"], "v" + p["version"]) not in identities:
                continue
            base = Path(p["manifest_path"]).parent
            print("\n", p["name"], p["version"], p["license"] or p["license_file"],
                  p["repository"] or "", ", ".join(p["authors"]), file=notices)
            files = {path for path in base.rglob("*") if path.is_file() and
                     path.name.lower().startswith(("license", "licence", "copying", "notice",
                                                   "copyright", "unlicense"))}
            if p["license_file"]:
                files.add(base / p["license_file"])
            if p["name"] == "epaint_default_fonts":
                files.update((base / "fonts").glob("*.txt"))
            for path in sorted(files):
                if path.suffix.lower() in {".rs", ".c", ".h", ".py", ".sh"}:
                    continue
                print(path.relative_to(base), path.read_text(encoding="utf-8", errors="replace"),
                      sep="\n", file=notices)


def write_toolchain_notices(destination, target, mingw_licenses):
    with destination.open("a", encoding="utf-8") as notices:
        rust_version = output("rustc", "--version").split()[1]
        print(f"\nRust standard library {rust_version}, MIT OR Apache-2.0",
              f"https://doc.rust-lang.org/{rust_version}/copyright.html", sep="\n", file=notices)
        if target.endswith("windows-gnu"):
            if mingw_licenses is None:
                raise ValueError("--mingw-licenses must identify the matching MinGW license directory")
            for name in ("mingw64-crt", "mingw64-headers", "mingw64-libgcc", "mingw64-winpthreads"):
                files = sorted((mingw_licenses / name).glob("COPYING*"))
                if not files:
                    raise ValueError(f"missing MinGW notices for {name}")
                for path in files:
                    print(name, path.name, path.read_text(errors="replace"), sep="\n", file=notices)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--solver", type=Path, default=ROOT / "target/solver",
                        help="matching batch solver built by scripts/build_ngspice.sh")
    parser.add_argument("--target", help="Rust target triple (default: host)")
    parser.add_argument("--executable", type=Path, help="override target/release executable")
    parser.add_argument("--candidate", help="optional prerelease suffix, for example rc2")
    parser.add_argument("--mingw-licenses", type=Path, help="MinGW-w64 runtime license directory for a GNU Windows cross-build")
    parser.add_argument("--smoke", action="store_true", help="run the packaged executable on this host")
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    host = next(line.split()[1] for line in output("rustc", "-vV").splitlines()
                if line.startswith("host:"))
    target = args.target or host
    platform = next(name for token, name in [("windows", "windows"), ("darwin", "macos"),
                                             ("linux", "linux")] if token in target)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    label = f"{version}-{args.candidate}" if args.candidate else version
    name = "copperfold.exe" if platform == "windows" else "copperfold"
    exe = args.executable or ROOT / "target" / (target if args.target else "") / "release" / name
    directory = args.output / label
    directory.mkdir(parents=True, exist_ok=True)
    suffix = ".zip" if platform == "windows" else ".tar.gz"
    archive = directory / f"copperfold-{label}-{target}{suffix}"
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp)
        for license_name in ("LICENSE-MIT", "LICENSE-APACHE"):
            shutil.copyfile(ROOT / license_name, stage / license_name)
        shutil.copyfile(ROOT / "fixtures/libraries/LibrePCB_Base.lplib/LICENSE.txt", stage / "LibrePCB-CC0.txt")
        shutil.copyfile(ROOT / "docs/for-altium-users.md", stage / "Copperfold for Altium users.md")
        screenshots = stage / "images/desktop"
        screenshots.mkdir(parents=True)
        for image in ("constraint-grid.png", "applicable-rules.png", "spi-harness.png", "channel-demo.png"):
            shutil.copyfile(ROOT / "docs/images/desktop" / image, screenshots / image)
        shutil.copyfile(ROOT / f"docs/releases/{version}.md", stage / "Release notes.md")
        subprocess.run([sys.executable, ROOT / "scripts/generic_catalog.py",
                        stage / "Generic Components.html"], check=True)
        # Generate outside staging so session metadata cannot enter the archive.
        for demo, example, flags in (("Bus Demo", "bus_reference", []),
                                     ("Hierarchical Bus", "bus_reference", ["--hierarchical"]),
                                     ("Channel Demo", "controller", [])):
            with tempfile.TemporaryDirectory() as tmp_bus:
                source = Path(tmp_bus) / "demo"
                subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                                "--example", example, "--", source, *flags], cwd=ROOT, check=True)
                dest = stage / demo
                dest.mkdir()
                for document in source.glob("*.eda*"):
                    if document.is_file():
                        shutil.copyfile(document, dest / document.name)
        rc = stage / "Generic RC"
        rc.mkdir()
        for name_rc in ("rc.edaproj", "rc.edasim", "Sheet1.edasch", "PCB1.edapcb",
                        "symbols.edaschlib", "footprints.edapcblib", "fabrication.edaoutjob"):
            shutil.copyfile(ROOT / "fixtures/generic_rc" / name_rc, rc / name_rc)
        notices = stage / "Third-party notices.txt"
        write_notices(notices, target)
        write_toolchain_notices(notices, target, args.mingw_licenses)
        (stage / "BUILD.txt").write_text(
            f"Copperfold {label}\nTarget {target}\nCommit {output('git', 'rev-parse', 'HEAD').strip()}\n"
            f"Executable SHA256 {hashlib.sha256(exe.read_bytes()).hexdigest()}\n", encoding="utf-8")
        solver = "ngspice.exe" if platform == "windows" else "ngspice"
        runtime = stage / ("Copperfold.app/Contents/MacOS" if platform == "macos" else "") / "simulation"
        runtime.mkdir(parents=True)
        for filename in (solver, "COPYING", "README.txt", "build_ngspice.sh", "ngspice_47+ds.orig.tar.gz"):
            source = args.solver / filename
            if not source.is_file():
                raise ValueError(f"Missing {source}. Run scripts/build_ngspice.sh for the target platform.")
            shutil.copyfile(source, runtime / filename)
        (runtime / solver).chmod(0o755)
        example = ROOT / "fixtures/simulation/power-io-bypass.edasim"
        if platform == "windows":
            package_windows(exe, archive, report=False)
            with zipfile.ZipFile(archive, "a", zipfile.ZIP_DEFLATED) as bundle:
                bundle.write(example, "Power IO/power_io.edasim")
                for item in sorted(stage.rglob("*")):
                    if item.is_file():
                        bundle.write(item, item.relative_to(stage))
        else:
            install = stage / name
            if platform == "macos":
                contents = stage / "Copperfold.app/Contents"
                install = contents / "MacOS" / name
                install.parent.mkdir(parents=True, exist_ok=True)
                with (contents / "Info.plist").open("wb") as f:
                    plistlib.dump(dict(CFBundleExecutable=name, CFBundleName="Copperfold",
                                       CFBundleIdentifier="io.github.jcalcote.copperfold",
                                       CFBundlePackageType="APPL", CFBundleVersion=version,
                                       CFBundleShortVersionString=version), f)
            shutil.copyfile(exe, install)
            install.chmod(0o755)
            for fixture, folder in [("power_io_preview", "Power IO"), ("catalog_power_io", "Catalog Power IO")]:
                (stage / folder).mkdir()
                for path in example_documents(fixture):
                    shutil.copyfile(path, stage / folder / path.name)
            shutil.copyfile(example, stage / "Power IO/power_io.edasim")
            with tarfile.open(archive, "w:gz", compresslevel=6) as bundle:
                for item in sorted(stage.iterdir()):
                    bundle.add(item, item.name)
    checksum = f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n"
    archive.with_name(archive.name + ".sha256").write_bytes(checksum.encode("ascii"))
    print(checksum.strip())
    if args.smoke:
        verify(archive)


if __name__ == "__main__":
    main()
