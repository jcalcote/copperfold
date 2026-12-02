#!/usr/bin/env python3
"""Small Linux/X11 smoke-driver for the disposable desktop journey.

Coordinates are absolute X11 root coordinates. The script intentionally has no
project-file access; it only sends real pointer and keyboard input to an X11
window selected by the caller.
"""

import argparse
import ctypes
import os
import time


def main() -> None:
    if os.environ.get("DISPLAY") != ":99":
        raise SystemExit("This test driver is restricted to the isolated Xvfb :99 display")
    parser = argparse.ArgumentParser()
    subcommands = parser.add_subparsers(dest="action", required=True)
    for name in ("move", "click", "double", "right", "drag", "scroll"):
        command = subcommands.add_parser(name)
        command.add_argument("x", type=int)
        command.add_argument("y", type=int)
        if name == "drag":
            command.add_argument("end_x", type=int)
            command.add_argument("end_y", type=int)
        if name == "scroll":
            command.add_argument("steps", type=int)
    key = subcommands.add_parser("key")
    key.add_argument("name")
    args = parser.parse_args()

    x11 = ctypes.CDLL("libX11.so.6")
    xtest = ctypes.CDLL("libXtst.so.6")
    x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
    x11.XFlush.argtypes = [ctypes.c_void_p]
    x11.XStringToKeysym.argtypes = [ctypes.c_char_p]
    x11.XStringToKeysym.restype = ctypes.c_ulong
    x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
    x11.XKeysymToKeycode.restype = ctypes.c_uint
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    x11.XQueryTree.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
        ctypes.POINTER(ctypes.c_uint),
    ]
    x11.XSetInputFocus.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.c_int,
        ctypes.c_ulong,
    ]
    x11.XFree.argtypes = [ctypes.c_void_p]
    xtest.XTestFakeMotionEvent.argtypes = [
        ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong
    ]
    xtest.XTestFakeButtonEvent.argtypes = [
        ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong
    ]
    xtest.XTestFakeKeyEvent.argtypes = [
        ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong
    ]
    display = x11.XOpenDisplay(None)
    if not display:
        raise SystemExit("Cannot connect to X11 display")

    def flush() -> None:
        x11.XFlush(display)
        time.sleep(0.07)

    def move(x: int, y: int) -> None:
        xtest.XTestFakeMotionEvent(display, -1, x, y, 0)
        flush()

    def button(code: int, pressed: bool) -> None:
        xtest.XTestFakeButtonEvent(display, code, int(pressed), 0)
        flush()

    if args.action == "key":
        root = x11.XDefaultRootWindow(display)
        root_return = ctypes.c_ulong()
        parent_return = ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        count = ctypes.c_uint()
        if x11.XQueryTree(
            display,
            root,
            ctypes.byref(root_return),
            ctypes.byref(parent_return),
            ctypes.byref(children),
            ctypes.byref(count),
        ) and count.value:
            x11.XSetInputFocus(display, children[count.value - 1], 2, 0)
            x11.XFree(children)
            flush()
        parts = args.name.split("+")
        codes = []
        for part in parts:
            symbol = x11.XStringToKeysym(part.encode())
            code = x11.XKeysymToKeycode(display, symbol)
            if not code:
                raise SystemExit(f"Unknown key: {part}")
            codes.append(code)
        for code in codes:
            xtest.XTestFakeKeyEvent(display, code, 1, 0)
            flush()
        for code in reversed(codes):
            xtest.XTestFakeKeyEvent(display, code, 0, 0)
            flush()
    else:
        move(args.x, args.y)
        if args.action in ("click", "double", "right"):
            code = 3 if args.action == "right" else 1
            repeats = 2 if args.action == "double" else 1
            for _ in range(repeats):
                button(code, True)
                button(code, False)
        elif args.action == "drag":
            button(1, True)
            for step in range(1, 11):
                x = args.x + (args.end_x - args.x) * step // 10
                y = args.y + (args.end_y - args.y) * step // 10
                move(x, y)
            button(1, False)
        elif args.action == "scroll":
            code = 4 if args.steps > 0 else 5
            for _ in range(abs(args.steps)):
                button(code, True)
                button(code, False)
    x11.XCloseDisplay(display)


if __name__ == "__main__":
    main()
