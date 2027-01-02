"""T3 Code's desktop app and Aru on a real Mac desktop: real clicks and keys, words found on screen."""
import glob, json, os, re, sqlite3, subprocess, sys, time
from PIL import Image
src = open("scripts/verify/mac-tools.py").read().split("\nresults = []")[0]
exec(compile(src, "mac-tools", "exec"))
bad = count = 0
def check(n, ok, more=""):
    global bad; bad += not ok; print("PASS" if ok else "FAIL", n, more, flush=True)
def pic(name):
    global count; count += 1; subprocess.run(["screencapture", "-x", f"{SHOTS}/{count:02}-{name}.png"])
cg.CGDisplayPixelsHigh.restype = ctypes.c_size_t
cg.CGEventKeyboardSetUnicodeString.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_wchar_p]
def typ(s):
    for ch in s:
        for d in (True, False):
            e = cg.CGEventCreateKeyboardEvent(SRC, 0, d); cg.CGEventKeyboardSetUnicodeString(e, 1, ch); cg.CGEventPost(0, e); time.sleep(.02)
W = cg.CGDisplayPixelsWide(cg.CGMainDisplayID())
def look(words):
    # Only the board: T3 Code's own window has some of the same words.
    subprocess.run(["screencapture", "-x", "/tmp/now.png"]); im = Image.open("/tmp/now.png").convert("RGB"); k = im.width / W
    box = (max(0, int((W / 2 - 412) * k)), 0, int((W / 2 + 412) * k), int(490 * k)); only = Image.new("RGB", im.size); only.paste(im.crop(box), box[:2]); only.save("/tmp/now.png")
    r = subprocess.run(["/tmp/mac-find", "/tmp/now.png", words], capture_output=True, text=True)
    return ([int(v) for v in r.stdout.split()] if r.returncode == 0 else None), r.stderr
class Missing(Exception): pass
def find(words, secs=10):
    end = time.time() + secs
    while True:
        at, why = look(words)
        if at: return at
        if time.time() > end: raise Missing(f'"{words}" {why[:900]}')
        quiet(); time.sleep(.5)
def tap(words, secs=10, dx=0): x, y = find(words, secs); click(x + dx, y); time.sleep(.9)
def seen(words): return look(words)[0] is not None
def hover(x, y):
    for i in range(8): mouse(5, x + i, y); time.sleep(.05)
def away(): hover(W / 2, 720); time.sleep(1.5)
def panel(name):
    key(SPACE, OPTION); time.sleep(1.5); typ(name); time.sleep(1.2); key(RETURN); time.sleep(1.5); hover(W / 2, 60)
def quiet(): subprocess.run(["killall", "UserNotificationCenter", "CoreServicesUIAgent", "Problem Reporter"], capture_output=True)
def part(name, fn):
    quiet()
    try: fn()
    except Exception as e: check(name, False, f"{type(e).__name__} {e}")
    pic(name)
HOME = os.path.expanduser("~"); T3 = HOME + "/.t3"; CLI = T3 + "/bin/t3"; SHOP = HOME + "/My shop"
os.makedirs(SHOP, exist_ok=True); subprocess.run(["git", "init", "-q", SHOP])
ENV = {**os.environ, "ANTHROPIC_BASE_URL": "http://127.0.0.1:8097", "ANTHROPIC_API_KEY": "stand-in", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "NO_PROXY": "127.0.0.1"}
subprocess.Popen(["node", "scripts/try-t3/standin.mjs"])
def until(secs, what, fn):
    end = time.time() + secs
    while time.time() < end:
        try:
            if fn(): return
        except (OSError, ValueError, KeyError): pass
        time.sleep(.5)
    raise Missing(what + ": not in time")
t3 = None
def start_t3():
    global t3
    app = next(a for a in glob.glob("/Applications/*T3*.app")); exe = next(f for f in glob.glob(app + "/Contents/MacOS/*"))
    t3 = subprocess.Popen([exe], env=ENV, stdout=open("/tmp/t3.log", "a"), stderr=subprocess.STDOUT)
    until(120, "T3 Code's desktop app with Claude ready", lambda: os.path.exists(CLI) and os.path.exists(T3 + "/userdata/server-runtime.json") and json.load(open(T3 + "/caches/claudeAgent.json"))["status"] == "ready"); time.sleep(3)
def launch(): p = subprocess.Popen([ARU]); time.sleep(14); return p
p = launch(); key(ESC); time.sleep(1); p.terminate(); time.sleep(3)
db = sqlite3.connect(DATA + "/aru.db"); db.execute("insert or replace into settings values('tour.done','1')"); db.commit(); db.close()
p = launch(); key(13, COMMAND); time.sleep(1)
def begin(ask):
    panel("Cloud tasks"); tap("Claude's cloud", dx=88); tap("What should it do"); typ(ask); time.sleep(.5); pic("written"); tap("Start"); find("See answer", 30)
def stands(words):
    tap("See answer")
    for _ in range(25):
        if seen(words): return
        tap("Look again"); time.sleep(.6)
    raise Missing(f'"{words}" never said')
subprocess.run(["defaults", "write", "com.apple.CrashReporter", "DialogType", "none"])
def not_there(): panel("Cloud tasks"); check("without T3 Code there is no switch for it", not seen("Claude's cloud")); key(ESC); away()
def t3_open():
    start_t3(); print(open(T3 + "/userdata/server-runtime.json").read(), open(CLI, errors="replace").read(1500))
    print(subprocess.run([CLI, "project", "add", SHOP], env=ENV, capture_output=True, text=True))
def task(): begin("Add a file"); stands("Done"); check("its answer is read", seen("All sorted")); check("a task is done", os.path.exists(SHOP + "/by-t3.txt"))
def question():
    begin("Pick a colour"); stands("It has a question"); pic("asked"); tap("Send another message"); typ("Amber"); key(RETURN); find("Message sent", 15); stands("Done"); check("a question is answered from the notch", True)
def front(): return subprocess.run("lsappinfo info -only name $(lsappinfo front)", shell=True, capture_output=True, text=True).stdout.strip()
def agents():
    panel("Agents"); find("Show T3 Code"); check("sessions have their names", seen("Add a file") and seen("Pick a colour")); pic("agents-list"); tap("Show T3 Code"); time.sleep(4); check("Show T3 Code brings it forward", "T3" in front(), front())
def links():
    away(); tid = json.loads(dict(sqlite3.connect(DATA + "/aru.db").execute("select key,value from settings"))["tool.cloud-tasks.sent"])[1]["id"]
    u = "t3code://app/" + open(T3 + "/userdata/environment-id").read().strip() + "/" + tid.replace(":", "%3A"); print(u, subprocess.run(["open", u], capture_output=True, text=True)); time.sleep(4)
def limits(): panel("AI usage"); find("resets in 1h", 75); check("Codex's limits come from T3 Code", seen("Codex"))
def closed():
    key(ESC); away(); t3.terminate(); time.sleep(5); panel("Cloud tasks"); find("running. Open it"); check("a closed T3 Code says so", True)
def allow():
    panel("Agents"); tap("Connect Claude Code"); until(10, "Aru's hooks", lambda: "PermissionRequest" in open(HOME + "/.claude/settings.json").read())
    f = T3 + "/userdata/settings.json"; old = json.load(open(f)) if os.path.exists(f) else {}; json.dump({**old, "defaultRuntimeMode": "approval-required"}, open(f, "w"))
    key(ESC); away(); start_t3(); begin("Ask me first"); panel("Agents"); find("Allow once", 40); pic("asks-to-allow"); check("nothing ran before Allow", not os.path.exists(SHOP + "/asked.txt"))
    tap("Allow once"); until(20, "the command that was allowed", lambda: os.path.exists(SHOP + "/asked.txt")); check("Allow reaches Claude Code inside T3 Code", True)
for name, fn in {"not-there-yet": not_there, "t3-open": t3_open, "task": task, "question": question, "agents": agents, "links": links, "limits": limits, "closed": closed, "allow": allow}.items(): part(name, fn)
check("still running", p.poll() is None); p.terminate(); t3 and t3.terminate()
print(open(DATA + "/aru.log").read()[-2500:]); print(open("/tmp/t3.log", errors="replace").read()[-2500:] if os.path.exists("/tmp/t3.log") else ""); print(bad, "failed"); os._exit(bool(bad))
