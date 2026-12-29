"""Types snippet shortcuts into a real window on a Windows desktop, with the
real mouse in between. Run by .github/workflows/notch-drag-smoke.yml, after
notch_drag_smoke.py (which makes Aru's database).

    python scripts/snippets_smoke.py <path to aru.exe>
"""

import ctypes
import json
import os
import sqlite3
import subprocess
import sys
import time
import tkinter as tk
from ctypes import wintypes

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SetProcessDPIAware()
ARU = sys.argv[1]
DATA = os.path.join(os.environ["APPDATA"], "dev.aru.app")


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD), ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class _U(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("pad", ctypes.c_byte * 32)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("u", _U)]


root = tk.Tk()
root.geometry("700x300+100+300")
root.attributes("-topmost", True)
box = tk.Text(root, font=("Consolas", 16))
box.pack(fill="both", expand=True)


def pump(secs):
    end = time.time() + secs
    while time.time() < end:
        root.update()
        time.sleep(0.005)


def write(text):
    for c in text:
        for up in (0, 2):
            i = INPUT(type=1)
            i.u.ki = KEYBDINPUT(0, ord(c), 4 | up, 0, 0)
            user32.SendInput(1, ctypes.byref(i), ctypes.sizeof(INPUT))
        pump(0.06)


def click(index):
    """Click just before this character, as a person moving the cursor would."""
    x, y, _, h = box.bbox(index)
    user32.SetCursorPos(box.winfo_rootx() + x + 1, box.winfo_rooty() + y + h // 2)
    pump(0.2)
    user32.mouse_event(2, 0, 0, 0, 0)
    pump(0.05)
    user32.mouse_event(4, 0, 0, 0, 0)
    pump(0.3)


results = []


def check(name, want):
    pump(1.2)
    got = box.get("1.0", "end-1c")
    results.append(got == want)
    print(f"{'PASS' if got == want else 'FAIL'}  {name}  {got!r}", flush=True)


def fresh(text):
    box.delete("1.0", "end")
    box.insert("1.0", text)
    box.mark_set("insert", "end-1c")
    pump(0.2)


subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
time.sleep(1)
db = sqlite3.connect(os.path.join(DATA, "aru.db"))
for k, v in {"snippets.on": "1", "snippets.items": json.dumps([{"trigger": ";addr", "text": "12 Example Street"}])}.items():
    db.execute("INSERT INTO settings(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value", (k, v))
db.commit()
db.close()
aru = subprocess.Popen([ARU, "--background"])
pump(12)

try:
    fresh("a")
    click("1.0")
    fresh("")
    write("to ;addr")
    check("a shortcut becomes its text", "to 12 Example Street")

    # Issue #733: this erased KEEP.
    fresh("KEEP \n")
    write(";add")
    click("1.4")
    write("r")
    check("a click halfway leaves the other text alone", "KEEPr \n;add")

    fresh("")
    write("x ;addr")
    check("the next shortcut works again", "x 12 Example Street")
finally:
    aru.kill()
    subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
log = os.path.join(DATA, "aru.log")
if not all(results) and os.path.exists(log):
    print(open(log, encoding="utf-8", errors="replace").read()[-2500:])
sys.exit(0 if len(results) == 3 and all(results) else 1)
