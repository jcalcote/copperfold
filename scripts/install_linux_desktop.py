"""Register a local Copperfold build with the current user's Linux desktop."""

import argparse
import os
from pathlib import Path
import shutil


def desktop_exec(binary):
    # Escape the quoted argument first, then escape the Desktop Entry string value.
    path = str(binary)
    if "=" in path or any(ord(char) < 32 for char in path):
        raise ValueError("desktop launcher paths cannot contain '=' or control characters")
    quoted = "".join("\\" + char if char in '\\"$`' else char for char in path)
    return '"' + quoted.replace("\\", "\\\\").replace("%", "%%") + '"'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="path to the built copperfold executable")
    args = parser.parse_args()
    binary = args.binary.resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        parser.error(f"expected an executable file at {binary}")
    try:
        command = desktop_exec(binary)
    except ValueError as error:
        parser.error(str(error))

    assets = Path(__file__).resolve().parents[1] / "apps/copperfold/assets"
    data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
    for source in sorted((assets / "icons").glob("copperfold-*.png")):
        size = source.stem.split("-")[-1]
        folder = data / "icons/hicolor" / f"{size}x{size}" / "apps"
        folder.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, folder / "copperfold.png")
    scalable = data / "icons/hicolor/scalable/apps"
    scalable.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(assets / "icons/copperfold.svg", scalable / "copperfold.svg")
    # The icon theme specification uses the top-level directory mtime for refresh.
    os.utime(data / "icons/hicolor")

    template = assets / "linux/Copperfold.desktop"
    entry = data / "applications" / template.name
    entry.parent.mkdir(parents=True, exist_ok=True)
    entry.write_text(template.read_text().replace("Exec=copperfold ", f"Exec={command} "))
    print(f"Registered {entry} for {binary}")


if __name__ == "__main__":
    main()
