#!/usr/bin/env python3
"""Run the desktop ownership smoke test on an isolated native Wayland display."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def main(backend):
    with tempfile.TemporaryDirectory(prefix="cf-wayland-") as directory:
        root = Path(directory)
        env = os.environ.copy()
        for key in ("DISPLAY", "WAYLAND_SOCKET", "WAYLAND_DISPLAY", "WINIT_UNIX_BACKEND"):
            env.pop(key, None)
        env.update(HOME=directory, XDG_RUNTIME_DIR=directory, XDG_SESSION_TYPE="wayland",
                   XDG_CONFIG_HOME=str(root / "config"), XDG_DATA_HOME=str(root / "data"),
                   XDG_CACHE_HOME=str(root / "cache"))
        # KWin needs a private bus. No service directories: activating desktop
        # portals before the virtual display exists can crash the helpers.
        config = root / "session.conf"
        config.write_text("""<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>""", encoding="utf-8")
        subprocess.run(["dbus-run-session", f"--config-file={config}", "--",
                        sys.executable, __file__, "--session", "--backend", backend],
                       env=env, check=True)


def smoke(backend):
    root = Path(os.environ["XDG_RUNTIME_DIR"])
    env = os.environ.copy()
    socket = "wayland-test"
    if backend == "weston":
        command = ["weston", "--backend=headless-backend.so", "--shell=kiosk-shell.so",
                   "--no-config", "--renderer=pixman", "--idle-time=0", "--socket=" + socket]
    else:
        command = ["kwin_wayland", "--virtual", "--width", "1600", "--height", "1000",
                   "--socket", socket]
    with (root / "compositor.log").open("w+") as log:
        compositor = subprocess.Popen(command, env=env, stdout=log, stderr=log)
        try:
            deadline = time.monotonic() + 10
            while not (root / socket).is_socket():
                if compositor.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError(f"{backend} did not create the Wayland socket")
                time.sleep(0.05)
            env["WAYLAND_DISPLAY"] = socket
            if backend == "weston":
                # Headless Weston 15 + Mesa FIFO can stop delivering frame
                # callbacks during handoff. Limit this override to the test client.
                env["MESA_VK_WSI_PRESENT_MODE"] = "mailbox"
                print("Headless Weston with Mesa mailbox presentation", flush=True)
            subprocess.run([sys.executable, Path(__file__).with_name("smoke_desktop.py")],
                           env=env, check=True)
            if compositor.poll() is not None:
                raise RuntimeError(f"{backend} exited during desktop acceptance")
        except Exception:
            log.seek(0)
            print(log.read(), file=sys.stderr)
            raise
        finally:
            if compositor.poll() is None:
                compositor.terminate()
                try:
                    compositor.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    compositor.kill()
                    compositor.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("kwin", "weston"), default="kwin")
    parser.add_argument("--session", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.session:
        smoke(args.backend)
    else:
        main(args.backend)
