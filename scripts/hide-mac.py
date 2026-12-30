"""The shortcut that hides the notch, and full screen, in the real app on a Mac."""
import sys
exec(compile(open("scripts/try-mac.py").read().split("hits = []")[0], "try-mac", "exec"))
import json, sqlite3, urllib.request
CONTROL = 0x40000; N, H = 45, 4
def notch(): return any(w[0].lower() == "aru" and w[1] == "Aru notch" for w in windows())
def hot(code, flags): key(code, flags); time.sleep(1.2)
def put(k, v):
    with sqlite3.connect(DATA + "/aru.db", timeout=10) as db: db.execute("insert into settings(key,value) values(?,?) on conflict(key) do update set value=excluded.value", (k, v))
def start(): p = subprocess.Popen([ARU]); time.sleep(12); return p
def end(p): p.terminate(); time.sleep(3)
def full(on): key(3, CONTROL | COMMAND); time.sleep(5)
p = start(); key(ESC); time.sleep(1); print([w for w in windows() if w[0].lower() == "aru"]); check("notch there at first", notch())
hot(N, CONTROL | OPTION); check("off at first: keys do nothing", notch()); shot("s0")
end(p); put("notch.hide_key", "ctrl+alt+n"); put("agents.approve", "1"); p = start()
hot(N, CONTROL | OPTION); check("keys hide it", not notch()); shot("s1-hidden"); board(); check("pointer at the top doesn't bring it back", not notch()); away()
tok = open(DATA + "/agents.token").read().strip(); t0 = time.time()
r = urllib.request.Request("http://127.0.0.1:47615/claude", json.dumps({"hook_event_name": "PermissionRequest", "session_id": "s1", "cwd": "/tmp", "tool_name": "Bash", "tool_input": {"command": "ls -la"}, "permission_mode": "default"}).encode(), {"x-aru-token": tok, "content-type": "application/json"})
body = urllib.request.urlopen(r, timeout=100).read().decode(); check("an agent isn't kept waiting", time.time() - t0 < 3 and "behavior" not in body, time.time() - t0); time.sleep(1); check("still hidden after it asked", not notch()); shot("s2-alerts")
hot(N, CONTROL | OPTION); check("keys bring it back", notch()); board(); shot("s3-open"); hot(N, CONTROL | OPTION); check("hidden while open", not notch()); away()
subprocess.run([ARU], timeout=20); time.sleep(3); check("opening Aru again brings it back", notch()); shot("s4-again")
hot(N, CONTROL | OPTION); check("hidden before restart", not notch()); end(p); p = start(); check("a restart brings it back", notch()); end(p)
# Full screen: as it was until switched off, then out of the way.
open("/tmp/page.txt", "w").write("full screen page")
for value, name in ((None, "default"), ("0", "off")):
    if value: put("notch.over_fullscreen", value)
    p = start(); key(13, COMMAND); time.sleep(1); subprocess.run(["open", "-a", "TextEdit", "/tmp/page.txt"]); time.sleep(4); full(True); shot(f"f1-{name}-full"); print(name, "full", [w for w in windows() if w[0] in ("TextEdit", "Aru", "aru")])
    hover(W / 2 - 4, 60); hover(W / 2 - 4, 3); time.sleep(2.5); shot(f"f2-{name}-pointer"); away(); full(False); time.sleep(3); shot(f"f3-{name}-left"); check("still running", p.poll() is None); end(p)
print(open(DATA + "/aru.log").read()[-1500:]); print(bad, "failed"); sys.exit(bool(bad))
