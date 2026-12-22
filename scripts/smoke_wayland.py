#!/usr/bin/env python3
"""Run the desktop ownership smoke test on an isolated native Wayland display."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def main():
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
                        sys.executable, __file__, "--session"],
                       env=env, check=True)


def smoke():
    root = Path(os.environ["XDG_RUNTIME_DIR"])
    env = os.environ.copy()
    socket = "wayland-test"
    with (root / "kwin.log").open("w+") as log:
        compositor = subprocess.Popen(
            ["kwin_wayland", "--virtual", "--width", "1600", "--height", "1000",
             "--socket", socket],
            env=env, stdout=log, stderr=log)
        try:
            deadline = time.monotonic() + 10
            while not (root / socket).is_socket():
                if compositor.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("KWin did not create the Wayland socket")
                time.sleep(0.05)
            env["WAYLAND_DISPLAY"] = socket
            subprocess.run([sys.executable, Path(__file__).with_name("smoke_desktop.py")],
                           env=env, check=True)
            if compositor.poll() is not None:
                raise RuntimeError("KWin exited during desktop acceptance")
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
    if sys.argv[1:] == ["--session"]:
        smoke()
    else:
        main()
