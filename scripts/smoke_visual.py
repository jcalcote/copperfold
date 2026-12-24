"""Opt-in V8 desktop replay. Run python3 scripts/smoke_visual.py after cargo build."""
import ctypes as c
import hashlib
import json
import multiprocessing
import os
from contextlib import contextmanager
from pathlib import Path
import select
import shutil
import signal
import socket
import struct
import subprocess
import tempfile
import time

from PIL import Image, ImageGrab, ImageChops

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / 'target/debug/copperfold'
SOURCE = ROOT / 'fixtures/power_io_hierarchical'
SIZE = (1280, 800)


def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def local_only():
    # Single-threaded launcher. Allow only Unix-domain sockets in children.
    lib = c.CDLL('libseccomp.so.2')
    lib.seccomp_init.restype = c.c_void_p
    ctx = c.c_void_p(lib.seccomp_init(0x7fff0000))  # SCMP_ACT_ALLOW
    require(ctx, 'seccomp_init')
    class Comparison(c.Structure):
        _fields_ = [('arg', c.c_uint), ('op', c.c_int), ('a', c.c_uint64), ('b', c.c_uint64)]
    domain = Comparison(0, 1, socket.AF_UNIX, 0)  # SCMP_CMP_NE
    number = lib.seccomp_syscall_resolve_name(b'socket')
    require(number >= 0 and lib.seccomp_rule_add_array(
        ctx, 0x50001, number, 1, c.byref(domain)) == 0, 'seccomp socket rule')
    require(lib.seccomp_load(ctx) == 0, 'seccomp_load')


@contextmanager
def child(cmd, home, env, log, **kwargs):
    proc = subprocess.Popen(cmd, cwd=home, env=env, start_new_session=True,
                            stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                            preexec_fn=local_only, **kwargs)
    try:
        yield proc
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=4)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()


@contextmanager
def screen(home, env, log):
    auth = home / 'authority'
    auth.write_bytes(b'\xff\xff\0\0\0\0\0\x12MIT-MAGIC-COOKIE-1\0\x10' + os.urandom(16))
    env['XAUTHORITY'] = str(auth)
    xvfb = shutil.which('Xvfb')
    require(xvfb, 'Xvfb missing from PATH')
    read, write = os.pipe()
    with os.fdopen(read, 'rb') as ready, os.fdopen(write, 'wb') as writer, child(
        [str(Path(xvfb).absolute()), '-displayfd', str(write), '-screen', '0', '1280x800x24',
         '-nolisten', 'tcp', '-noreset', '-auth', str(auth)],
        home, env, log, pass_fds=(write,)
    ) as server:
        writer.close()
        require(select.select([ready], [], [], 10)[0], 'Xvfb timeout')
        value = os.read(read, 32)
        require(value.endswith(b'\n') and value[:-1].isdigit(), 'Xvfb startup failed')
        display = ':' + str(int(value))
        endpoint = '/tmp/.X11-unix/X' + display[1:]
        for address in ('\0' + endpoint, endpoint):
            with socket.socket(socket.AF_UNIX) as peer:
                peer.settimeout(2)
                peer.connect(address)
                verify_peer(peer, server.pid)
        require(server.poll() is None, 'Xvfb exited')
        env['DISPLAY'] = display
        yield server


def verify_peer(peer, server_pid):
    pid, uid, _ = struct.unpack('3i', peer.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
    require(pid == server_pid and uid == os.getuid(), 'unexpected X server')


def drive(server_pid, app_pid, env, out, action):
    # Xlib can exit the process on connection failure. The supervisor owns
    # both children and all cleanup, including the overall replay timeout.
    os.environ.clear()
    os.environ.update(env)
    local_only()
    x = c.CDLL('libX11.so.6')
    x.XOpenDisplay.restype = c.c_void_p
    d = c.c_void_p(x.XOpenDisplay(env['DISPLAY'].encode()))
    require(d, 'XOpenDisplay failed')
    with socket.fromfd(x.XConnectionNumber(d), socket.AF_UNIX, socket.SOCK_STREAM) as peer:
        verify_peer(peer, server_pid)
    ui = Desktop(x, d, env['DISPLAY'], out, [os.pidfd_open(p) for p in (server_pid, app_pid)])
    try:
        ui.resize(SIZE)
        action(ui)
        ui.live()
    except Exception as error:
        (out/'error.txt').write_text(f'{type(error).__name__}: {error}')
        raise SystemExit(1) from error
    finally:
        x.XCloseDisplay(d)


class Attributes(c.Structure):
    # XWindowAttributes through map_state, with space for unused tail fields.
    _fields_ = [(n, c.c_int) for n in ('x', 'y', 'width', 'height', 'border', 'depth')] + [
        ('visual', c.c_void_p), ('root', c.c_ulong), ('flags', c.c_int * 4),
        ('planes', c.c_ulong), ('pixel', c.c_ulong), ('save', c.c_int),
        ('colormap', c.c_ulong), ('installed', c.c_int), ('map_state', c.c_int),
        ('tail', c.c_byte * 128)]


class Desktop:
    def __init__(self, x, d, display, out, processes):
        self.x, self.d, self.display = x, d, display
        self.out, self.processes = out, processes
        self.test = c.CDLL('libXtst.so.6')

    def live(self):
        require(not select.select(self.processes, [], [], 0)[0], 'Xvfb or desktop exited')

    def resize(self, size):
        self.size = size
        for _ in range(100):
            self.live()
            root, parent, children, count = c.c_ulong(), c.c_ulong(), c.POINTER(c.c_ulong)(), c.c_uint()
            self.x.XQueryTree(self.d, self.x.XDefaultRootWindow(self.d), c.byref(root),
                              c.byref(parent), c.byref(children), c.byref(count))
            for i in range(count.value):
                attrs = Attributes()
                self.x.XGetWindowAttributes(self.d, children[i], c.byref(attrs))
                if attrs.width > 400 and attrs.map_state == 2:  # IsViewable
                    window = children[i]
                    self.x.XFree(children)
                    self.x.XMoveResizeWindow(self.d, window, 0, 0, *size)
                    self.x.XGetWindowAttributes(self.d, window, c.byref(attrs))
                    require((attrs.width, attrs.height) == size, f'resize to {size} failed')
                    self.x.XSetInputFocus(self.d, window, 2, 0)
                    self.x.XSync(self.d, 0)
                    time.sleep(.6)
                    return
            self.x.XFree(children)
            time.sleep(.1)
        raise RuntimeError('missing desktop window')

    def event(self, kind, *args):
        self.live()
        require(getattr(self.test, 'XTestFake' + kind + 'Event')(self.d, *args, 0), kind)
        self.x.XSync(self.d, 0)
        time.sleep(.1)

    def move(self, x, y):
        self.event('Motion', -1, x, y)

    def click(self, x, y, times=1):
        self.move(x, y)
        for _ in range(times):
            self.event('Button', 1, 1)
            self.event('Button', 1, 0)

    def escape(self):
        code = self.x.XKeysymToKeycode(self.d, 0xff1b) & 255
        for pressed in (1, 0):
            self.event('Key', code, pressed)

    def grab(self, name):
        time.sleep(.45)
        self.live()
        im = ImageGrab.grab(xdisplay=self.display).crop((0, 0, *self.size))
        im.save(self.out / (name + '.png'))
        return im


def bright(im, box, minimum, label):
    hist = im.crop(box).convert('L').histogram()
    require(sum(hist[:110]) >= minimum, f'{label} {box}: missing dark background')
    n = sum(hist[145:])
    require(n >= minimum, f'{label} {box}: {n} light pixels, need {minimum}')


def blue(im, box, minimum, label):
    r, _, b = im.crop(box).split()
    n = sum(ImageChops.subtract(b, r).histogram()[50:])
    require(n >= minimum, f'{label} {box}: {n} blue pixels, need {minimum}')


def changed(a, b, box):
    return sum(ImageChops.difference(a.crop(box), b.crop(box)).convert('L').histogram()[10:])


def commands(im):
    bright(im, (276, 63, 368, 82), 95, 'New Project')
    bright(im, (375, 63, 470, 82), 95, 'Open Project')


def welcome(ui):
    start = ui.grab('welcome')
    commands(start)
    ui.click(312, 73)
    dialog = ui.grab('create')
    bright(dialog, (180, 205, 350, 236), 150, 'local location')
    blue(dialog, (394, 225, 685, 248), 4000, 'empty template')
    bright(dialog, (715, 244, 1050, 306), 350, 'folder and path')
    bright(dialog, (942, 630, 1020, 654), 60, 'Create')
    bright(dialog, (1030, 630, 1108, 654), 60, 'Cancel')
    ui.resize((740, 540))
    narrow = ui.grab('create-narrow')
    bright(narrow, (34, 90, 158, 121), 150, 'stacked local location')
    blue(narrow, (46, 177, 703, 198), 9000, 'stacked template')
    bright(narrow, (32, 295, 670, 345), 300, 'stacked folder')
    bright(narrow, (550, 484, 630, 509), 60, 'narrow Create')
    bright(narrow, (640, 484, 718, 509), 60, 'narrow Cancel')
    ui.click(677, 497)
    closed = ui.grab('welcome-return')
    commands(closed)
    require(changed(start, closed, (0, 0, 530, 540)) < 100, 'Create still visible')


PAPER = (380, 141, 1090, 650)
TABS = (239, 56, 525, 79)


def graph(im, visible, box=(560, 496, 832, 626)):
    # Empty patch away from circuit symbols. Count long, regularly spaced lines.
    patch = im.crop(box).convert('L')
    for direction in ('columns', 'rows'):
        lines = []
        for x in range(patch.width):
            strip = patch.crop((x, 0, x+1, patch.height))
            if sum(strip.histogram()[214:245]) > patch.height * .85:
                lines.append(x)
        periods = sum(14 <= b-a <= 17 for a, b in zip(lines, lines[1:]))
        require(periods >= 6 if visible else not lines, f'grid {direction} visible={visible}: {lines}')
        patch = patch.transpose(Image.Transpose.TRANSPOSE)


def marker(im, dirty):
    # Asterisk rises above the lower-case filename.
    count = sum(im.crop((261, 60, 269, 63)).convert('L').histogram()[115:])
    require((count >= 4) == dirty, f'unsaved marker dirty={dirty}: {count} pixels')


def editing(ui):
    start = ui.grab('projects')
    blue(start, (50, 176, 221, 192), 1400, 'selected root sheet')
    bright(start, (65, 195, 150, 211), 135, 'IO row')
    bright(start, (60, 257, 208, 391), 550, 'output and library rows')
    bright(start, (570, 86, 680, 112), 120, 'editor tools left')
    bright(start, (775, 86, 910, 112), 120, 'editor tools right')
    blue(start, (261, 59, 374, 75), 150, 'active main tab')
    graph(start, True)
    marker(start, False)
    ui.click(330, 34)  # View > Grids > Visible Grid
    ui.move(473, 367)
    time.sleep(.4)
    ui.click(548, 485)
    dirty = ui.grab('dirty')
    marker(dirty, True)
    graph(dirty, False)
    require(changed(start, dirty, PAPER) > 30000, 'unchanged canvas after grid toggle')
    ui.click(102, 202, 2)
    sibling = ui.grab('sibling')
    blue(sibling, (65, 195, 219, 210), 1250, 'selected sibling')
    blue(sibling, (428, 59, 492, 75), 90, 'active IO tab')
    marker(sibling, True)
    require(changed(dirty, sibling, PAPER) > 30000, 'stale dirty canvas after opening IO')
    graph(sibling, True, (560, 200, 832, 330))
    require(changed(start, sibling, PAPER) > 20000, 'same sheet after opening IO')
    ui.move(284, 66)
    ui.event('Button', 1, 1)
    ui.move(410, 100)
    ui.move(735, 396)
    held = ui.grab('held')
    for x, y in [(705, 412), (773, 412), (739, 378), (739, 446)]:
        box = (x-12, y-12, x+12, y+12)
        require(sum(held.crop(box).convert('L').histogram()[:80]) > 350,
                f'missing guide at {box}')
        bright(held, box, 20, 'direction arrow')
    blue(held, (727, 400, 751, 424), 360, 'guide center')
    bright(held, (727, 400, 751, 424), 50, 'center icon')
    for x in (390, 910):
        box = (x, 155, x+150, 510)
        require(changed(sibling, held, box) > 48000, f'missing projection {box}')
        red, _, cyan = held.crop(box).split()
        require(sum(ImageChops.subtract(cyan, red).histogram()[20:]) > 45000,
                f'missing blue tint {box}')
    ui.escape()
    ui.event('Button', 1, 0)
    cancel = ui.grab('drag-cancel')
    for box in (TABS, PAPER):
        require(changed(sibling, cancel, box) < 50, f'Escape did not restore {box}')
    ui.click(289, 65)
    back = ui.grab('return-dirty')
    marker(back, True)
    require(changed(dirty, back, PAPER) < 50, 'dirty sheet not restored')
    ui.click(115, 11)  # Quick Access Undo
    undo = ui.grab('undo')
    graph(undo, True)
    marker(undo, False)
    require(changed(start, undo, PAPER) < 50, 'Undo did not restore drawing')
    return undo


def panel(im, name):
    blue(im, (976, 54, 1238, 76), 3300, name + ' header')
    if name == 'properties':
        blue(im, (1050, 229, 1235, 273), 780, 'format settings')
        bright(im, (979, 340, 1135, 535), 850, 'zones and margins')
    elif name == 'components':
        bright(im, (977, 80, 1165, 98), 110, 'component search')
        bright(im, (1060, 207, 1165, 370), 545, 'component cards')
        bright(im, (977, 395, 1060, 560), 560, 'project components')
        bright(im, (978, 570, 1080, 664), 320, 'lower project component rows')
    elif name == 'offline':
        bright(im, (1072, 108, 1139, 125), 85, 'offline provider suffix')
        bright(im, (998, 128, 1181, 145), 180, 'local part number field')
        bright(im, (1046, 148, 1155, 166), 180, 'Exact part number')
        bright(im, (979, 167, 1032, 186), 65, 'Filters')
        bright(im, (980, 240, 1185, 269), 140, 'offline coverage disclaimer')
        require(sum(im.crop((980, 277, 1230, 610)).convert('L').histogram()[120:]) < 50,
                'expected initial empty offline panel')
    else:
        bright(im, (995, 80, 1160, 98), 120, 'Acquired simulation models')
        bright(im, (978, 108, 1162, 125), 110, 'provider')
        bright(im, (1172, 108, 1215, 125), 35, 'Clear')
        bright(im, (977, 128, 1165, 145), 120, 'manufacturer search field')
        bright(im, (977, 148, 1025, 167), 35, 'Search')
        bright(im, (995, 162, 1135, 185), 100, 'Has Simulation')
        bright(im, (980, 206, 1185, 239), 140, 'supplier coverage disclaimer')
        require(sum(im.crop((980, 245, 1230, 610)).convert('L').histogram()[120:]) < 50,
                'expected initial empty manufacturer panel')


def project(ui):
    undo = editing(ui)
    ui.click(1202, 12)
    prefs = ui.grab('preferences')
    require(changed(undo, prefs, PAPER) > 300000, 'missing Preferences overlay')
    blue(prefs, (219, 165, 426, 182), 2600, 'General selection')
    bright(prefs, (218, 187, 381, 412), 1200, 'category tree')
    bright(prefs, (450, 180, 677, 299), 650, 'General page controls')
    ui.click(962, 694)
    closed = ui.grab('preferences-cancel')
    require(changed(undo, closed, (199, 46, 1100, 739)) < 100, 'Preferences did not close')
    ui.click(1260, 81)
    panel(ui.grab('properties'), 'properties')
    ui.click(1262, 143)
    panel(ui.grab('components'), 'components')
    ui.click(1249, 787)
    ui.click(1188, 664)
    panel(ui.grab('manufacturer'), 'manufacturer')
    ui.click(1150, 115)
    ui.click(1051, 159)  # Project + examples (offline)
    ui.click(1100, 136)  # Return focus from the provider popup to the search field.
    panel(ui.grab('offline'), 'offline')


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def fixture():
    require(not SOURCE.is_symlink(), 'expected repository fixture')
    files = list(SOURCE.iterdir())
    require(all(not p.is_symlink() for p in files), 'unexpected fixture symlink')
    return {p.name: digest(p) for p in files if p.is_file()}


def lavapipe():
    drivers = sorted(Path('/usr/share/vulkan/icd.d').glob('lvp_icd*.json'))
    for path in drivers:
        if os.uname().machine in path.name:
            return str(path)
    require(drivers, 'install Mesa lavapipe Vulkan driver')
    return str(drivers[0])


def main():
    out = Path(tempfile.mkdtemp(prefix='visual-', dir=ROOT/'target'))
    print(out, flush=True)
    before = fixture()
    system = os.uname()
    manifest = dict(checks=[], frames={}, source_sha256=before,
                    system=[system.sysname, system.release, system.machine])
    checks = {welcome: ['welcome commands', 'Create columns and footer', 'narrow stack and Cancel'],
              project: ['tree and toolbar', 'grid axes', 'dirty tab and canvas', 'sibling',
                        'held guide and projection', 'Escape restore', 'return and Undo',
                        'Preferences and Cancel', 'Properties', 'Components', 'manufacturer controls',
                        'offline provider and filters']}
    try:
        manifest.update(binary=str(BINARY), binary_sha256=digest(BINARY))
        with tempfile.TemporaryDirectory(dir='/tmp') as temp, (out/'desktop.log').open('xb') as log:
            home = Path(temp)
            env = dict(HOME=temp, TMPDIR=temp, PATH='/usr/bin:/bin', LANG='C.UTF-8',
                       XDG_RUNTIME_DIR=temp, DBUS_SESSION_BUS_ADDRESS='unix:path='+temp+'/no-bus',
                       WGPU_BACKEND='vulkan', VK_DRIVER_FILES=lavapipe())
            folder = home/'project'
            folder.mkdir()
            for name in before:
                shutil.copyfile(SOURCE/name, folder/name)
            manifest['environment'] = env
            require((folder/'power_io.edaproj').is_file(), 'missing hierarchical fixture')
            with screen(home, env, log) as server:
                manifest['server_pid'] = server.pid
                manifest['checks'].append('private Xvfb')
                for action, args in [(welcome, []), (project, [folder/'power_io.edaproj'])]:
                    with child([BINARY, *args], home, env, log) as app:
                        manifest.setdefault('desktop_pids', []).append(app.pid)
                        driver = multiprocessing.get_context('fork').Process(
                            target=drive, args=(server.pid, app.pid, env, out, action))
                        driver.start()
                        manifest.setdefault('driver_pids', []).append(driver.pid)
                        try:
                            driver.join(60)
                            require(driver.exitcode is not None, 'desktop replay timeout')
                            require(server.poll() is None and app.poll() is None,
                                    'Xvfb or desktop exited, see desktop.log')
                            if driver.exitcode:
                                error = out/'error.txt'
                                raise RuntimeError(error.read_text() if error.exists()
                                                   else f'driver exited {driver.exitcode}')
                        finally:
                            if driver.is_alive():
                                driver.kill()
                                driver.join()
                        manifest['checks'].extend(checks[action])
    except BaseException as error:
        manifest['failure'] = repr(error)
        raise
    finally:
        for path in out.glob('*.png'):
            try:
                with Image.open(path) as im:
                    manifest['frames'][path.stem] = im.size
            except OSError:
                manifest['frames'][path.stem] = 'incomplete'
        manifest['fixture_unchanged'] = before == fixture()
        (out/'manifest.json').write_text(json.dumps(manifest, indent=2))
        require(manifest['fixture_unchanged'], 'source fixture changed')

    return out


def terminate(signum, _frame):
    # Unwind the supervisor's child and temporary-directory contexts.
    signal.signal(signum, signal.SIG_IGN)
    raise SystemExit(128 + signum)


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, terminate)
    main()
