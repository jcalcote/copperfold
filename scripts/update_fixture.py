#!/usr/bin/env python3
"""Build complete local packages. Feed path, test key and version are compiled into debug builds only."""
import argparse
import json
import os
from pathlib import Path
import shutil
import re
import subprocess
import sys
import tempfile

from sign_update import ROOT, public_key, sign


def run(*args, **kwargs):
    subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def publish(directory, release):
    source = directory / f"v{release}.json"
    (directory / "latest.json").write_bytes(source.read_bytes())


def build(directory, versions, solver):
    if directory.is_relative_to(ROOT):
        raise ValueError("Use a disposable directory outside the checkout")
    directory.mkdir(mode=0o700)
    if Path(tempfile.gettempdir()).resolve().is_relative_to(ROOT):
        raise ValueError("Use a temporary directory outside the checkout")
    with tempfile.TemporaryDirectory() as tmp:
        private = Path(tmp) / "temporary.pem"
        public = directory / "public.pem"
        trust = directory / "public.hex"
        run("openssl", "genpkey", "-algorithm", "ED25519", "-out", private)
        run("openssl", "pkey", "-in", private, "-pubout", "-out", public)
        trust.write_text(public_key(public))
        for version in versions:
            env = dict(os.environ, COPPERFOLD_TEST_FEED=str(directory), COPPERFOLD_TEST_VERSION=version)
            run("cargo", "build", "--locked", "--profile", "update-fixture", "-p", "copperfold", env=env)
            name = "copperfold.exe" if os.name == "nt" else "copperfold"
            target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
            exe = directory / name
            shutil.copy(target / "update-fixture" / name, exe)
            if sys.platform == "linux":
                run("strip", exe)
            run(sys.executable, "scripts/package_preview.py", "--executable", exe, "--solver", solver,
                "--output", directory, "--fixture-version", version)
            exe.unlink()
            source, = (directory / version).glob("*.zip" if os.name == "nt" else "*.tar.gz")
            assets = sign(source, private, public, trust)
            url = "https://github.com/jcalcote/copperfold/releases"
            records = []
            for item in assets:
                shutil.copy(item, directory)
                records.append(dict(name=item.name, size=item.stat().st_size,
                                    browser_download_url=f"{url}/download/v{version}/{item.name}"))
            release = dict(draft=False, prerelease=False, tag_name=f"v{version}", assets=records,
                           html_url=f"{url}/tag/v{version}",
                           body=f"Copperfold {version} · Disposable upgrade rehearsal\n\n"
                           + "This package contains the application, examples, guide and batch solver.\n"
                           + "It uses an isolated local feed for this walkthrough.\n\n"
                           + "\n".join(f"Verification step {i} · Check the saved design." for i in range(1, 15)))
            (directory / f"v{version}.json").write_text(json.dumps(release))
            shutil.unpack_archive(source, directory / f"Portable Ω {version}")
        publish(directory, versions[1])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--versions", nargs="+", default=["0.13.0", "0.14.0"])
    parser.add_argument("--solver", type=Path, default=ROOT / "target/solver")
    parser.add_argument("--latest")
    args = parser.parse_args()
    if any(not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", v) for v in args.versions + ([args.latest] if args.latest else [])):
        parser.error("Expected stable versions")
    if args.latest:
        publish(args.directory, args.latest)
    elif len(args.versions) < 2:
        parser.error("Supply at least two stable versions")
    else:
        build(args.directory.resolve(), args.versions, args.solver.resolve())
