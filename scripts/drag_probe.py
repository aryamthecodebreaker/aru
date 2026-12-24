"""Temporary: what does the notch look like while it's carried?"""
import base64, io, os, sqlite3, subprocess, sys, time
sys.argv = [sys.argv[0], os.path.expandvars(sys.argv[1])]
src = open(os.path.join(os.path.dirname(__file__), "notch_drag_smoke.py"), encoding="utf-8").read()
exec(src.split("aru = subprocess.Popen")[0])
from PIL import ImageGrab
import tkinter as tk
user32.SetProcessDPIAware()

def go():
    p = subprocess.Popen([ARU, "--background"])
    for _ in range(60):
        h = notch()
        if h: break
        time.sleep(1)
    time.sleep(5)
    return p, h

def grab():
    return ImageGrab.grab(bbox=(0, 0, W, 130)).convert("RGB")

def dark(im, cx):
    b = im.crop((cx - 90, 0, cx + 90, 50))
    return sum(1 for p in b.getdata() if sum(p) < 110) / (180 * 50)

def carry(name, h, dx, settle, steps, gap):
    l, t, r, b = rect(h); cx = (l + r) // 2
    move(cx - 100, 300); time.sleep(.8)
    print(name, "at rest", round(dark(grab(), cx), 2))
    move(cx, 14); time.sleep(settle); button(True); time.sleep(.05)
    shots = []
    for s in range(1, steps + 1):
        move(cx + dx * s / steps, 14)
        if s in (steps // 3, steps * 2 // 3, steps):
            im = grab(); l, t, r, b = rect(h); shots.append(im)
            print(name, "step", s, "window", (l, t, r, b), "dark", round(dark(im, (l + r) // 2), 2), flush=True)
        else: time.sleep(gap)
    time.sleep(.5); im = grab(); l, t, r, b = rect(h); shots.append(im)
    print(name, "held still", round(dark(im, (l + r) // 2), 2))
    button(False); time.sleep(.6); shots.append(grab()); l, t, r, b = rect(h)
    print(name, "let go", round(dark(shots[-1], (l + r) // 2), 2), flush=True)
    from PIL import Image
    o = Image.new("RGB", (W, 130 * len(shots)))
    for i, s in enumerate(shots): o.paste(s, (0, 130 * i))
    o = o.resize((W * 2 // 3, o.height * 2 // 3)); f = io.BytesIO(); o.save(f, "JPEG", quality=60)
    print("=====BEGIN " + name); print(base64.b64encode(f.getvalue()).decode()); print("=====END", flush=True)
    move(cx, 500); time.sleep(1)

# a light sheet behind everything
bg = subprocess.Popen([sys.executable, "-c", "import tkinter as t;r=t.Tk();r.geometry('1200x700+20+0');r.overrideredirect(1);r.configure(bg='#cde');r.mainloop()"])
time.sleep(2)
p, h = go()
carry("pill-plain", h, 200, .12, 30, .02)
carry("board-plain", h, -200, 1.2, 30, .02)
p.kill(); subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True); time.sleep(2)
db = sqlite3.connect(os.path.join(DATA, "aru.db"))
for k, v in {"notch.wave": "1", "notch.x": "0.4698", "notch.position": "center"}.items():
    db.execute("INSERT OR REPLACE INTO settings(key, value) VALUES(?, ?)", (k, v))
db.commit(); db.close()
p, h = go()
carry("pill-wave", h, 200, .12, 30, .02)
carry("board-wave", h, -200, 1.2, 30, .02)
c = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), "topmost_cover.py")])
time.sleep(3)
carry("pill-cover", h, 200, .12, 30, .02)
carry("board-cover", h, -200, 1.2, 60, .008)
c.kill(); p.kill(); bg.kill()
subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
