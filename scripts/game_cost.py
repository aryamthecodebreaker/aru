"""What Aru costs while a full-screen app is in front, on a real Windows
desktop (a CI runner). Counts processor cycles, not the 15.6 ms ticks Task
Manager goes by, which miss most of a short wake-up.

    python scripts/game_cost.py <path to aru.exe> [label] [seconds per case]

Prints one line per case (per cent of one core, for aru.exe and its web
pages) and the busiest threads of aru.exe.
"""

import ctypes
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from ctypes import wintypes

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SetProcessDPIAware()
H, D = wintypes.HANDLE, wintypes.DWORD
for name, args, res in [
    ("OpenProcess", [D, wintypes.BOOL, D], H),
    ("OpenThread", [D, wintypes.BOOL, D], H),
    ("CloseHandle", [H], wintypes.BOOL),
    ("QueryProcessCycleTime", [H, ctypes.POINTER(ctypes.c_ulonglong)], wintypes.BOOL),
    ("QueryThreadCycleTime", [H, ctypes.POINTER(ctypes.c_ulonglong)], wintypes.BOOL),
    ("GetThreadDescription", [H, ctypes.POINTER(ctypes.c_void_p)], ctypes.c_long),
    ("CreateToolhelp32Snapshot", [D, D], H),
    ("GetCurrentThread", [], H),
    ("LocalFree", [ctypes.c_void_p], ctypes.c_void_p),
]:
    f = getattr(k32, name)
    f.argtypes, f.restype = args, res

ARU = os.path.abspath(sys.argv[1])
LABEL = sys.argv[2] if len(sys.argv) > 2 else "aru"
SECS = int(sys.argv[3]) if len(sys.argv) > 3 else 60
HERE = os.path.dirname(os.path.abspath(__file__))
DB = os.path.join(os.environ["APPDATA"], "dev.aru.app", "aru.db")


class ThreadEntry(ctypes.Structure):
    _fields_ = [("size", D), ("usage", D), ("tid", D), ("pid", D), ("base", ctypes.c_long), ("delta", ctypes.c_long), ("flags", D)]


def tree():
    """{process id: what it is} for Aru and everything it started."""
    out = subprocess.run(
        ["powershell", "-NoProfile", "-c", "Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine | ConvertTo-Json -Compress"],
        capture_output=True, text=True, errors="replace").stdout
    procs = json.loads(out)
    # The oldest aru.exe that isn't a helper is the app; the watchdog is its child.
    ids = {p["ProcessId"]: "aru" for p in procs if (p["Name"] or "").lower() == "aru.exe"}
    grew = True
    while grew:
        grew = False
        for p in procs:
            if p["ParentProcessId"] in ids and p["ProcessId"] not in ids:
                m = re.search(r"--type=(\S+)", p["CommandLine"] or "")
                ids[p["ProcessId"]] = m.group(1) if m else (p["Name"] or "?")
                grew = True
    return ids


def cycles(pid):
    h = k32.OpenProcess(0x1000, False, pid)
    n = ctypes.c_ulonglong()
    if h:
        k32.QueryProcessCycleTime(h, ctypes.byref(n))
        k32.CloseHandle(h)
    return n.value


def threads(pids):
    """{(pid, tid): (name, cycles)}"""
    snap = k32.CreateToolhelp32Snapshot(4, 0)
    e = ThreadEntry(size=ctypes.sizeof(ThreadEntry))
    got = {}
    ok = k32.Thread32First(H(snap), ctypes.byref(e))
    while ok:
        if e.pid in pids:
            h = k32.OpenThread(0x0800, False, e.tid)
            if h:
                n, p = ctypes.c_ulonglong(), ctypes.c_void_p()
                k32.QueryThreadCycleTime(h, ctypes.byref(n))
                k32.GetThreadDescription(h, ctypes.byref(p))
                got[(e.pid, e.tid)] = (ctypes.wstring_at(p.value) if p.value else "", n.value)
                if p.value:
                    k32.LocalFree(p)
                k32.CloseHandle(h)
        ok = k32.Thread32Next(H(snap), ctypes.byref(e))
    k32.CloseHandle(snap)
    return got


def cycles_a_second():
    """How many cycles one busy core does in a second here."""
    a, b = ctypes.c_ulonglong(), ctypes.c_ulonglong()
    k32.QueryThreadCycleTime(k32.GetCurrentThread(), ctypes.byref(a))
    c0 = time.thread_time()
    while time.thread_time() - c0 < 2:
        pass
    k32.QueryThreadCycleTime(k32.GetCurrentThread(), ctypes.byref(b))
    return (b.value - a.value) / (time.thread_time() - c0)


def playing():
    """Somebody is at the computer: the mouse moves, far from the notch."""
    n = 0
    while True:
        n += 1
        user32.SetCursorPos(200 + n % 2 * 40, user32.GetSystemMetrics(1) - 200)
        user32.mouse_event(1, 1, 0, 0, 0)
        time.sleep(0.5)


rows = []


def measure(case, settle=20):
    time.sleep(settle)
    ids = tree()
    arus = [p for p, what in ids.items() if what == "aru"]
    before, tb, t0 = {p: cycles(p) for p in ids}, threads(arus), time.time()
    time.sleep(SECS)
    after, ta, secs = {p: cycles(p) for p in ids}, threads(arus), time.time() - t0
    pct = lambda n: n / secs / RATE * 100
    by = {}
    for p, what in ids.items():
        by[what] = by.get(what, 0) + pct(max(0, after[p] - before[p]))
    total = sum(by.values())
    print(f"\n{LABEL} | {case}: {total:.2f}% of one core  (" + ", ".join(f"{k} {v:.2f}" for k, v in sorted(by.items(), key=lambda x: -x[1])) + ")")
    top = sorted(((pct(n - tb[k][1]), name or f"unnamed") for k, (name, n) in ta.items() if k in tb), reverse=True)[:9]
    print("    " + ", ".join(f"{n} {v:.3f}" for v, n in top if v > 0.001), flush=True)
    rows.append((case, total, by.get("aru", 0)))


def full():
    p = subprocess.Popen([sys.executable, os.path.join(HERE, "fullscreen_window.py")])
    time.sleep(6)
    return p


def close(p):
    subprocess.run(["taskkill", "/F", "/T", "/PID", str(p.pid)], capture_output=True)
    time.sleep(3)


def setting(key, value):
    db = sqlite3.connect(DB, timeout=10)
    db.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)", (key, value))
    db.commit()
    db.close()


def start():
    aru = subprocess.Popen([ARU, "--background"])
    for _ in range(90):
        h = user32.FindWindowW(None, "Aru notch")
        if h and user32.IsWindowVisible(h):
            time.sleep(30)
            return aru
        time.sleep(1)
    sys.exit("the notch window never showed")


def stop():
    subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
    time.sleep(4)


def hook(event, **more):
    ev = {"hook_event_name": event, "session_id": "game-cost", "cwd": tempfile.gettempdir(), "transcript_path": "", **more}
    subprocess.run([ARU, "--aru-hook"], input=json.dumps(ev), text=True, timeout=30, capture_output=True)


def shot(name):
    from PIL import ImageGrab
    os.makedirs("game-cost", exist_ok=True)
    ImageGrab.grab().save(os.path.join("game-cost", f"{LABEL}-{name}.png".replace(" ", "-")))


RATE = cycles_a_second()
print(f"one core: {RATE / 1e9:.2f} billion cycles a second")
threading.Thread(target=playing, daemon=True).start()
stop()
start()
measure("desktop, pill in sight", 30)
game = full()
measure("full screen")
shot("full-screen")
close(game)

hook("SessionStart", source="startup")
hook("UserPromptSubmit", prompt="hello")
hook("Notification", notification_type="permission_prompt", message="Claude needs your permission to use Bash")
time.sleep(25)
shot("agent-waiting-before")
game = full()
measure("full screen, an agent waiting")
shot("agent-waiting")
hook("SessionEnd", reason="other")
close(game)

stop()
now = int(time.time() * 1000)
setting("timers.state", json.dumps({"v": 1, "timers": [{"id": 1, "label": "Tea", "kind": "timer", "duration_ms": 5400000, "ends_at": now + 5400000, "paused_left": None, "cycles": 0}]}))
start()
shot("timer-before")
game = full()
measure("full screen, a timer running")
close(game)
stop()

with open(os.path.join(HERE, "media-session.ps1"), encoding="utf-8") as f:
    song = f.read().replace("setInterval(next, 5000)", "0")
path = os.path.join(tempfile.gettempdir(), "one-song.ps1")
with open(path, "w", encoding="utf-8-sig") as f:
    f.write(song)
start()
subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path])
measure("desktop, a song playing")
shot("song-before")
game = full()
measure("full screen, a song playing")
shot("song")
close(game)
stop()

table = f"### Aru behind a full-screen app: {LABEL}\n\n| Case | All of Aru | aru.exe alone |\n|---|---|---|\n" + "".join(f"| {c} | {t:.2f}% | {a:.2f}% |\n" for c, t, a in rows)
print("\n" + table)
if os.environ.get("GITHUB_STEP_SUMMARY"):
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
        f.write(table)
