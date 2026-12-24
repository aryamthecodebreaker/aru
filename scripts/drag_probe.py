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

import json, urllib.request, winreg
k = winreg.CreateKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments")
winreg.SetValueEx(k, "aru.exe", 0, winreg.REG_SZ, "--remote-debugging-port=9222")
JS = """(()=>{const e=document.querySelector('.hang');const c=getComputedStyle(e);return JSON.stringify([e.className,e.style.cssText,c.opacity,c.translate,e.querySelector('.shell').getBoundingClientRect(),innerWidth,innerHeight,document.visibilityState,devicePixelRatio])})()"""

def look(name, h):
    ex = user32.GetWindowLongW(h, -20) & 0xffffffff
    c = wintypes.DWORD(); ctypes.windll.dwmapi.DwmGetWindowAttribute(h, 14, ctypes.byref(c), 4)
    print(name, "visible", user32.IsWindowVisible(h), "exstyle", hex(ex), "cloaked", c.value)
    order, w = [], user32.GetTopWindow(0)
    while w and len(order) < 400:
        order.append(w); w = user32.GetWindow(w, 2)
    print(name, "above it", [(lambda b: (user32.GetWindowTextW(x, b, 99), b.value)[1])(ctypes.create_unicode_buffer(99)) for x in order[:order.index(h)] if user32.IsWindowVisible(x)])
    try:
        import websocket
        for t in json.load(urllib.request.urlopen("http://127.0.0.1:9222/json", timeout=5)):
            if "notch" not in t["url"] and "w=" not in t["url"]: continue
            ws = websocket.create_connection(t["webSocketDebuggerUrl"], timeout=8, suppress_origin=True)
            ws.send(json.dumps({"id": 1, "method": "Runtime.evaluate", "params": {"expression": JS}}))
            print(name, "page", t["url"], json.loads(ws.recv())["result"]["result"].get("value"), flush=True)
            ws.close()
    except Exception as e:
        print(name, "page?", repr(e), flush=True)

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
    look(name + " held", h)
    print(name, "held still", round(dark(im, (l + r) // 2), 2))
    button(False); time.sleep(.6); look(name + " after", h); shots.append(grab()); l, t, r, b = rect(h)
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
p.kill(); bg.kill()
subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
