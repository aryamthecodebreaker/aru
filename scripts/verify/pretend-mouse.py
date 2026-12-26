"""A mouse and keyboard Linux takes for real ones. Reads /ptr/p: "700 14" moves
the pointer there ("700 14 again" by way of the corner), "k hello" types ("!" is Escape, "." is Enter). As root."""
import os
import time

from evdev import UInput, ecodes as e

os.makedirs("/ptr", exist_ok=True)
os.mkfifo("/ptr/p")
os.chmod("/ptr/p", 0o666)
mouse = UInput({e.EV_KEY: [e.BTN_LEFT, e.BTN_RIGHT], e.EV_REL: [e.REL_X, e.REL_Y]}, name="pretend mouse")
keyboard = UInput({e.EV_KEY: list(range(1, 120))}, name="pretend keyboard")
at = None


def move(dx, dy):
    while dx or dy:
        x, y = max(-40, min(40, dx)), max(-40, min(40, dy))
        mouse.write(e.EV_REL, e.REL_X, x)
        mouse.write(e.EV_REL, e.REL_Y, y)
        mouse.syn()
        time.sleep(0.004)
        dx, dy = dx - x, dy - y


while True:
    for line in open("/ptr/p"):
        if line.startswith("k "):
            for c in line[2:].strip():
                key = {"!": e.KEY_ESC, ".": e.KEY_ENTER}.get(c) or getattr(e, "KEY_" + c.upper())
                for down in (1, 0):
                    keyboard.write(e.EV_KEY, key, down)
                    keyboard.syn()
                    time.sleep(0.03)
            continue
        # Counted from the top left corner, if a desktop moved the pointer too.
        x, y = map(int, line.split()[:2])
        if at is None or "again" in line:
            move(-1600, -1000)
            at = (0, 0)
        move(x - at[0], y - at[1])
        at = (x, y)
