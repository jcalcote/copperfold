#!/usr/bin/env python3
"""Run offline preview controls. Pass --solver DIR to test a native batch build."""
import argparse
import hashlib
import json
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import textwrap
import tomllib
import unittest
from unittest.mock import patch

from package_preview import ROOT, stage_documents, validate_solver, write_notices
from smoke_package import verify, verify_documents, verify_guide_links, verify_notices


class Preview(unittest.TestCase):
    def test_update_signing_boundary(self):
        from sign_update import sign
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            for bad in ("0.14.0-rc1-x86_64-unknown-linux-gnu.tar.gz",
                        "0.14.0-x86_64-unknown-linux-gnu.zip",
                        "0.14.0-x86_64-pc-windows-gnu.zip",
                        "0.14.0-x86_64-apple-darwin.tar.gz"):
                with self.subTest(name=bad), self.assertRaisesRegex(ValueError, "stable native"):
                    sign(directory / ("copperfold-" + bad), directory, directory, directory)
            with self.assertRaisesRegex(ValueError, "outside this repository"):
                sign(directory / "copperfold-0.14.0-x86_64-pc-windows-msvc.zip",
                     ROOT / "never-use", directory, directory)

    def test_offline_guide(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "layers.png").touch()
            (folder / "Copperfold for Altium users.md").touch()
            verify_guide_links(folder, "[Guide](Copperfold%20for%20Altium%20users.md#open)")
            with self.assertRaisesRegex(ValueError, "Missing offline"):
                verify_guide_links(folder, "[Path](%2e%2e/file)")
            guide = "![Layers](layers.png) [Help](https://example.org) [Layers](layers.md#colors)"
            with self.assertRaisesRegex(ValueError, "layers.md"):
                verify_guide_links(folder, guide)
            (folder / "layers.md").touch()
            verify_guide_links(folder, guide)
            with self.assertRaisesRegex(ValueError, "https"):
                verify_guide_links(folder, "![Layers](https://example.org/layers.png)")
            (folder / "layers.png").unlink()
            with self.assertRaisesRegex(ValueError, "layers.png"):
                verify_guide_links(folder, guide)

    def test_preview_identity(self):
        version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
        guide = (ROOT / "docs/for-altium-users.md").read_text(encoding="utf-8")
        filters = (ROOT / "docs/filter-expressions.md").read_text(encoding="utf-8")
        self.assertIn(f"This guide describes the {version} developer preview.", guide)
        self.assertIn(f"Copperfold {version} developer preview", filters)
        self.assertEqual(re.findall(r"https?://(?:www\.)?altium\.com/[^)\s]+", guide),
                         ["https://www.altium.com/documentation/altium-designer"])

    def test_staged_guide(self):
        version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            stage_documents(folder, version)
            verify_documents(folder, version)
            template = folder / "examples/assembly-bom.json"
            self.assertEqual(template.read_bytes(), (ROOT / "docs/examples/assembly-bom.json").read_bytes())
            template.unlink()
            with self.assertRaisesRegex(ValueError, "Missing offline guide target: examples/assembly-bom"):
                verify_documents(folder, version)

    def test_packaged_documents(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            guide = folder / "Copperfold for Altium users.md"
            filters = folder / "filter-expressions.md"
            notes = folder / "Release notes.md"
            guide_text = ("[Docs](https://www.altium.com/documentation/altium-designer)\n"
                          "## Find similar objects and reuse filters\n"
                          "[Fields](filter-expressions.md)")
            guide.write_text(guide_text, encoding="utf-8")
            version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
            shutil.copyfile(ROOT / f"docs/releases/{version}.md", notes)
            with self.assertRaisesRegex(ValueError, "filter-expressions.md"):
                verify_documents(folder, version)
            filters.write_text("[Guide](Copperfold%20for%20Altium%20users.md#obsolete)", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "return link"):
                verify_documents(folder, version)
            filters.write_text("[Guide](Copperfold%20for%20Altium%20users.md#find-similar-objects-and-reuse-filters)",
                               encoding="utf-8")
            verify_documents(folder, version)
            with self.assertRaisesRegex(ValueError, "release notes version"):
                verify_documents(folder, version + "-mismatch")
            guide.write_text(guide_text.replace("(filter-", "(https://example.org/filter-"), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "relative filter-expressions.md"):
                verify_documents(folder, version)

    def test_vendored_notices(self):
        vendor = ROOT / "vendor/egui-winit"
        crate = dict(id="patch", name="egui-winit", version="0.37.0", source=None,
                     manifest_path=str(vendor / "Cargo.toml"), license="MIT OR Apache-2.0",
                     license_file=None, repository=None, authors=[])
        app = crate | dict(id="app", name="copperfold")
        metadata = dict(workspace_members=["app"], packages=[app, crate])
        tree = "copperfold v0.37.0\negui-winit v0.37.0 (vendor/egui-winit)"
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "notices"
            with patch("package_preview.output", side_effect=[json.dumps(metadata), tree]):
                write_notices(path, "x86_64-unknown-linux-gnu")
            notices = path.read_text(encoding="utf-8")
        self.assertNotIn("\n copperfold ", notices)
        verify_notices(notices)
        for name in ("COPPERFOLD.md", "LICENSE-APACHE", "LICENSE-MIT"):
            text = (vendor / name).read_text(encoding="utf-8")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, name):
                verify_notices(notices.replace(text, ""))

    def test_download(self):
        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / "preview.zip"
            contents = b"sample archive"
            digest = hashlib.sha256(contents).hexdigest()
            sidecar = archive.with_suffix(".zip.sha256")
            for data, name in [(contents[:-1], archive.name), (contents, "other.zip")]:
                archive.write_bytes(data)
                sidecar.write_text(f"{digest}  {name}\n")
                with self.assertRaisesRegex(ValueError, "checksum"), patch("shutil.unpack_archive") as unpack:
                    verify(archive)
                unpack.assert_not_called()

    def test_announcement(self):
        workflow = (ROOT / ".github/workflows/announce.yml").read_text()
        self.assertRegex(workflow, r"send:\n +description: .*\n +type: boolean\n +default: false")
        self.assertIn("if: github.ref == 'refs/heads/main' && github.repository == 'jcalcote/copperfold'", workflow)
        preview, send = workflow.split("      - name: Send once")
        self.assertIn("\n        if: inputs.send\n", send)
        self.assertNotIn("WEBHOOK", preview)
        # Run only the preview body. Substitute a local release record for gh.
        body = textwrap.dedent(preview.split("        run: |\n")[1])
        tag = "v0.2.0"
        url = f"https://github.com/jcalcote/copperfold/releases/tag/{tag}"
        release = dict(draft=False, published_at="2026-12-14", tag_name=tag, html_url=url)
        cases = [
            ({"draft": True}, "draft"), ({"published_at": None}, "unpublished"),
            ({"tag_name": "v0.1.0"}, "other tag"), ({"html_url": url + "1"}, "wrong URL"),
            ({}, " "), ({}, "a" * 1501), ({}, "Highlights @everyone"),
        ]
        for changes, summary in cases:
            with self.subTest(changes=changes, summary=summary[:20]), tempfile.TemporaryDirectory() as tmp:
                folder = Path(tmp)
                (folder / "python3").symlink_to(sys.executable)
                env = dict(PATH=tmp, GITHUB_REPOSITORY="jcalcote/copperfold", TAG=tag,
                           SUMMARY=summary, RECORD=json.dumps(release | changes))
                stub = 'gh() { printf "%s" "$RECORD"; }\n'
                result = subprocess.run(["/bin/bash", "-c", stub + body], cwd=tmp, env=env,
                                        capture_output=True, text=True, timeout=10)
                path = folder / "message.json"
                if summary != "Highlights @everyone":
                    self.assertNotEqual(result.returncode, 0)
                    self.assertFalse(path.exists())
                    continue
                self.assertEqual(result.returncode, 0, result.stderr)
                message = json.loads(path.read_text())
                self.assertEqual(message["allowed_mentions"], {"parse": []})
                self.assertEqual(message["content"], f"**Copperfold {tag} is available**\n\n"
                                 f"{summary}\n\nRelease notes and downloads: <{url}>")
                self.assertEqual(result.stdout.strip(), message["content"])

    def test_wrong_channel(self):
        workflow = (ROOT / ".github/workflows/announce.yml").read_text()
        send = workflow.split("      - name: Send once")[1]
        body = textwrap.dedent(send.split("python3 - <<'PY'\n")[1].split("\n          PY")[0])
        # Responses are local. Neither case has a message to deliver.
        stub = """
import http.client
from unittest.mock import patch
connection = patch("http.client.HTTPSConnection").start().return_value
metadata = connection.getresponse.return_value
metadata.status = 200
metadata.read.return_value = b'{"channel_id":"other"}'
"""
        for url, reason in [
            ("https://example.invalid/api/webhooks/1/example", "Check the Discord webhook"),
            ("https://discord.com/api/webhooks/1/example", "does not resolve"),
        ]:
            with self.subTest(reason=reason), tempfile.TemporaryDirectory() as tmp:
                result = subprocess.run([sys.executable, "-c", stub + body],
                                        cwd=tmp, env={"WEBHOOK": url}, timeout=10,
                                        capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(reason, result.stderr)


class Solver(unittest.TestCase):
    def test_solver(self):
        platform = {"linux": "linux", "darwin": "macos", "win32": "windows"}[sys.platform]
        names = validate_solver(self.source, platform, True)
        self.assertEqual(set(names[1:]), {"ngspice_47+ds.orig.tar.gz", "COPYING",
                                         "README.txt", "build_ngspice.sh"})
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for name in names:
                shutil.copy(self.source / name, folder)
            binary = folder / names[0]
            digest = hashlib.sha256(binary.read_bytes()).hexdigest()
            validate_solver(folder, platform, True, digest)
            with self.assertRaisesRegex(ValueError, "executable digest"):
                validate_solver(folder, platform, True, "0" * 64)
            # Exercise cross-packaging with trusted native bytes, without running them.
            with patch("subprocess.run") as run:
                validate_solver(folder, platform, False, digest)
                with self.assertRaisesRegex(ValueError, "requires --solver-sha256"):
                    validate_solver(folder, platform, False)
                with self.assertRaisesRegex(ValueError, "executable digest"):
                    validate_solver(folder, platform, False, "0" * 64)
                run.assert_not_called()
            for name in names:
                path = folder / name
                for data in [b'#!/bin/sh\necho "ngspice-47 fake"\n', b"", None]:
                    with self.subTest(name=name, data=data), self.assertRaises(ValueError):
                        if data is None:
                            path.unlink()
                        else:
                            path.write_bytes(data)
                        validate_solver(folder, platform, True)
                shutil.copy(self.source / name, path)
            for data in [b"M", b"MZ" + bytes(100)]:
                (folder / "ngspice.exe").write_bytes(data)
                with self.assertRaisesRegex(ValueError, "Invalid windows executable format"):
                    validate_solver(folder, "windows", False, hashlib.sha256(data).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--solver", type=Path)
    args = parser.parse_args()
    Solver.source = args.solver
    unittest.main(argv=[sys.argv[0], "Solver" if args.solver else "Preview"], verbosity=2)
