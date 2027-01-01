"""Made-up accounts for store-switch.ps1: put in a database, listed, and a calendar for each."""
import sqlite3
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

PEOPLE = ["sam@example.com", "alex@example.com"]


class Feed(BaseHTTPRequestHandler):
    def do_GET(self):
        who = self.path.strip("/").removesuffix(".ics")
        at = [time.strftime("%Y%m%dT%H%M%SZ", time.gmtime(time.time() + s)) for s in (7200, 10800)]
        lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//t//t//EN", "BEGIN:VEVENT", f"UID:{who}", f"DTSTAMP:{at[0]}", f"DTSTART:{at[0]}", f"DTEND:{at[1]}", f"SUMMARY:Lunch of {who}", "END:VEVENT", "END:VCALENDAR", ""]
        body = "\r\n".join(lines).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/calendar")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


if sys.argv[1] == "serve":
    HTTPServer(("127.0.0.1", 8123), Feed).serve_forever()
db = sqlite3.connect(sys.argv[2])
if sys.argv[1] == "seed":
    for p in PEOPLE:
        db.execute("INSERT INTO accounts(email, added_at, color, kind) VALUES (?, ?, '#5aa9ff', 'imap')", (p, int(time.time())))
    db.execute("INSERT INTO notes(body, pinned, updated) VALUES ('A quick note of sam', 0, ?)", (int(time.time()),))
    db.commit()
for table in ("accounts", "notes", "transactions"):
    print(f"  {table}:", db.execute(f"SELECT * FROM {table}").fetchall())
db.close()
