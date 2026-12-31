#!/usr/bin/env python3
"""Runs the real Aru on a made-up Linux desktop and uses it like a person:
moves the mouse, presses keys, reads what is on screen and takes pictures.

    scripts/verify/app.py setup              install what the desktop needs (Ubuntu, once)
    scripts/verify/app.py start [--keep]     build nothing, start the desktop and Aru as a new user
    scripts/verify/app.py panel "System"     open the notch on a panel and print what it says
    scripts/verify/app.py main "Settings"    open the main window on a section and print it
    scripts/verify/app.py read notch|main|question    print what a window says now (question: Aru asking before a change)
    scripts/verify/app.py click "Skip"       click the button, tab or switch with that name
    scripts/verify/app.py type "text"        type; `key Escape` presses a key (xdotool names)
    scripts/verify/app.py close              move the mouse away, so the notch closes
    scripts/verify/app.py shot name          picture of the whole screen
    scripts/verify/app.py set KEY VALUE      change a setting; use it before start --keep
    scripts/verify/app.py freeze 30          stop Aru dead for 30 s, as sleep does, then check it wakes
    scripts/verify/app.py leaks 40           open and close every panel 40 times, watch the memory
    scripts/verify/app.py keyring            does Aru go on while the system asks for the keyring's password?
    scripts/verify/app.py check              still running, no crash or stall in the log
    scripts/verify/app.py stop

Build first: npm run build && cargo build --features tauri/custom-protocol
--manifest-path src-tauri/Cargo.toml (a plain cargo build shows an empty window:
it looks for the dev server).

ARU_WM=bspwm (or any other window manager installed) and ARU_COMPOSITOR=none
before start try Aru on another kind of desktop; ARU_LAB and ARU_DISPLAY keep
two runs apart.

Everything lives in /tmp/aru-verify with its own home folder, so your own
Aru, Claude Code and Codex settings are never touched. What Aru shows is read
through the desktop's accessibility service, from outside: nothing in the app
is opened up for it. Exit code 1 when something is wrong.
"""

import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
LAB = Path(os.environ.get("ARU_LAB", "/tmp/aru-verify"))
HOME = LAB / "home"
DATA = HOME / ".local/share/dev.aru.app"
SHOTS = LAB / "shots"
EXE = Path(os.environ.get("ARU_EXE", REPO / "src-tauri/target/debug/aru"))
SCREEN = (1440, 900)
DISPLAY = os.environ.get("ARU_DISPLAY", ":87")  # out of the way of a real screen, or another test's
PACKAGES = (
    "libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev "
    "xvfb openbox xcompmgr xdotool x11-utils imagemagick hsetroot xclip dbus-x11 gnome-keyring libsecret-tools pulseaudio pulseaudio-utils "
    "python3-gi gir1.2-atspi-2.0 at-spi2-core tmux"
)


def fail(msg):
    print(f"FAIL  {msg}")
    sys.exit(1)


def env():
    e = {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDE", "ANTHROPIC", "CODEX"))}
    e.update(HOME=str(HOME), DISPLAY=DISPLAY, XDG_CURRENT_DESKTOP=os.environ.get("ARU_DESKTOP", "GNOME"), XDG_RUNTIME_DIR=str(LAB / "run"), RUST_BACKTRACE="1")
    for k in ("XDG_DATA_HOME", "XDG_CONFIG_HOME", "WAYLAND_DISPLAY"):
        e.pop(k, None)
    bus = LAB / "bus"
    if bus.exists():
        e["DBUS_SESSION_BUS_ADDRESS"] = bus.read_text().strip()
    return e


def sh(*args, **kw):
    return subprocess.run([str(a) for a in args], env=env(), text=True, capture_output=True, **kw).stdout.strip()


def spawn(name, *args):
    """Starts a program that outlives this one and remembers its pid."""
    with open(LAB / f"{name}.log", "a") as log:
        p = subprocess.Popen([str(a) for a in args], env=env(), stdout=log, stderr=log, stdin=subprocess.DEVNULL, start_new_session=True)
    with open(LAB / "pids", "a") as f:
        f.write(f"{p.pid} {name}\n")
    return p.pid


def pids():
    f = LAB / "pids"
    return [(int(l.split()[0]), l.split()[1]) for l in f.read_text().splitlines()] if f.exists() else []


def aru_pid():
    """Aru's own process, not its watchdog or web pages. None once it's gone."""
    pid = next((p for p, n in reversed(pids()) if n == "aru"), None)
    try:
        state = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0]
        return pid if state != "Z" else None
    except (OSError, IndexError):
        return None


def until(secs, what, fn):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.25)
    shot("failed")
    fail(f"{what}: not within {secs} s (picture: {SHOTS}/failed.png)")


# ---------------------------------------------------------------- start, stop


def setup():
    sudo = [] if os.geteuid() == 0 else ["sudo"]
    subprocess.run([*sudo, "apt-get", "update"], check=False)
    subprocess.run([*sudo, "env", "DEBIAN_FRONTEND=noninteractive", "apt-get", "install", "-y", *PACKAGES.split()], check=True)


def stop():
    for how in (signal.SIGTERM, signal.SIGKILL):
        for pid, _ in reversed(pids()):
            try:
                # Each was started in a session of its own: end all it started.
                os.killpg(pid, how)
            except ProcessLookupError:
                pass
        # Asked first: killed outright, the screen leaves its lock behind.
        time.sleep(0.7)
    (LAB / "pids").unlink(missing_ok=True)
    (LAB / "bus").unlink(missing_ok=True)


def start(keep=False):
    if not EXE.exists():
        fail(f"{EXE} isn't built (see the top of this file)")
    stop()
    if not keep:
        shutil.rmtree(HOME, ignore_errors=True)
    for d in (HOME / "Downloads", SHOTS, LAB / "run"):
        d.mkdir(parents=True, exist_ok=True)
    (LAB / "run").chmod(0o700)
    spawn("xvfb", "Xvfb", DISPLAY, "-screen", "0", f"{SCREEN[0]}x{SCREEN[1]}x24")
    until(10, "a screen", lambda: sh("xdotool", "getdisplaygeometry"))
    address = f"unix:path={LAB}/run/bus"
    (LAB / "run/bus").unlink(missing_ok=True)
    spawn("dbus", "dbus-daemon", "--session", "--nofork", f"--address={address}")
    (LAB / "bus").write_text(address)
    until(10, "a session bus", lambda: (LAB / "run/bus").exists())
    wm = os.environ.get("ARU_WM", "openbox")
    spawn(wm, wm)
    drawer = os.environ.get("ARU_COMPOSITOR", "xcompmgr")
    if drawer != "none":
        spawn(drawer, drawer)
    sh("sh", "-c", "printf verify | gnome-keyring-daemon --unlock --components=secrets")
    sh("sh", "-c", "pulseaudio --start --exit-idle-time=-1 && pactl load-module module-null-sink sink_name=verify && pactl set-default-sink verify")
    spawn("a11y", "/usr/libexec/at-spi-bus-launcher", "--launch-immediately")
    sh("gdbus", "call", "--session", "--dest", "org.a11y.Bus", "--object-path", "/org/a11y/bus", "--method", "org.freedesktop.DBus.Properties.Set", "org.a11y.Status", "IsEnabled", "<true>")
    sh("hsetroot", "-solid", "#3a6ea5")
    launch()


def launch():
    log = DATA / "aru.log"
    for old in (log, LAB / "aru.log"):
        old.unlink(missing_ok=True)
    spawn("aru", EXE)

    def up():
        if not aru_pid():
            fail(f"Aru ended while starting (last words: {LAB}/aru.log)")
        return sh("xdotool", "search", "--name", "^Aru notch$")

    until(60, "the notch window", up)
    until(30, "the notch's page", lambda: find("notch", lambda n: True))
    time.sleep(3)
    print(f"Aru is running (pid {aru_pid()}). Pictures: {SHOTS}")


# ----------------------------------------------------------- what's on screen


def atspi():
    os.environ.update({k: v for k, v in env().items() if k in ("DBUS_SESSION_BUS_ADDRESS", "DISPLAY", "XDG_RUNTIME_DIR")})
    try:
        import gi

        gi.require_version("Atspi", "2.0")
        from gi.repository import Atspi
    except (ImportError, ValueError):
        # python3-gi belongs to the system's own Python, which may not be first.
        for py in ("/usr/bin/python3.12", "/usr/bin/python3"):
            if os.path.exists(py) and os.path.realpath(py) != os.path.realpath(sys.executable) and not os.environ.get("ARU_VERIFY_PY"):
                os.execve(py, [py, *sys.argv], {**os.environ, "ARU_VERIFY_PY": "1"})
        fail("python3-gi or gir1.2-atspi-2.0 is missing: run setup")
    return Atspi


def window(which):
    """The notch, the main window, or the question Aru asks before it changes the computer."""
    desk = atspi().get_desktop(0)
    for i in range(desk.get_child_count()):
        app = desk.get_child_at_index(i)
        for j in range(app.get_child_count() if app else 0):
            w = app.get_child_at_index(j)
            name = (w.get_name() or "") if w else ""
            question = bool(w) and app.get_name() == EXE.name and w.get_role_name() in ("alert", "dialog")
            if question and which == "question":
                return w
            if not question and which != "question" and name.startswith("Aru") and (name == "Aru notch") == (which == "notch"):
                return w
    return None


def walk(node):
    yield node
    try:
        kids = [node.get_child_at_index(i) for i in range(min(node.get_child_count(), 400))]
    except Exception:  # gone since: the page redrew
        return
    for child in kids:
        if child:
            yield from walk(child)


def texts(which):
    """Every named or readable thing in a window, as (role, words, node), one
    at a time: each is a question to the page, so stop asking once found."""
    top = window(which)
    for n in walk(top) if top else ():
        try:
            role, words = n.get_role_name(), (n.get_name() or "").strip()
            t = n.get_text_iface()
            if not words and t:
                words = atspi().Text.get_text(t, 0, -1).replace("\ufffc", "").strip()
        except Exception:  # the page redrew while it was being read
            continue
        if words:
            yield role, re.sub(r"\s+", " ", words), n


def find(which, wanted):
    return next((n for n in texts(which) if wanted(n)), None)


def read(which):
    seen, lines = set(), []
    for role, words, _ in texts(which):
        if role in ("frame", "document web", "filler", "panel", "scroll pane") and words.startswith("Aru"):
            continue
        # A button and the words inside it say the same thing: once is enough.
        key = words.lower()
        if key in seen and role in ("static", "text", "label", "section", "paragraph"):
            continue
        seen.add(key)
        lines.append(f"{role}: {words}")
    return lines


def centre(node):
    r = node.get_component_iface().get_extents(atspi().CoordType.SCREEN)
    return r.x + r.width // 2, r.y + r.height // 2, r.width, r.height


PRESSABLE = ("button", "push button", "toggle button", "link", "page tab", "check box", "switch", "radio button", "menu item", "list item", "combo box", "entry", "text")


def click(name, which=None):
    def match(t):
        return t[0] in PRESSABLE and t[1].lower() == name.lower()

    def starts(t):
        return t[0] in PRESSABLE and t[1].lower().startswith(name.lower())

    def pick():
        for w in [which] if which else ["notch", "main"]:
            for how in (match, starts):
                t = find(w, how)
                if t:
                    x, y, wide, high = centre(t[2])
                    if wide > 0 and high > 0 and 0 <= x < SCREEN[0] and 0 <= y < SCREEN[1]:
                        return x, y
        return None

    x, y = until(6, f'something to click called "{name}"', pick)
    glide(x, y)
    time.sleep(0.15)
    sh("xdotool", "click", "1")
    time.sleep(0.6)


def glide(x, y):
    """A few steps, as a hand would: the notch ignores a pointer flying past."""
    now = dict(re.findall(r"(\w+)=(-?\d+)", sh("xdotool", "getmouselocation", "--shell")))
    fx, fy = int(now.get("X", 0)), int(now.get("Y", 0))
    for i in range(1, 11):
        sh("xdotool", "mousemove", fx + (x - fx) * i // 10, fy + (y - fy) * i // 10)


def is_open():
    return bool(find("notch", lambda t: t[1] == "Pin open"))


def open_notch():
    if is_open():
        return
    w = until(6, "the notch window", lambda: sh("xdotool", "search", "--name", "^Aru notch$")).splitlines()[0]
    box = dict(re.findall(r"(\w+)=(-?\d+)", sh("xdotool", "getwindowgeometry", "--shell", w)))
    glide(int(box["X"]) + int(box["WIDTH"]) // 2, int(box["Y"]) + 12)
    until(6, "the notch opening under the mouse", is_open)
    time.sleep(0.6)


def close():
    glide(SCREEN[0] - 200, SCREEN[1] - 60)
    until(6, "the notch closing when the mouse leaves", lambda: not is_open())


def panel(name, quiet=False):
    open_notch()
    click("Apps", "notch")
    click(name, "notch")
    time.sleep(0.5)
    if not quiet:
        print("\n".join(read("notch")))


def main_window(section, quiet=False):
    if not window("main"):
        # What opening Aru from the applications menu does.
        subprocess.run([str(EXE)], env=env(), capture_output=True, timeout=30)
        until(15, "the main window", lambda: find("main", lambda t: True))
        time.sleep(1.5)
    if section:
        click(section, "main")
        time.sleep(0.8)
    if not quiet:
        print("\n".join(read("main")))


def shot(name):
    SHOTS.mkdir(parents=True, exist_ok=True)
    sh("import", "-window", "root", SHOTS / f"{name}.png")
    print(f"picture: {SHOTS}/{name}.png")


def setting(key, value):
    DATA.mkdir(parents=True, exist_ok=True)
    with sqlite3.connect(DATA / "aru.db", timeout=10) as db:
        db.execute("insert into settings(key, value) values(?, ?) on conflict(key) do update set value = excluded.value", (key, value))


# ------------------------------------------------------------- does it last?


def check():
    if not aru_pid():
        fail(f"Aru isn't running (last words: {LAB}/aru.log)")
    log = (DATA / "aru.log").read_text(errors="replace") + (LAB / "aru.log").read_text(errors="replace")
    bad = [l for l in log.splitlines() if re.search(r"panic|stalled|not answering|didn't answer|unavailable", l, re.I)]
    if bad:
        fail("in the log:\n      " + "\n      ".join(bad[-8:]))
    print("PASS  running, nothing bad in the log")


def tree(pid):
    kids = [int(k) for k in Path(f"/proc/{pid}/task/{pid}/children").read_text().split()]
    return [pid, *(g for k in kids for g in tree(k))]


def memory():
    """Memory only Aru and its web pages use, in MB."""
    total = 0
    for p in tree(aru_pid()):
        try:
            total += sum(int(n) for n in re.findall(r"^Private_\w+:\s+(\d+)", Path(f"/proc/{p}/smaps_rollup").read_text(), re.M))
        except OSError:
            pass
    return total / 1024


def freeze(secs):
    """Every one of Aru's processes stops, the clock runs on, then all go on:
    what sleep looks like from inside. It can't show what a graphics driver or
    Windows itself does on waking; that needs a real laptop."""
    before = memory()
    all_of_it = tree(aru_pid())
    for p in all_of_it:
        os.kill(p, signal.SIGSTOP)
    time.sleep(secs)
    for p in all_of_it:
        os.kill(p, signal.SIGCONT)
    time.sleep(3)
    open_notch()
    panel("System", quiet=True)
    close()
    check()
    after = memory()
    print(f"      memory {before:.0f} MB before, {after:.0f} MB after")
    print(f"PASS  the notch opens and answers after {secs} s asleep")


def keyring():
    """Aru starts while the login keyring is locked, as after an automatic
    login: the system asks for its password, and whoever is away for a minute
    must find Aru still there. (It froze, and then ended itself.)"""
    os.kill(aru_pid(), signal.SIGTERM)
    until(10, "Aru to close", lambda: not aru_pid())
    with sqlite3.connect(DATA / "aru.db", timeout=10) as db:
        db.execute("insert or replace into accounts(email, added_at, color, needs_auth, kind) values('sam@example.com', 1, '#7c9cff', 0, 'imap')")
    for key in ("ical.sam@example.com", "imap.sam@example.com", "google.client"):
        sh("secret-tool", "store", "--label=made up", "service", f"dev.aru.app/{key}", "username", "default", "target", "default", "application", "rust-keyring", input="made up")
    sh("gdbus", "call", "--session", "--dest", "org.freedesktop.secrets", "--object-path", "/org/freedesktop/secrets", "--method", "org.freedesktop.Secret.Service.Lock", "['/org/freedesktop/secrets/collection/login']")
    log = DATA / "aru.log"
    log.unlink(missing_ok=True)
    spawn("aru", EXE)
    until(20, "the password window", lambda: sh("xdotool", "search", "--name", "Unlock Login Keyring"))
    time.sleep(26)  # hang.rs speaks up after 20 s
    shot("keyring")
    if not aru_pid() or "not responding" in log.read_text(errors="replace"):
        fail(f"Aru stands still behind the password window (picture: {SHOTS}/keyring.png)")
    # Every part of Aru that wants a sign-in is waiting now. The notch isn't one.
    # (It stayed shut with as many of them as the computer has processors.)
    for _ in range(3):
        close()
        open_notch()
    print("PASS  Aru goes on while the system asks for a password")


def leaks(rounds):
    open_notch()
    click("Apps", "notch")
    names = [t[1] for t in texts("notch") if t[0] in ("button", "push button")]
    names = [n for n in ("Home", "Mail", "Calendar", "Timers", "System", "Tools", "Agents", "Notes", "Weather") if n in names]
    if len(names) < 4:
        fail(f"only found these panels: {names}")
    marks = []
    for i in range(rounds):
        panel(names[i % len(names)], quiet=True)
        close()
        if i in (rounds // 3, rounds - 1):
            time.sleep(5)
            marks.append(memory())
    grew = marks[-1] - marks[0]
    line = f"memory {marks[0]:.0f} MB a third of the way in, {marks[-1]:.0f} MB after {rounds} openings"
    check()
    if grew > 40:
        fail(f"{line}: it keeps growing")
    if marks[-1] > 550:  # about 400 with the web pages painted on the processor, 700 through OpenGL without a graphics card
        fail(f"{line}: too much for a notch")
    print(f"PASS  {line}")


def run(argv):
    if not argv or argv[0] in ("-h", "--help"):
        print(__doc__)
        return
    cmd, rest = argv[0], argv[1:]
    if cmd == "setup":
        return setup()
    if cmd == "stop":
        return stop()
    if cmd == "set":
        return setting(*rest)
    LAB.mkdir(parents=True, exist_ok=True)
    atspi()  # may start this script over with another Python: before doing anything
    if cmd == "start":
        return start("--keep" in rest)
    if not aru_pid():
        fail("Aru isn't running: start it first")
    todo = {
        "panel": lambda: panel(rest[0]),
        "main": lambda: main_window(rest[0] if rest else ""),
        "read": lambda: print("\n".join(read(rest[0]))),
        "click": lambda: click(rest[0], rest[1] if len(rest) > 1 else None),
        "type": lambda: sh("xdotool", "type", "--delay", "40", rest[0]),
        "key": lambda: sh("xdotool", "key", *rest),
        "close": close,
        "shot": lambda: shot(rest[0]),
        "freeze": lambda: freeze(int(rest[0])),
        "leaks": lambda: leaks(int(rest[0])),
        "keyring": keyring,
        "check": check,
    }
    if cmd not in todo:
        fail(f"no such command: {cmd}")
    todo[cmd]()


if __name__ == "__main__":
    run(sys.argv[1:])
