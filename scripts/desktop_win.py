"""The mouse, a key and a picture of the screen, for scripts/walkthrough.mjs.

python scripts/desktop_win.py notch            centre of the pill, "x y"
python scripts/desktop_win.py move X Y         move the pointer there
python scripts/desktop_win.py key esc          press a key
python scripts/desktop_win.py click 400 14     move there and click
python scripts/desktop_win.py drag X Y X Y ...  press at the first spot, carry past the others, let go at the last
python scripts/desktop_win.py front            print the title of the window with the keyboard
python scripts/desktop_win.py shot FILE.jpg    picture of the whole screen
"""

import ctypes
import sys
import time
from ctypes import wintypes

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()
KEYS = {"esc": 0x1B, "enter": 0x0D}


def notch():
    h = user32.FindWindowW(None, "Aru notch")
    if not h:
        sys.exit("no notch window")
    r = wintypes.RECT()
    user32.GetWindowRect(h, ctypes.byref(r))
    print((r.left + r.right) // 2, r.top + 14)


def move(x, y):
    # A few steps, as a hand would: the notch ignores a pointer flying past.
    p = wintypes.POINT()
    user32.GetCursorPos(ctypes.byref(p))
    for i in range(1, 11):
        user32.SetCursorPos(p.x + (x - p.x) * i // 10, p.y + (y - p.y) * i // 10)
        time.sleep(0.015)


def key(name):
    # Held as long as a quick tap: pickers read the keyboard every few ms.
    user32.keybd_event(KEYS[name], 0, 0, 0)
    time.sleep(0.08)
    user32.keybd_event(KEYS[name], 0, 2, 0)


def click(x, y):
    move(x, y)
    time.sleep(0.15)
    user32.mouse_event(0x0002, 0, 0, 0, 0)
    time.sleep(0.05)
    user32.mouse_event(0x0004, 0, 0, 0, 0)


def drag(spots):
    move(*spots[0])
    time.sleep(0.15)
    user32.mouse_event(0x0002, 0, 0, 0, 0)
    for x, y in spots[1:]:
        move(x, y)
        # Long enough for the notch to close, if it is going to.
        time.sleep(0.7)
    user32.mouse_event(0x0004, 0, 0, 0, 0)


def front():
    t = ctypes.create_unicode_buffer(256)
    user32.GetWindowTextW(user32.GetForegroundWindow(), t, 256)
    print(t.value)


def shot(path):
    from PIL import ImageGrab

    ImageGrab.grab().convert("RGB").save(path, quality=70)


cmd, args = sys.argv[1], sys.argv[2:]
if cmd == "notch":
    notch()
elif cmd == "move":
    move(int(args[0]), int(args[1]))
elif cmd == "click":
    click(int(args[0]), int(args[1]))
elif cmd == "drag":
    n = [int(a) for a in args]
    drag(list(zip(n[::2], n[1::2])))
elif cmd == "front":
    front()
elif cmd == "key":
    key(args[0])
elif cmd == "shot":
    shot(args[0])
