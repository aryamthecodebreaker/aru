"""See disk.yml. Only for a throwaway Windows machine."""
import base64, ctypes, json, os, sqlite3, subprocess, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import ctypes.wintypes as w

ME = "alex@example.com"
KEY = "111-a.apps.googleusercontent.com"
DATA = Path(os.environ["APPDATA"]) / "dev.aru.app"
LOCAL = Path(os.environ["LOCALAPPDATA"]) / "dev.aru.app"
MARKS = ["Hello alex", "SnippetAlex", "SecretBodyAlex", "Lunch of alex", "PicAlex", "ShopAlex", ME, f"renew {ME}"]
asked = []


class Google(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def say(self, body, kind="application/json"):
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        if kind != "application/json":
            self.send_header("Cache-Control", "max-age=99999")
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length") or 0))
        asked.append("token")
        self.say({"access_token": ME, "expires_in": 3600})

    def do_GET(self):
        p = self.path
        asked.append(p.split("?")[0])
        if "PicAlex" in p:
            return self.say(base64.b64decode("R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7"), "image/gif")
        if "/messages/m1" in p:
            html = f"<p>SecretBodyAlex. Payment received: you paid INR 499.00 to ShopAlex. Order receipt total 499.00</p><img src='http://127.0.0.1:{self.server.server_port}/PicAlex.gif'>"
            head = [{"name": "From", "value": "ShopAlex <receipts@shopalex.example>"}, {"name": "To", "value": ME}, {"name": "Subject", "value": "Hello alex, your receipt from ShopAlex"}]
            body = {"mimeType": "text/html", "headers": head, "body": {"size": len(html), "data": base64.urlsafe_b64encode(html.encode()).decode()}}
            return self.say({"id": "m1", "threadId": "m1", "labelIds": ["INBOX"], "snippet": "SnippetAlex paid INR 499.00 to ShopAlex", "internalDate": str(int(time.time() * 1000)), "payload": body})
        if "/messages" in p:
            return self.say({"messages": [{"id": "m1", "threadId": "m1"}]})
        if "calendarList" in p:
            return self.say({"items": [{"id": ME, "summary": ME, "primary": True, "selected": True, "accessRole": "owner"}]})
        if "/events" in p:
            at = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + 3600))
            end = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + 7200))
            return self.say({"items": [{"id": "e1", "summary": "Lunch of alex", "start": {"dateTime": at}, "end": {"dateTime": end}}]})
        self.say({"id": "INBOX", "emailAddress": ME, "messagesTotal": 1, "messagesUnread": 1, "threadsUnread": 1})


def search(when):
    print("==", when, flush=True)
    for m in MARKS:
        hits = []
        for root in (DATA, LOCAL):
            for f in root.rglob("*") if root.exists() else []:
                try:
                    d = f.read_bytes() if f.is_file() else b""
                except OSError:
                    hits.append(f"(locked: {f.name})")
                    continue
                if m.encode() in d or m.encode("utf-16le") in d:
                    hits.append(str(f.relative_to(root.parent)))
        print(f"  {m}: {sorted(set(h for h in hits if 'locked' not in h)) or 'nowhere'}", flush=True)
    names = subprocess.run(["cmdkey", "/list"], capture_output=True, text=True).stdout
    print("  sign-ins:", [l.strip().split("target=")[-1] for l in names.splitlines() if "dev.aru.app" in l], flush=True)


def stop():
    subprocess.run(["taskkill", "/IM", "aru.exe"], capture_output=True)
    time.sleep(4)
    subprocess.run(["taskkill", "/F", "/IM", "aru.exe"], capture_output=True)
    time.sleep(3)


exe = str(Path(sys.argv[1]).resolve())
server = ThreadingHTTPServer(("127.0.0.1", 0), Google)
threading.Thread(target=server.serve_forever, daemon=True).start()
os.environ["ARU_GOOGLE_STAND_IN"] = f"http://127.0.0.1:{server.server_port}"
subprocess.Popen([exe])
time.sleep(25)
stop()
with sqlite3.connect(DATA / "aru.db") as db:
    db.execute("INSERT INTO accounts(email, added_at, color, needs_auth, kind) VALUES (?, ?, '#5aa9ff', 0, 'google')", (ME, int(time.time())))
class Cred(ctypes.Structure):
    _fields_ = [("Flags", w.DWORD), ("Type", w.DWORD), ("TargetName", w.LPWSTR), ("Comment", w.LPWSTR), ("LastWritten", w.FILETIME), ("Size", w.DWORD), ("Blob", ctypes.c_char_p), ("Persist", w.DWORD), ("AttributeCount", w.DWORD), ("Attributes", ctypes.c_void_p), ("TargetAlias", w.LPWSTR), ("UserName", w.LPWSTR)]


for name, value in ((f"google.rt.{ME}", f"renew {ME}"), (f"google.client.{ME}", json.dumps({"id": KEY, "secret": "made-up-secret"}))):
    blob = value.encode("utf-16le")
    c = Cred(Type=1, TargetName=f"default.dev.aru.app/{name}", UserName="default", Size=len(blob), Blob=blob, Persist=3)
    assert ctypes.windll.advapi32.CredWriteW(ctypes.byref(c), 0), ctypes.GetLastError()
subprocess.Popen([exe])
subprocess.run(["node", "scripts/verify/disk.mjs", "read"])
print("asked for:", sorted(set(asked)), flush=True)
print((DATA / "aru.log").read_text(errors="replace")[-3000:], flush=True)
stop()
search("connected and read, then closed")
subprocess.Popen([exe])
subprocess.run(["node", "scripts/verify/disk.mjs", "remove"], check=True)
stop()
search("removed in Settings, then closed")
subprocess.Popen([exe])
subprocess.run(["node", "scripts/verify/disk.mjs", "look"], check=True)
stop()
search("opened again, then closed")
