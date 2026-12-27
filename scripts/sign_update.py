#!/usr/bin/env python3
"""Provision public Ed25519 trust or sign one owner-verified, final CI archive."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import tempfile
import subprocess
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TRUST = ROOT / "apps/copperfold/update-key.hex"
TARGETS = {"x86_64-pc-windows-msvc": ".zip", "aarch64-apple-darwin": ".tar.gz",
           "x86_64-unknown-linux-gnu": ".tar.gz"}


def public_key(pem):
    data = subprocess.check_output(["openssl", "pkey", "-pubin", "-in", pem,
                                    "-outform", "DER"])
    if len(data) != 44 or data[:12].hex() != "302a300506032b6570032100":
        raise ValueError("Expected an Ed25519 public key")
    return data[12:].hex()


def sign(archive, private, public, trust):
    match = re.fullmatch(r"copperfold-((?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*))-([\w-]+)(\..+)",
                         archive.name, re.ASCII)
    if not match or TARGETS.get(match[2]) != match[3]:
        raise ValueError("Expected one stable native Copperfold archive")
    if private.resolve().is_relative_to(ROOT):
        raise ValueError("Keep private signing material outside this repository")
    if public_key(public) != trust.read_text().strip():
        raise ValueError("Public key differs from the build trust anchor")
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    if archive.with_name(archive.name + ".sha256").read_text().strip() != f"{digest}  {archive.name}":
        raise ValueError("CI digest mismatch")
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as package:
            build = package.read("BUILD.txt")
    else:
        with tarfile.open(archive, "r:gz") as package:
            build = package.extractfile("BUILD.txt").read()
    expected = public_key(public) if trust == TRUST else "disposable-fixture"
    lines = build.decode("utf-8").splitlines()
    if lines[:2] != [f"Copperfold {match[1]}", f"Target {match[2]}"] or lines[-1] != f"Update trust {expected}":
        raise ValueError("Wrong build, platform or signing profile")
    manifest = archive.with_name(archive.name + ".json")
    signature = archive.with_name(manifest.name + ".sig")
    data = dict(project="jcalcote/copperfold", version=match[1], target=match[2],
                package=archive.name, size=archive.stat().st_size, sha256=digest)
    with manifest.open("xb") as f:
        f.write(json.dumps(data, sort_keys=True, separators=(",", ":")).encode())
    try:
        signed = subprocess.check_output(["openssl", "pkeyutl", "-sign", "-rawin",
                                          "-inkey", private, "-in", manifest])
        with tempfile.TemporaryDirectory() as tmp:
            check = Path(tmp) / "signature"
            check.write_bytes(signed)
            subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey", public,
                            "-in", manifest, "-sigfile", check], check=True)
        with signature.open("xb") as f:
            f.write(signed)
    except BaseException:
        manifest.unlink()
        raise
    return archive, manifest, signature


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True, dest="command")
    commands.add_parser("provision").add_argument("public", type=Path)
    owner = commands.add_parser("sign")
    for arg in ("archive", "private", "public"):
        owner.add_argument(arg, type=Path)
    args = parser.parse_args()
    if args.command == "provision":
        TRUST.write_text(public_key(args.public) + "\n", encoding="ascii")
    else:
        sign(args.archive, args.private, args.public, TRUST)
