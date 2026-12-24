"""End-to-end check of the screen and mouse tools on a real Mac desktop (the
CI runner): ruler, zoom & draw, crosshairs, click rings, find my pointer,
pointer jump and edge wrap, driven with real key and mouse events.
Run by .github/workflows/screen-tools-smoke.yml.

    python3 scripts/screen_tools_smoke_mac.py <path to aru binary> <screenshot dir>
"""

import ctypes
import ctypes.util
import os
import sqlite3
import subprocess
import sys
import time

ARU, SHOTS = sys.argv[1], sys.argv[2]
os.makedirs(SHOTS, exist_ok=True)
DATA = os.path.expanduser("~/Library/Application Support/dev.aru.app")

cg = ctypes.cdll.LoadLibrary(ctypes.util.find_library("CoreGraphics"))


class P(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


cg.CGMainDisplayID.restype = ctypes.c_uint32
cg.CGDisplayPixelsWide.restype = ctypes.c_size_t
cg.CGDisplayPixelsHigh.restype = ctypes.c_size_t
cg.CGEventCreate.restype = ctypes.c_void_p
cg.CGEventCreate.argtypes = [ctypes.c_void_p]
cg.CGEventGetLocation.restype = P
cg.CGEventGetLocation.argtypes = [ctypes.c_void_p]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, P, ctypes.c_uint32]
cg.CGEventCreateKeyboardEvent.restype = ctypes.c_void_p
cg.CGEventCreateKeyboardEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]
cg.CGEventSetFlags.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
cg.CGEventSourceCreate.restype = ctypes.c_void_p
cg.CGEventSourceCreate.argtypes = [ctypes.c_int32]
cg.CGWarpMouseCursorPosition.argtypes = [P]

W = cg.CGDisplayPixelsWide(cg.CGMainDisplayID())
H = cg.CGDisplayPixelsHigh(cg.CGMainDisplayID())
print(f"screen {W}x{H} points")

# Events come from a HID-state source so that modifier presses change the
# real modifier state (what Aru reads), and every event carries explicit
# flags, so a click never turns into a Control-click.
SRC = cg.CGEventSourceCreate(1)
CTRL, ALT = 0x40000, 0x80000
CTRL_KEY, ALT_KEY = 59, 58
SHIFT, SHIFT_KEY = 0x20000, 56
KEY = {"L": 37, "Z": 6, "X": 7, "H": 4, "J": 38}


def post(ev, flags=0):
    cg.CGEventSetFlags(ev, flags)
    cg.CGEventPost(0, ev)


def mouse(kind, x, y):
    post(cg.CGEventCreateMouseEvent(SRC, kind, P(x, y), 0))


def move(x, y):
    mouse(5, x, y)
    time.sleep(0.05)


def click(x, y):
    move(x, y)
    mouse(1, x, y)
    time.sleep(0.05)
    mouse(2, x, y)
    time.sleep(0.05)


def drag(x0, y0, x1, y1, steps=10):
    move(x0, y0)
    mouse(1, x0, y0)
    for s in range(1, steps + 1):
        mouse(6, x0 + (x1 - x0) * s / steps, y0 + (y1 - y0) * s / steps)
        time.sleep(0.03)
    mouse(2, x1, y1)


def press(code, down, flags):
    post(cg.CGEventCreateKeyboardEvent(SRC, code, down), flags)
    time.sleep(0.04)


def key(code, flags=0):
    # Hold the real modifier keys around the key, then let them go.
    mods = [(CTRL_KEY, CTRL), (ALT_KEY, ALT)]
    held = 0
    for mk, mf in mods:
        if flags & mf:
            held |= mf
            press(mk, True, held)
    press(code, True, flags)
    press(code, False, flags)
    for mk, mf in reversed(mods):
        if flags & mf:
            held &= ~mf
            press(mk, False, held)


def shortcut(letter):
    key(KEY[letter], CTRL | ALT)
    time.sleep(0.2)


def ctrl_tap():
    press(CTRL_KEY, True, CTRL)
    time.sleep(0.04)
    press(CTRL_KEY, False, 0)


def cursor():
    ev = cg.CGEventCreate(None)
    p = cg.CGEventGetLocation(ev)
    return p.x, p.y


OVERLAYS_JS = """
ObjC.import('CoreGraphics');
var arr = ObjC.castRefToObject($.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly, 0));
var n = 0;
for (var i = 0; i < arr.count; i++) {
  var d = ObjC.deepUnwrap(arr.objectAtIndex(i));
  if (String(d.kCGWindowOwnerName).toLowerCase() === 'aru' && d.kCGWindowName === 'Aru overlay') n++;
}
String(n);
"""


def overlay_visible():
    out = subprocess.run(["osascript", "-l", "JavaScript", "-e", OVERLAYS_JS], capture_output=True, text=True)
    return out.stdout.strip() not in ("", "0")


def wait(pred, secs, what):
    end = time.time() + secs
    while time.time() < end:
        if pred():
            return True
        time.sleep(0.2)
    print(f"  timed out waiting for {what}")
    return False


def shot(name):
    subprocess.run(["screencapture", "-x", os.path.join(SHOTS, f"{name}.png")])


results = []


def check(name, ok, detail=""):
    results.append((name, ok))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)


def start():
    p = subprocess.Popen([ARU, "--background"])
    time.sleep(20)
    return p


aru = start()
aru.kill()
aru.wait()
time.sleep(2)
db = sqlite3.connect(os.path.join(DATA, "aru.db"))
for k in ["tool.mouse-helpers.find", "tool.mouse-helpers.follow", "tool.mouse-helpers.wrap"]:
    db.execute("INSERT INTO settings(key, value) VALUES (?, '1') ON CONFLICT(key) DO UPDATE SET value = '1'", (k,))
db.commit()
db.close()
aru = start()

try:
    for letter, name in (("L", "ruler"), ("Z", "zoom")):
        move(W / 2, H / 2)
        shortcut(letter)
        ok = wait(overlay_visible, 10, name)
        time.sleep(2)
        if name == "zoom":
            drag(W / 2 - 100, H / 2, W / 2 + 100, H / 2 + 60)
        else:
            move(W / 2 + 30, H / 2 + 20)
        time.sleep(0.6)
        shot(name)
        key(53)  # Esc
        closed = wait(lambda: not overlay_visible(), 5, f"{name} to close")
        if not closed:
            shortcut(letter)
            closed = wait(lambda: not overlay_visible(), 5, f"{name} to close by shortcut")
        check(f"{name} opens and closes", ok and closed)

    for letter, name in (("X", "crosshairs"), ("H", "click rings")):
        shortcut(letter)
        ok = wait(overlay_visible, 10, name)
        move(W / 3, H / 3)
        if letter == "H":
            click(W / 3, H / 3)
            time.sleep(0.1)
        time.sleep(0.5)
        shot(name.replace(" ", "-"))
        shortcut(letter)
        off = wait(lambda: not overlay_visible(), 5, f"{name} off")
        check(f"{name} toggle", ok and off)

    # Click rings stay as they were left over a restart.
    shortcut("H")
    ok = wait(overlay_visible, 10, "click rings on")
    time.sleep(1)
    aru.kill()
    aru.wait()
    aru = start()
    back = wait(overlay_visible, 20, "click rings back after a restart")
    check("click rings are back after a restart", ok and back)
    shortcut("H")
    check("and switch off again", wait(lambda: not overlay_visible(), 5, "click rings off"))

    move(W / 2, H / 2)
    time.sleep(0.3)
    # Synthetic modifier presses reach the shared key state a little late
    # on a busy runner, so a pair that lands as one long press gets another
    # go (a person's double tap is read from the same state).
    ok = False
    for attempt in range(3):
        time.sleep(0.6)
        ctrl_tap()
        time.sleep(0.1)
        ctrl_tap()
        ok = wait(overlay_visible, 2, "spotlight")
        if ok:
            print(f"  spotlight on try {attempt + 1}")
            break
    time.sleep(0.3)
    shot("spotlight")
    gone = wait(lambda: not overlay_visible(), 6, "spotlight to end")
    check("find my pointer (Control twice)", ok and gone)

    # Control twice, then Shift: the ring stays until Esc.
    ok = False
    for attempt in range(4):
        time.sleep(0.6)
        ctrl_tap()
        time.sleep(0.1)
        ctrl_tap()
        time.sleep(0.4)
        press(SHIFT_KEY, True, SHIFT)
        time.sleep(0.04)
        press(SHIFT_KEY, False, 0)
        time.sleep(2.6)  # longer than the flash lasts
        ok = overlay_visible()
        if ok:
            print(f"  ring on try {attempt + 1}")
            break
    move(W / 3, H / 3)
    time.sleep(0.5)
    shot("ring-follows")
    key(53)  # Esc
    check("the ring stays on the pointer until Esc", ok and wait(lambda: not overlay_visible(), 5, "ring to end"))

    move(W / 2, H / 2)
    shortcut("J")
    ok = wait(overlay_visible, 10, "jump map")
    time.sleep(2)
    shot("jump")
    scale = min(560 / W, 320 / H)
    click(W / 2 + 100, H / 2)
    time.sleep(0.6)
    x, _ = cursor()
    want = W / 2 + 100 / scale
    check("pointer jump moves the pointer", ok and abs(x - want) < 40, f"x={x:.0f} want~{want:.0f}")
    wait(lambda: not overlay_visible(), 5, "jump to close")

    move(W / 2, H / 2)
    time.sleep(0.2)
    move(0, H / 2)
    time.sleep(0.5)
    x, _ = cursor()
    check("edge wrap", x >= W - 4, f"x={x:.0f}")
finally:
    aru.kill()
    log = os.path.join(DATA, "aru.log")
    if os.path.exists(log):
        print("---- aru.log (tail)")
        print("".join(open(log, encoding="utf-8", errors="replace").readlines()[-30:]))

failed = [n for n, ok in results if not ok]
print(f"\n{len(results) - len(failed)}/{len(results)} passed")
sys.exit(1 if failed else 0)
