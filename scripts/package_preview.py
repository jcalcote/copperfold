#!/usr/bin/env python3
"""Build a transferable preview archive from a locked release executable."""
import argparse
import hashlib
import json
import mmap
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

from package_windows import examples, package as package_windows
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
            # Cargo gives vendored path patches and first-party crates a null source.
            if p["id"] in metadata["workspace_members"] or (p["name"], "v" + p["version"]) not in identities:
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
            if base == ROOT / "vendor/egui-winit":
                files.update(base / name for name in ("COPPERFOLD.md", "LICENSE-APACHE", "LICENSE-MIT"))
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


def solver_format(data, platform):
    """Check the target executable container in addition to the trusted digest."""
    if len(data) < 64:
        return False
    if platform == "windows":
        offset = int.from_bytes(data[60:64], "little")
        return (data.startswith(b"MZ") and 64 <= offset <= len(data) - 24
                and data[offset:offset + 4] == b"PE\0\0")
    if platform == "linux":
        return data.startswith(b"\x7fELF") and data[4] in (1, 2) and data[5] in (1, 2)
    # Mach-O 64 or a universal binary.
    return platform == "macos" and data[:4].hex() in {"cffaedfe", "feedfacf", "cafebabe", "cafebabf"}


def validate_solver(directory, platform, native, expected_sha256=None):
    binary = "ngspice.exe" if platform == "windows" else "ngspice"
    # These are the unmodified source and notices from the pinned build recipe.
    hashes = {
        "ngspice_47+ds.orig.tar.gz": "004b2f7af4c862ed56a89a353e87889b58c21a5a56d13f45a9138d681c3f5dad",
        "COPYING": "6d939001e899ede403277fb37124c2af6f1cf92926465cd8f4bf59859e06f579",
        "README.txt": "3f303d0f897f0c42b2821bd6ac183d60986187e0c2348e010131105e31c7012c",
        "build_ngspice.sh": hashlib.sha256((ROOT / "scripts/build_ngspice.sh").read_bytes()).hexdigest(),
    }
    files = (binary, *hashes)
    for filename in files:
        source = directory / filename
        if not source.is_file() or not source.stat().st_size:
            raise ValueError(f"Missing or empty {source}")
        if filename in hashes and hashlib.sha256(source.read_bytes()).hexdigest() != hashes[filename]:
            raise ValueError(f"Unexpected digest for {source}")
    exe = directory / binary
    if not native and not expected_sha256:
        raise ValueError("Cross-packaging requires --solver-sha256 from the tested target executable")
    data = exe.read_bytes()
    if expected_sha256 and hashlib.sha256(data).hexdigest() != expected_sha256.lower():
        raise ValueError(f"Unexpected executable digest for {exe}")
    if not solver_format(data, platform):
        raise ValueError(f"Invalid {platform} executable format for {exe}")
    if native:
        result = subprocess.run([exe.resolve(), "--version"], capture_output=True, timeout=10)
        if result.returncode or b"ngspice-47 " not in result.stdout + result.stderr:
            raise ValueError(f"Cannot start ngspice 47 from {exe}")
    return files


def stage_documents(stage, version):
    """Bundle user-facing resources and point engineering references at the repository."""
    docs = ROOT / "docs"
    for source, destination, references in (
        ("for-altium-users.md", "Copperfold for Altium users.md",
         ("specs/assembly-variants.md", "specs/016-m05.md")),
        ("filter-expressions.md", "filter-expressions.md",
         ("specs/014-m09.md", "../crates/eda-engine/src/filter.rs")),
    ):
        text = (docs / source).read_text(encoding="utf-8")
        for link in references:
            path = (docs / link).resolve(strict=True).relative_to(ROOT).as_posix()
            text = text.replace(f"({link})", f"(https://github.com/jcalcote/copperfold/blob/main/{path})")
        text = text.replace("for-altium-users.md#", "Copperfold%20for%20Altium%20users.md#")
        (stage / destination).write_text(text, encoding="utf-8")
    (stage / "examples").mkdir()
    shutil.copyfile(docs / "examples/assembly-bom.json", stage / "examples/assembly-bom.json")
    screenshots = stage / "images/desktop"
    screenshots.mkdir(parents=True)
    for image in ("constraint-grid.png", "applicable-rules.png", "spi-harness.png", "channel-demo.png"):
        shutil.copyfile(docs / "images/desktop" / image, screenshots / image)
    shutil.copyfile(docs / f"releases/{version}.md", stage / "Release notes.md")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--solver", type=Path, default=ROOT / "target/solver",
                        help="matching batch solver built by scripts/build_ngspice.sh")
    parser.add_argument("--solver-sha256",
                        help="SHA256 recorded on the target host after testing ngspice, required for cross-packaging")
    parser.add_argument("--target", help="Rust target triple (default: host)")
    parser.add_argument("--executable", type=Path, help="override target/release executable")
    parser.add_argument("--candidate", help="optional prerelease suffix, for example rc2")
    parser.add_argument("--mingw-licenses", type=Path, help="MinGW-w64 runtime license directory for a GNU Windows cross-build")
    parser.add_argument("--smoke", action="store_true", help="run the packaged executable on this host")
    parser.add_argument("--fixture-version", help=argparse.SUPPRESS)
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    host = next(line.split()[1] for line in output("rustc", "-vV").splitlines()
                if line.startswith("host:"))
    target = args.target or host
    platform = next(name for token, name in [("windows", "windows"), ("darwin", "macos"),
                                             ("linux", "linux")] if token in target)
    try:
        solver_files = validate_solver(args.solver, platform, target == host, args.solver_sha256)
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        parser.error(f"{error}. Run scripts/build_ngspice.sh for the target platform.")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    label = f"{version}-{args.candidate}" if args.candidate else version
    if args.fixture_version:
        if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.fixture_version) or args.output.resolve().is_relative_to(ROOT):
            parser.error("Use an isolated directory and a stable fixture version")
        label = args.fixture_version
    name = "copperfold.exe" if platform == "windows" else "copperfold"
    exe = args.executable or ROOT / "target" / (target if args.target else "") / "release" / name
    with exe.open("rb") as handle, mmap.mmap(handle.fileno(), 0, access=mmap.ACCESS_READ) as binary:
        if (binary.find(b"COPPERFOLD-DISPOSABLE-FIXTURE") >= 0) != bool(args.fixture_version):
            parser.error("Cannot mix disposable and production builds")
    directory = args.output / label
    directory.mkdir(parents=True, exist_ok=True)
    suffix = ".zip" if platform == "windows" else ".tar.gz"
    archive = directory / f"copperfold-{label}-{target}{suffix}"
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp)
        for license_name in ("LICENSE-MIT", "LICENSE-APACHE"):
            shutil.copyfile(ROOT / license_name, stage / license_name)
        shutil.copyfile(ROOT / "fixtures/libraries/LibrePCB_Base.lplib/LICENSE.txt", stage / "LibrePCB-CC0.txt")
        stage_documents(stage, version)
        subprocess.run([sys.executable, ROOT / "scripts/generic_catalog.py",
                        stage / "Generic Components.html"], check=True)
        if args.fixture_version:
            atlas = stage / "Generic Components.html"
            atlas.write_text(atlas.read_text(encoding="utf-8").replace(
                f"COPPERFOLD / {version}<", f"COPPERFOLD / {label}<"), encoding="utf-8")
            (stage / "Release notes.md").write_text(
                f"# Copperfold {label} · Disposable upgrade rehearsal\n\n"
                "Test installation, release verification, rollback and safe cleanup on a disposable profile.\n",
                encoding="utf-8")
        notices = stage / "Third-party notices.txt"
        write_notices(notices, target)
        write_toolchain_notices(notices, target, args.mingw_licenses)
        trust = (ROOT / "apps/copperfold/update-key.hex").read_text().strip()
        if args.fixture_version:
            trust = "disposable-fixture"
        (stage / "BUILD.txt").write_text(
            f"Copperfold {label}\nTarget {target}\nCommit {output('git', 'rev-parse', 'HEAD').strip()}\n"
            f"Executable SHA256 {hashlib.sha256(exe.read_bytes()).hexdigest()}\n"
            f"Update trust {trust or 'unprovisioned'}\n", encoding="utf-8")
        solver = "ngspice.exe" if platform == "windows" else "ngspice"
        runtime = stage / ("Copperfold.app/Contents/MacOS" if platform == "macos" else "") / "simulation"
        runtime.mkdir(parents=True)
        for filename in solver_files:
            shutil.copyfile(args.solver / filename, runtime / filename)
        if args.solver_sha256 and hashlib.sha256((runtime / solver).read_bytes()).hexdigest() != args.solver_sha256.lower():
            parser.error("Staged solver does not match --solver-sha256")
        (runtime / solver).chmod(0o755)
        if platform == "windows":
            package_windows(exe, archive, report=False)
            with zipfile.ZipFile(archive) as bundle:
                bundle.extractall(stage)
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
            for filename, content in examples():
                target_file = stage / filename
                target_file.parent.mkdir(parents=True, exist_ok=True)
                target_file.write_bytes(content)
        if platform == "macos":
            resources = contents / "Resources"
            resources.mkdir()
            for item in list(stage.iterdir()):
                if item != contents.parent:
                    if item.is_dir():
                        shutil.copytree(item, resources / item.name)
                    else:
                        shutil.copy(item, resources)
            png = (ROOT / "apps/copperfold/assets/icons/copperfold-256.png").read_bytes()
            (resources / "Copperfold.icns").write_bytes(
                b"icns" + (len(png) + 16).to_bytes(4, "big") + b"ic08" + (len(png) + 8).to_bytes(4, "big") + png)
            with (contents / "Info.plist").open("rb") as f:
                info = plistlib.load(f)
            info.update(CFBundleIconFile="Copperfold.icns", CFBundleVersion=label, CFBundleShortVersionString=label)
            with (contents / "Info.plist").open("wb") as f:
                plistlib.dump(info, f)
        inventory = {item.relative_to(stage).as_posix(): hashlib.sha256(item.read_bytes()).hexdigest()
                     for item in sorted(stage.rglob("*")) if item.is_file()
                     and (platform != "macos" or item.is_relative_to(contents))}
        index = resources if platform == "macos" else stage
        (index / "COPPERFOLD.json").write_text(json.dumps(dict(version=label, target=target, files=inventory)),
                                               encoding="utf-8")
        if platform == "windows":
            with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as bundle:
                for item in sorted(stage.rglob("*")):
                    if item.is_file():
                        bundle.write(item, item.relative_to(stage))
        else:
            with tarfile.open(archive, "w:gz", compresslevel=6, format=tarfile.USTAR_FORMAT) as bundle:
                for item in sorted(stage.iterdir()):
                    bundle.add(item, item.name)
    checksum = f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n"
    archive.with_name(archive.name + ".sha256").write_bytes(checksum.encode("ascii"))
    print(checksum.strip())
    if args.smoke:
        verify(archive)


if __name__ == "__main__":
    main()
