"""Uses Astra's changes on a real Mac desktop: real clicks and keys, words found on screen."""
import http.server, os, sqlite3, stat, subprocess, sys, threading, time, json, base64, re
sys.argv = ["x", sys.argv[1], sys.argv[2]]
src = open("scripts/verify/mac-tools.py").read().split("\nresults = []")[0]
exec(compile(src, "mac-tools", "exec"))
bad = 0
def check(n, ok, more=""):
    global bad; bad += not ok; print("PASS" if ok else "FAIL", n, more, flush=True)
cg.CGDisplayPixelsHigh.restype = ctypes.c_size_t
cg.CGEventKeyboardSetUnicodeString.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_wchar_p]
def typ(s):
    for ch in s:
        for d in (True, False):
            e = cg.CGEventCreateKeyboardEvent(SRC, 0, d); cg.CGEventKeyboardSetUnicodeString(e, 1, ch); cg.CGEventPost(0, e); time.sleep(.02)
W = cg.CGDisplayPixelsWide(cg.CGMainDisplayID())
def look(words):
    subprocess.run(["screencapture", "-x", "/tmp/now.png"]); r = subprocess.run(["/tmp/mac-find", "/tmp/now.png", words], capture_output=True, text=True)
    return ([int(v) for v in r.stdout.split()] if r.returncode == 0 else None), r.stderr
def tap(words, tries=5):
    for _ in range(tries):
        at, why = look(words)
        if at: click(*at); time.sleep(.7); return True
        time.sleep(.7)
    check(f'"{words}" on screen', False, why[:700]); shot("no-" + re.sub(r"\W+", "-", words)); return False
H_ = cg.CGDisplayPixelsHigh(cg.CGMainDisplayID())
def at(fx, fy): click(fx * W, fy * H_); time.sleep(1.2); return True
def seen(words): return look(words)[0] is not None
def hover(x, y):
    for i in range(8): mouse(5, x + i, y); time.sleep(.05)
def board(): hover(W / 2 - 4, 10); time.sleep(2)
def away(): hover(W / 2, 850 if W > 1400 else 700); time.sleep(1.5)
hits = []
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s): hits.append(s.path); s.send_response(200); s.send_header("Content-Type", "image/png"); s.end_headers(); s.wfile.write(base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAYAAACNMs+9AAAAFUlEQVR42mNk+M9Qz0AEYBxVSF+FABJADveWkH6oAAAAAElFTkSuQmCC"))
    def log_message(s, *a): pass
threading.Thread(target=http.server.HTTPServer(("127.0.0.1", 8799), H).serve_forever, daemon=True).start()
V = os.path.expanduser("~/vault"); os.makedirs(V, exist_ok=True)
open(V + "/Trip.md", "w").write("# Trip\n\n![a](http://127.0.0.1:8799/a.png)\n\n> ```\n> - [ ] sample\n\n- [ ] book train\n- [ ] pack bag\n")
def launch(): p = subprocess.Popen([ARU]); time.sleep(14); return p
def end(p): p.terminate(); time.sleep(3)
mode = lambda p: oct(stat.S_IMODE(os.stat(p).st_mode))
p = launch(); shot("0-first"); check("data folder private, new", mode(DATA) == "0o700", mode(DATA)); key(ESC); time.sleep(1); end(p)
os.chmod(DATA, 0o755)
db = sqlite3.connect(DATA + "/aru.db"); now = int(time.time())
for k, v in {"vault.roots": json.dumps([V]), "tour.done": "1", "ticker.items": '["meeting"]'}.items(): db.execute("insert or replace into settings values(?,?)", (k, v))
db.execute("insert into my_events(title,start,end,notes,updated) values('Quick sync',?,?,'Join: https://us02web.zoom.us/j/123456?pwd=Ab (bring notes)',?)", (now - 600, now + 2400, now)); db.commit(); db.close()
p = launch(); check("data folder private, old install", mode(DATA) == "0o700", mode(DATA)); shot("1-start")
subprocess.run(["open", "-a", "Aru"]) ; time.sleep(3); key(ESC); time.sleep(1); shot("2-main")
if at(.057, .855):
    if tap("Search"):
        typ("colour wave"); time.sleep(.8); shot("3-search"); key(RETURN); time.sleep(1); shot("4-found")
        v = sqlite3.connect(DATA + "/aru.db").execute("select value from settings where key='notch.wave'").fetchall(); check("Enter only jumps", v in ([], [("0",)]), v)
        key(ESC); time.sleep(.5); tap("Search"); typ("gmail"); time.sleep(.8); shot("5-gmail"); check("gmail finds sign-in", seen("Sign in with Google"))
        key(0, COMMAND); typ("quit"); time.sleep(.6); key(RETURN); time.sleep(2); check("Enter on Quit doesn't quit", p.poll() is None); key(ESC)
if at(.057, .34):
    if tap("Trip"):
        time.sleep(1); shot("6-vault"); check("no picture asked for", hits == [], hits)
        if tap("Show images"): time.sleep(1); shot("7-shown"); check("picture shown", "/a.png" in hits, hits)
        if tap("Edit") and tap("Read"): time.sleep(.5); check("still shown after editing", not seen("Show images"))
key(13, COMMAND); time.sleep(1); shot("8-pill")
board(); shot("9-home"); check("Home says what's left", seen("left")); check("Home offers Join", seen("Join"))
hover(*(look("Apps")[0] or (W/2, 60)))
if tap("Apps") and tap("Notes"):
    if tap("New note"): typ("buy milk"); tap("Add note"); time.sleep(.5); tap("buy milk"); typ(" and tea"); time.sleep(.5); shot("10-note"); tap("Save"); time.sleep(.5); shot("11-note")
    n = sqlite3.connect(DATA + "/aru.db").execute("select body from notes").fetchall(); check("typing after clicking a note", n == [("buy milk and tea",)], n)
if tap("Apps") and tap("Timers"):
    if at(.523, .192): time.sleep(3.2); shot("12-watch"); at(.523, .192); shot("13-paused")
away(); check("still running", p.poll() is None); end(p); shot("14-end")
print(open(DATA + "/aru.log").read()[-2500:]); print(bad, "failed"); sys.exit(bool(bad))
