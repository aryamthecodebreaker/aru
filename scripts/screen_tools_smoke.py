"""End-to-end check of the screen and mouse tools on a real Windows desktop
(the CI runner). Starts Aru, drives it with real key and mouse input, and
checks what happens on screen. Run by .github/workflows/screen-tools-smoke.yml.

    python scripts/screen_tools_smoke.py <path to aru.exe> <screenshot dir>
"""

import ctypes
import os
import sqlite3
import subprocess
import sys
import time
from ctypes import wintypes

import psutil
from PIL import ImageChops, ImageGrab

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SetProcessDPIAware()

ARU, SHOTS = sys.argv[1], sys.argv[2]
os.makedirs(SHOTS, exist_ok=True)
DATA = os.path.join(os.environ["APPDATA"], "dev.aru.app")
W, H = user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)
print(f"screen {W}x{H}")

# ------------------------------------------------------------------ input

ULONG_PTR = ctypes.c_size_t


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("mouseData", wintypes.DWORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ULONG_PTR)]


class DEVMODEW(ctypes.Structure):
    _fields_ = [
        ("dmDeviceName", ctypes.c_wchar * 32), ("dmSpecVersion", wintypes.WORD), ("dmDriverVersion", wintypes.WORD), ("dmSize", wintypes.WORD),
        ("dmDriverExtra", wintypes.WORD), ("dmFields", wintypes.DWORD), ("dmPosition", ctypes.c_byte * 16), ("dmColor", ctypes.c_short * 5),
        ("dmFormName", ctypes.c_wchar * 32), ("dmLogPixels", wintypes.WORD), ("dmBitsPerPel", wintypes.DWORD), ("dmPelsWidth", wintypes.DWORD),
        ("dmPelsHeight", wintypes.DWORD), ("dmRest", wintypes.DWORD * 10),
    ]  # fmt: skip


class _U(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT), ("pad", ctypes.c_byte * 32)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("u", _U)]


def _send(*inputs):
    arr = (INPUT * len(inputs))(*inputs)
    user32.SendInput(len(inputs), arr, ctypes.sizeof(INPUT))


def key(vk, up=False):
    i = INPUT(type=1)
    i.u.ki = KEYBDINPUT(vk, 0, 2 if up else 0, 0, 0)
    _send(i)
    time.sleep(0.03)


def tap(vk):
    key(vk)
    key(vk, True)


def chord(*vks):
    for v in vks:
        key(v)
    for v in reversed(vks):
        key(v, True)
    time.sleep(0.1)


def mouse(flags):
    i = INPUT(type=0)
    i.u.mi = MOUSEINPUT(0, 0, 0, flags, 0, 0)
    _send(i)
    time.sleep(0.03)


def move(x, y):
    # An absolute move event (like a real mouse), so low-level hooks see it;
    # SetCursorPos alone never reaches them.
    i = INPUT(type=0)
    i.u.mi = MOUSEINPUT(int(x * 65535 / (W - 1)), int(y * 65535 / (H - 1)), 0, 0x0001 | 0x8000, 0, 0)
    _send(i)
    time.sleep(0.03)


def click(x, y):
    move(x, y)
    mouse(0x0002)
    mouse(0x0004)


def drag(x0, y0, x1, y1, steps=12):
    move(x0, y0)
    mouse(0x0002)
    for s in range(1, steps + 1):
        move(x0 + (x1 - x0) * s / steps, y0 + (y1 - y0) * s / steps)
        time.sleep(0.02)
    mouse(0x0004)


def cursor():
    p = wintypes.POINT()
    user32.GetCursorPos(ctypes.byref(p))
    return p.x, p.y


VK_LWIN, VK_MENU, VK_LCONTROL, VK_ESCAPE, VK_SPACE, VK_LSHIFT = 0x5B, 0x12, 0xA2, 0x1B, 0x20, 0xA0

# ---------------------------------------------------------------- windows

EnumProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


def windows():
    out = []

    def cb(h, _):
        n = user32.GetWindowTextLengthW(h)
        b = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(h, b, n + 1)
        c = ctypes.create_unicode_buffer(256)
        user32.GetClassNameW(h, c, 256)
        out.append((h, b.value, c.value, bool(user32.IsWindowVisible(h))))
        return True

    user32.EnumWindows(EnumProc(cb), 0)
    return out


def overlay_visible():
    return any(t == "Aru overlay" and v for _, t, _, v in windows())


def wait(pred, secs, what):
    end = time.time() + secs
    while time.time() < end:
        if pred():
            return True
        time.sleep(0.1)
    print(f"  timed out waiting for {what}")
    return False


def rect(h):
    r = wintypes.RECT()
    user32.GetWindowRect(h, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


def overlay_window():
    return next((h for h, t, _, v in windows() if t == "Aru overlay" and v), None)


def amber(x0, y0, x1, y1):
    """How many pixels in this part of the screen are Aru's amber."""
    img = ImageGrab.grab(bbox=(int(x0), int(y0), int(x1), int(y1))).convert("RGB")
    return sum(1 for r, g, b in img.getdata() if r > 200 and 110 < g < 215 and b < 130)


def warmth(x, y, by=45):
    """How amber each pixel around this point is (red minus blue)."""
    img = ImageGrab.grab(bbox=(int(x - by), int(y - by), int(x + by), int(y + by))).convert("RGB")
    return [r - b for r, _, b in img.getdata()]


def tinted(before, after):
    """Share of the screen (in %) whose colours changed between two pictures."""
    r, g, b = ImageChops.difference(before, after).split()
    most = ImageChops.lighter(ImageChops.lighter(r, g), b).histogram()
    return 100 * sum(most[6:]) / sum(most)


def screen():
    return ImageGrab.grab().convert("RGB")


def painted(h):
    """Share (in %) of a see-through window that has a colour of its own.

    On some PCs Windows adds that colour to everything below it. This machine
    doesn't show that, so the window itself is looked at too."""
    gdi32 = ctypes.WinDLL("gdi32")
    for f in (user32.GetDC, gdi32.CreateCompatibleDC, gdi32.CreateCompatibleBitmap, gdi32.SelectObject):
        f.restype = ctypes.c_void_p
    p = ctypes.c_void_p
    left, top, right, bottom = rect(h)
    w, ht = right - left, bottom - top
    src = p(user32.GetDC(None))
    dc = p(gdi32.CreateCompatibleDC(src))
    bmp = p(gdi32.CreateCompatibleBitmap(src, w, ht))
    gdi32.SelectObject(dc, bmp)
    gdi32.PatBlt(dc, 0, 0, w, ht, 0x42)  # BLACKNESS
    ok = user32.PrintWindow(wintypes.HWND(h), dc, 2)
    spots = [gdi32.GetPixel(dc, x, y) & 0xFFFFFF for y in range(5, ht, 40) for x in range(5, w, 40)]
    gdi32.DeleteDC(dc)
    gdi32.DeleteObject(bmp)
    user32.ReleaseDC(None, src)
    return 100 * sum(1 for c in spots if c) / len(spots) if ok else 100


def shot(name):
    ImageGrab.grab(all_screens=True).save(os.path.join(SHOTS, f"{name}.png"))


results = []


def check(name, ok, detail=""):
    results.append((name, ok))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}")


# ------------------------------------------------------------ start Aru

def start():
    p = subprocess.Popen([ARU, "--background"])
    time.sleep(12)
    return p


def stop(p):
    p.kill()
    p.wait()
    time.sleep(2)


# First run creates the database; then switch the opt-in tools on.
aru = start()
# A cold first start on a busy runner can take longer than 12 s.
for _ in range(60):
    if os.path.exists(os.path.join(DATA, "aru.db")):
        break
    time.sleep(1)
else:
    print(f"::error::Aru made no database in 60 s (exit code {aru.poll()})")
    log = os.path.join(DATA, "aru.log")
    print("data folder exists:", os.path.isdir(DATA), "| APPDATA:", os.environ.get("APPDATA"))
    if os.path.exists(log):
        print(open(log, encoding="utf-8", errors="replace").read()[-4000:])
    subprocess.run(["tasklist", "/FI", "IMAGENAME eq aru.exe"])
    subprocess.run([ARU, "--diagnose"], timeout=60)
time.sleep(2)
stop(aru)
db = sqlite3.connect(os.path.join(DATA, "aru.db"))
for k in ["tool.drag-windows.on", "tool.accent-picker.on", "tool.mouse-helpers.find", "tool.mouse-helpers.wrap"]:
    db.execute("INSERT INTO settings(key, value) VALUES (?, '1') ON CONFLICT(key) DO UPDATE SET value = '1'", (k,))
db.commit()
db.close()
aru = start()

try:
    # ---- ruler: shortcut opens a frozen, interactive overlay; Esc closes
    move(W / 2, H / 2)
    chord(VK_LWIN, VK_MENU, ord("L"))
    ok = wait(overlay_visible, 8, "ruler overlay")
    time.sleep(1.5)
    move(W / 2 + 40, H / 2 + 30)
    time.sleep(0.5)
    shot("ruler")
    tap(VK_ESCAPE)
    closed = wait(lambda: not overlay_visible(), 4, "ruler to close")
    if not closed:
        chord(VK_LWIN, VK_MENU, ord("L"))
        closed = wait(lambda: not overlay_visible(), 4, "ruler to close by shortcut")
    check("ruler opens and closes", ok and closed)

    # ---- zoom
    chord(VK_LWIN, VK_MENU, ord("Z"))
    ok = wait(overlay_visible, 8, "zoom overlay")
    time.sleep(1.5)
    drag(W / 2 - 100, H / 2, W / 2 + 100, H / 2 + 60)
    time.sleep(0.4)
    shot("zoom")
    tap(VK_ESCAPE)
    closed = wait(lambda: not overlay_visible(), 4, "zoom to close")
    if not closed:
        chord(VK_LWIN, VK_MENU, ord("Z"))
        closed = wait(lambda: not overlay_visible(), 4, "zoom to close by shortcut")
    check("zoom opens, draws, closes", ok and closed)

    # ---- crosshairs on and off
    move(W / 3, H / 3)
    time.sleep(0.6)
    plain = screen()
    chord(VK_LWIN, VK_MENU, ord("X"))
    ok = wait(overlay_visible, 8, "crosshairs")
    time.sleep(1)
    part = tinted(plain, screen())
    check("crosshairs leave the rest of the screen's colours alone", ok and part < 5, f"{part:.1f}% of the screen changed")
    move(W / 3, H / 3)
    time.sleep(0.6)
    shot("crosshairs")
    chord(VK_LWIN, VK_MENU, ord("X"))
    off = wait(lambda: not overlay_visible(), 4, "crosshairs off")
    check("crosshairs toggle", ok and off)

    # ---- click rings: a see-through window that must not tint the screen,
    # and a ring that shows after a quick click and is gone a moment later
    move(W / 2, H / 2)
    time.sleep(0.6)
    plain = screen()
    chord(VK_LWIN, VK_MENU, ord("H"))
    ok = wait(overlay_visible, 8, "click rings")
    # The notch says so for 6 s: pressed by accident, rings came from nowhere.
    time.sleep(1.5)
    top = (W // 4, 0, W * 3 // 4, 100)
    said = tinted(plain.crop(top), screen().crop(top))
    shot("rings-said")
    time.sleep(8)
    quiet = tinted(plain.crop(top), screen().crop(top))
    check("the shortcut for click rings says so on the notch", said > quiet + 5, f"{said:.1f}% of the top changed, {quiet:.1f}% afterwards")
    part = tinted(plain, screen())
    shot("rings-on")
    check("click rings leave the screen's colours alone", ok and part < 5, f"{part:.1f}% of the screen changed")
    own = painted(overlay_window()) if ok else 100
    check("click rings' window has no colour of its own", own < 5, f"{own:.1f}% of it is painted")
    cold = warmth(W / 2, H / 2)
    click(W / 2, H / 2)
    lit = 0
    for _ in range(8):  # it grows and fades within 0.65 s
        lit = max(lit, sum(1 for a, b in zip(cold, warmth(W / 2, H / 2)) if b - a > 40))
        time.sleep(0.03)
    shot("click-ring")
    time.sleep(1)
    left = sum(1 for a, b in zip(cold, warmth(W / 2, H / 2)) if b - a > 40)
    check("a quick click shows a ring that fades", lit > 100 and left < 20, f"ring px={lit}, left={left}")
    chord(VK_LWIN, VK_MENU, ord("H"))
    off = wait(lambda: not overlay_visible(), 4, "click rings off")
    check("click rings toggle", ok and off)

    # ---- click rings and crosshairs stay as they were left over a restart
    chord(VK_LWIN, VK_MENU, ord("H"))
    chord(VK_LWIN, VK_MENU, ord("X"))
    ok = wait(overlay_visible, 8, "both on")
    time.sleep(1)
    stop(aru)
    aru = start()
    back = wait(overlay_visible, 20, "both back after a restart")
    move(W / 3, H / 3)
    time.sleep(1)
    cold = warmth(W / 3, H / 3)
    mouse(0x0002)
    time.sleep(0.3)
    # The see-through disc under a held button, and what's left of the ring.
    lit = sum(1 for a, b in zip(cold, warmth(W / 3, H / 3)) if b - a > 40)
    shot("rings-after-restart")
    mouse(0x0004)
    line = amber(W / 3 + 200, H / 3 - 4, W / 3 + 300, H / 3 + 4)
    check("click rings and crosshairs are back after a restart", ok and back and lit > 500 and line > 100, f"ring px={lit} line px={line}")

    # ---- the overlay fits the screen when its size changes
    dm = DEVMODEW()
    dm.dmSize = ctypes.sizeof(DEVMODEW)
    dm.dmFields, dm.dmPelsWidth, dm.dmPelsHeight = 0x80000 | 0x100000, 1280, 720
    if (W, H) == (1280, 720) or user32.ChangeDisplaySettingsW(ctypes.byref(dm), 0) != 0:
        print("SKIP  overlay follows a new screen size  this machine can't change its screen size")
    else:
        fits = wait(lambda: rect(overlay_window())[2:] == (1280, 719), 15, "overlay to fit the new size")
        check("overlay follows a new screen size", fits, f"{rect(overlay_window())}")
        user32.ChangeDisplaySettingsW(None, 0)
        back = wait(lambda: rect(overlay_window())[2:] == (W, H - 1), 15, "overlay to fit the old size")
        check("and back again", back, f"{rect(overlay_window())}")

    # ---- switched off, they stay off
    chord(VK_LWIN, VK_MENU, ord("H"))
    chord(VK_LWIN, VK_MENU, ord("X"))
    off = wait(lambda: not overlay_visible(), 4, "both off")
    stop(aru)
    aru = start()
    time.sleep(5)
    check("switched off, they stay off after a restart", off and not overlay_visible())

    # ---- find my pointer: Ctrl twice
    move(W / 2, H / 2)
    time.sleep(0.3)
    tap(VK_LCONTROL)
    time.sleep(0.12)
    tap(VK_LCONTROL)
    ok = wait(overlay_visible, 3, "spotlight")
    time.sleep(0.4)
    shot("spotlight")
    gone = wait(lambda: not overlay_visible(), 5, "spotlight to end")
    check("find my pointer (Ctrl twice)", ok and gone)

    # ---- the ring that follows the pointer: Ctrl twice, then Shift
    def ring_at(x, y):
        """The ring is around this point. It pulses, so look a few times."""
        best = 0
        for _ in range(8):
            best = max(best, amber(max(0, x - 90), max(0, y - 90), min(W, x + 90), min(H, y + 90)))
            time.sleep(0.07)
        return best

    def ctrl_twice():
        tap(VK_LCONTROL)
        time.sleep(0.12)
        tap(VK_LCONTROL)

    def start_ring(press=0.03):
        ctrl_twice()
        time.sleep(0.25)
        key(VK_LSHIFT)
        time.sleep(press)
        key(VK_LSHIFT, True)
        time.sleep(2.2)  # longer than the find-my-pointer flash lasts
        return overlay_visible()

    move(W / 2, H / 2)
    check("Shift does nothing while the ring's switch is off", not start_ring())
    db = sqlite3.connect(os.path.join(DATA, "aru.db"), timeout=10)
    db.execute("INSERT INTO settings(key, value) VALUES ('tool.mouse-helpers.follow', '1') ON CONFLICT(key) DO UPDATE SET value = '1'")
    db.commit()
    db.close()
    time.sleep(1.5)

    ctrl_twice()
    time.sleep(0.3)
    chord(VK_LSHIFT, ord("A"))
    check("typing a capital after Ctrl twice doesn't start it", wait(lambda: not overlay_visible(), 4, "the flash to end"))

    target_log = os.path.join(SHOTS, "target.txt")
    here = os.path.dirname(os.path.abspath(__file__))
    target = subprocess.Popen([sys.executable, os.path.join(here, "ring_target.py"), target_log])
    wait(lambda: any(t == "Ring target" and v for _, t, _, v in windows()), 10, "the test window")
    time.sleep(1)
    click(400, 350)

    def heard():
        return open(target_log, encoding="utf-8").read().split("\n")[:-1]

    on = start_ring()
    seen = {}
    for x, y in ((400, 350), (250, 260), (W - 200, H - 200), (W - 3, 300), (400, 350)):
        move(x, y)
        time.sleep(0.25)
        seen[(x, y)] = ring_at(x, y)
    shot("ring-follows")
    move(W - 200, H - 200)  # far enough that the ring can't reach the spot
    time.sleep(0.25)
    gone = ring_at(250, 260)
    move(400, 350)
    check("Ctrl twice, then Shift: the ring stays on the pointer", on and all(n > 150 for n in seen.values()) and gone < 60, f"amber px {seen}, left behind {gone}")

    before = len(heard())
    click(400, 350)
    chord(VK_LSHIFT, ord("H"))
    tap(ord("I"))
    key(VK_LSHIFT)
    click(400, 350)
    key(VK_LSHIFT, True)
    time.sleep(0.5)
    got = [x for x in heard()[before:] if "Shift" not in x]
    check("clicks and typing go through, and capitals don't end it", overlay_visible() and got == ["click", "key H", "key i", "click"], f"{got}")

    before = len(heard())
    tap(VK_ESCAPE)
    ended = wait(lambda: not overlay_visible(), 2, "Esc to end the ring")
    time.sleep(0.3)
    kept = "key Escape" not in heard()[before:]
    tap(VK_ESCAPE)
    time.sleep(0.3)
    check("Esc ends it without reaching the app; the next Esc does", ended and kept and "key Escape" in heard()[before:], f"{heard()[before:]}")

    on = start_ring(press=0.6)  # an unhurried press starts it too
    tap(VK_LSHIFT)
    check("Shift ends it", on and wait(lambda: not overlay_visible(), 2, "Shift to end the ring"))
    on = start_ring()
    ctrl_twice()
    ended = wait(lambda: not overlay_visible(), 1.2, "Ctrl twice to end the ring")
    check("Ctrl twice ends it", on and ended)

    # An always-on-top full-screen window that opens over the ring.
    on = start_ring()
    full = subprocess.Popen([sys.executable, os.path.join(here, "ring_target.py"), target_log + ".full", "full"])
    time.sleep(4)
    move(W / 2, H / 2)
    time.sleep(0.4)
    n = ring_at(W / 2, H / 2)
    shot("ring-over-full-screen")
    check("the ring shows over a full-screen app", on and overlay_visible() and n > 150, f"amber px {n}")
    full.kill()
    target.kill()

    # What it costs. This machine draws without a graphics card, so compare
    # these with each other, not with a real PC.
    def cpu(secs, moving):
        p = psutil.Process(aru.pid)
        def used():
            total = 0
            for q in [p, *p.children(recursive=True)]:
                try:
                    t = q.cpu_times()
                    total += t.user + t.system
                except psutil.Error:
                    pass
            return total
        t0, u0, i = time.time(), used(), 0
        while time.time() - t0 < secs:
            if moving:
                i += 1
                user32.SetCursorPos(300 + (i * 7) % 500, 300 + (i * 3) % 200)
            time.sleep(0.016)
        return 100 * (used() - u0) / (time.time() - t0)

    time.sleep(2)
    cost = {"ring still": cpu(8, False), "ring moving": cpu(8, True)}
    # On for over 20 seconds by now, some of them without moving.
    check("the ring has no time limit", overlay_visible() and ring_at(*cursor()) > 150)
    tap(VK_ESCAPE)
    time.sleep(2)
    cost |= {"no ring, still": cpu(8, False), "no ring, moving": cpu(8, True)}
    chord(VK_LWIN, VK_MENU, ord("X"))
    time.sleep(2)
    cost["crosshairs moving"] = cpu(8, True)
    chord(VK_LWIN, VK_MENU, ord("X"))
    print("CPU, % of one core:", ", ".join(f"{k} {v:.1f}" for k, v in cost.items()))
    wait(lambda: not overlay_visible(), 4, "crosshairs off")

    # ---- pointer jump: not on one screen, and its keys (Win+Alt+J) are free
    # for other apps (two_screens_smoke.py tries it with two)
    free = bool(user32.RegisterHotKey(None, 1, 0x0001 | 0x0008, ord("J")))
    user32.UnregisterHotKey(None, 1)
    chord(VK_LWIN, VK_MENU, ord("J"))
    time.sleep(3)
    check("no pointer jump on one screen", free and not overlay_visible(), f"keys free: {free}")

    # ---- wrap around the edges
    move(W / 2, H / 2)
    user32.SetCursorPos(0, H // 2)
    time.sleep(0.4)
    x, _ = cursor()
    check("edge wrap", x >= W - 4, f"x={x}")
    move(W / 2, H / 2)

    # ---- Notepad for drag, accents, crop
    np = subprocess.Popen(["notepad.exe"])
    np_h = None
    for _ in range(40):
        time.sleep(0.25)
        cands = [h for h, t, c, v in windows() if v and (c == "Notepad" or "Notepad" in t)]
        if cands:
            np_h = cands[0]
            break
    print(f"  notepad window {np_h}: {[w for w in windows() if w[0] == np_h]}")
    if not np_h:
        print("  visible windows:", [w for w in windows() if w[3] and w[1]])
    user32.MoveWindow(np_h, 200, 150, 800, 500, True)
    user32.SetForegroundWindow(np_h)
    time.sleep(1)

    # ---- Alt-drag moves the window
    l, t, _, _ = rect(np_h)
    key(VK_MENU)
    drag(l + 300, t + 250, l + 450, t + 330)
    key(VK_MENU, True)
    time.sleep(0.6)
    l2, t2, _, _ = rect(np_h)
    check("Alt-drag moves a window", abs((l2 - l) - 150) < 12 and abs((t2 - t) - 80) < 12, f"moved {l2 - l},{t2 - t}")

    # ---- accent keys: hold E, Space twice, let go -> é
    user32.SetForegroundWindow(np_h)
    l, t, r, b = rect(np_h)
    click((l + r) / 2, (t + b) / 2)
    time.sleep(0.4)
    key(ord("E"))
    time.sleep(0.4)
    tap(VK_SPACE)
    time.sleep(0.15)
    shot("accent-strip")
    tap(VK_SPACE)
    time.sleep(0.15)
    key(ord("E"), True)
    time.sleep(0.6)
    texts = []

    def child(h, _):
        c = ctypes.create_unicode_buffer(256)
        user32.GetClassNameW(h, c, 256)
        if c.value == "Edit" or c.value.startswith("RichEdit"):
            buf = ctypes.create_unicode_buffer(4096)
            user32.SendMessageW(h, 0x000D, 4096, buf)  # WM_GETTEXT
            texts.append(buf.value)
        return True

    user32.EnumChildWindows(np_h, EnumProc(child), 0)
    text = "".join(texts)
    check("accent keys type é", text == "é", f"notepad has {text!r}")

    # ---- window crop: shortcut, drag a box, a live crop window opens
    user32.SetForegroundWindow(np_h)
    time.sleep(0.5)
    l, t, r, b = rect(np_h)
    chord(VK_LWIN, VK_MENU, ord("C"))
    ok = wait(overlay_visible, 8, "crop picker")
    time.sleep(1.5)
    shot("crop-picker")
    drag(l + 40, t + 60, l + 400, t + 300)
    got = wait(lambda: any(c == "AruCropWindow" and v for _, _, c, v in windows()), 6, "crop window")
    time.sleep(1)
    shot("crop-window")
    if got:
        crop = [h for h, _, c, v in windows() if c == "AruCropWindow" and v][0]
        cl, ct, cr, cb = rect(crop)
        print(f"  crop window {cr - cl}x{cb - ct}")
        user32.PostMessageW(crop, 0x0010, 0, 0)  # WM_CLOSE
    check("window crop opens a live crop", ok and got)
    np.kill()
finally:
    stop(aru)
    log = os.path.join(DATA, "aru.log")
    if os.path.exists(log):
        print("---- aru.log (tail)")
        print("".join(open(log, encoding="utf-8", errors="replace").readlines()[-40:]))

failed = [n for n, ok in results if not ok]
print(f"\n{len(results) - len(failed)}/{len(results)} passed")
sys.exit(1 if failed else 0)
