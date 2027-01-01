#!/usr/bin/env python3
"""Sign in with Google in the real app, with a stand-in for Google.

    npm run build && cargo build --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml
    python3 scripts/verify/google.py

A new user presses the button on the notch, "downloads" the key Google makes,
and signs in; then a second account; then Aru starts again; then Google signs
one account out and it signs in again from the notch's Calendar; then another is
signed out with its Inbox open. The browser and
Google's servers are made up here, so this says nothing about Google's own
pages. It needs a debug build, so the smoke test (which uses the release build)
can't run it: a release only ever talks to Google.
"""
import json
import os
import sqlite3
import sys
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit

sys.path.insert(0, str(Path(__file__).parent))
import app  # noqa: E402

tokens = []  # what each request for a token carried
apis_on = False
who = ""  # who signs in next
signed_out = set()  # whose sign-in Google no longer renews
slow = 0  # seconds Google takes over a new sign-in


class Google(BaseHTTPRequestHandler):
    def say(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        form = {k: v[0] for k, v in parse_qs(self.rfile.read(int(self.headers["Content-Length"])).decode()).items()}
        tokens.append(form)
        if "revoke" in self.path:
            return self.say(200, {})
        me = who if form["grant_type"] == "authorization_code" else form["refresh_token"].removeprefix("renew ")
        if form["grant_type"] == "refresh_token" and me in signed_out:
            return self.say(400, {"error": "invalid_grant"})
        # Google renews a sign-in only for the key it was made with.
        if form["grant_type"] == "refresh_token" and form["client_id"] != KEYS.get(me):
            return self.say(400, {"error": "unauthorized_client"})
        answer = {"access_token": me, "expires_in": 3600}
        if form["grant_type"] == "authorization_code":
            time.sleep(slow)
            KEYS[me] = form["client_id"]
            signed_out.discard(me)
            answer |= {"refresh_token": f"renew {me}", "scope": "openid https://www.googleapis.com/auth/gmail.modify https://www.googleapis.com/auth/calendar.readonly"}
        self.say(200, answer)

    def do_GET(self):
        me = self.headers.get("Authorization", "").removeprefix("Bearer ")
        if "userinfo" in self.path:
            return self.say(200, {"email": me})
        if not apis_on:
            return self.say(403, {"error": {"message": "has not been used in project", "details": [{"reason": "SERVICE_DISABLED"}]}})
        if me in signed_out:
            return self.say(401, {"error": {"message": "Invalid Credentials"}})
        if "/messages?" in self.path and me.startswith("alex"):
            return self.say(200, {"messages": [{"id": "m1"}]})
        if "/messages/m1" in self.path:
            head = [{"name": "From", "value": "Kim <kim@example.com>"}, {"name": "Subject", "value": "Hello alex"}]
            return self.say(200, {"id": "m1", "threadId": "m1", "labelIds": ["INBOX"], "snippet": "Hi", "internalDate": str(int(time.time() * 1000)), "payload": {"headers": head}})
        if "/calendarList" in self.path:
            mine = {"id": me, "summary": me, "primary": True, "selected": True, "accessRole": "owner"}
            # Someone else let sam see theirs: Google lists it with sam's own.
            theirs = {"id": "kim@example.com", "summary": "Kim's calendar", "selected": True, "accessRole": "reader"}
            return self.say(200, {"items": [mine, theirs] if me.startswith("sam") else [mine]})
        if "/calendar/v3/" in self.path:
            me = unquote(self.path.split("/calendars/")[1].split("/")[0])
            at = [time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + s)) for s in (7200, 10800)]
            return self.say(200, {"items": [{"id": f"1-{me}", "summary": f"Lunch of {me.split('@')[0]}", "start": {"dateTime": at[0]}, "end": {"dateTime": at[1]}}]})
        self.say(200, {"emailAddress": me, "items": [], "messages": [], "messagesUnread": 0})

    def log_message(self, *_):
        pass


KEYS = {}


def opened():
    f = app.LAB / "browser.log"
    return f.read_text().splitlines() if f.exists() else []


def page(what, start, after):
    """The next page Aru opens in the browser, which must start like this."""
    got = app.until(15, f"the browser opening {what}", lambda: opened()[after:])[0]
    if not got.startswith(start):
        app.fail(f"{what}: opened {got}")
    return got


def download(key):
    name = f"client_secret_{key}.json"
    (app.HOME / "Downloads" / name).write_text(json.dumps({"installed": {"client_id": key, "client_secret": "GOCSPX-made-up-secret"}}))


def allow(url, key, email):
    """Pick the account and press Allow: Google sends the browser back to Aru."""
    global who
    q = {k: v[0] for k, v in parse_qs(urlsplit(url).query).items()}
    if q["client_id"] != key:
        app.fail(f"signing in {email} with {q['client_id']}, not {key}")
    who = email
    back = urllib.request.build_opener(urllib.request.ProxyHandler({})).open(f"{q['redirect_uri']}?state={q['state']}&code=made-up", timeout=10)
    if b"Aru is connected" not in back.read():
        app.fail("the browser wasn't told that Aru is connected")


def use_key(key):
    """It may be anyone's file, so Aru asks."""
    pages = len(opened())
    on_screen("main", f"client_secret_{key}", 20)
    time.sleep(2)
    if len(opened()) != pages:
        app.fail("a key from Downloads was used without asking")
    app.click("Yes, use it", "main")


def nothing_of(email):
    if email in saved_accounts() or app.find("main", lambda t: email in t[1] and "Google" not in t[1]):
        app.fail(f"{email} was added before the person said it's theirs")


def saved_accounts():
    with sqlite3.connect(f"file:{app.DATA / 'aru.db'}?mode=ro", uri=True) as db:
        return [r[0] for r in db.execute("SELECT email FROM accounts")]


def is_mine(email, yes=True):
    """Aru's question before an account it doesn't know is saved."""
    on_screen("question", email)
    nothing_of(email)
    app.shot("google-question")
    app.click("Yes, it's mine" if yes else "No", "question")


def on_screen(which, words, secs=15):
    app.until(secs, f'"{words}" in the {which} window', lambda: app.find(which, lambda t: words in t[1]))


SETUP = "https://console.cloud.google.com/auth/overview/personal?apis=ws&clientType=desktop"
SIGN_IN = "https://accounts.google.com/"
A, B = "111-a.apps.googleusercontent.com", "222-b.apps.googleusercontent.com"


def main():
    global apis_on, slow
    app.LAB.mkdir(parents=True, exist_ok=True)
    app.atspi()  # may start this script over with another Python
    server = ThreadingHTTPServer(("127.0.0.1", 0), Google)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    bin = app.LAB / "bin"
    bin.mkdir(exist_ok=True)
    (app.LAB / "browser.log").unlink(missing_ok=True)
    (bin / "xdg-open").write_text(f'#!/bin/sh\necho "$1" >> {app.LAB}/browser.log\n')
    (bin / "xdg-open").chmod(0o755)
    os.environ.update(PATH=f"{bin}:{os.environ['PATH']}", ARU_GOOGLE_STAND_IN=f"http://127.0.0.1:{server.server_port}", NO_PROXY="127.0.0.1")
    app.start()
    try:
        # From nothing, on the notch.
        app.panel("Mail", quiet=True)
        app.shot("google-notch")
        app.click("Sign in with Google", "notch")
        page("Google's setup", SETUP, 0)
        app.close()
        on_screen("main", "Waiting for the download")
        app.shot("google-waiting")
        download(A)
        use_key(A)
        # The browser was signed in to someone else's account: say no.
        allow(page("the sign-in", SIGN_IN, 1), A, "kim@example.com")
        is_mine("kim@example.com", yes=False)
        app.until(10, "Google told to forget it", lambda: any(t.get("token") == "renew kim@example.com" for t in tokens))
        time.sleep(1)
        nothing_of("kim@example.com")
        app.click("Sign in with Google", "main")
        allow(page("the sign-in", SIGN_IN, 2), A, "sam@example.com")
        is_mine("sam@example.com")
        on_screen("main", "Google still has Gmail and Calendar switched off")
        app.close()
        app.shot("google-last-press")
        app.panel("Mail", quiet=True)
        on_screen("notch", "Turn on Gmail")
        app.close()
        app.click("Turn them on", "main")
        if "&project=111&" not in page("Gmail and Calendar's switch", "https://console.cloud.google.com/flows/enableapi", 3):
            app.fail("the page to turn on Gmail is for another project")
        apis_on = True
        app.click("Done", "main")
        on_screen("main", "sam@example.com is connected")
        app.shot("google-connected")
        print("PASS  a new user signs in from the notch")

        # A second account gets a key of its own, not the first one's file.
        app.click("Open my inbox", "main")
        app.main_window("Settings", quiet=True)
        app.click("Sign in with Google", "main")
        page("Google's setup", SETUP, 4)
        # Google's page closed: Cancel brings the button back, and it works.
        app.click("Cancel", "main")
        on_screen("main", "Sign in with Google")
        app.click("Sign in with Google", "main")
        page("Google's setup", SETUP, 5)
        time.sleep(4)
        if len(opened()) != 6:
            app.fail("the first account's key was taken for the second one")
        download(B)
        use_key(B)
        # The sign-in page closed too: open it again, or cancel and start over.
        page("the sign-in", SIGN_IN, 6)
        app.click("Open the page again", "main")
        closed = page("the sign-in again", SIGN_IN, 7)
        app.click("Cancel", "main")
        time.sleep(1)
        try:
            allow(closed, B, "alex@example.com")
            app.fail("Aru still waited after Cancel")
        except OSError:
            pass
        app.shot("google-cancelled")
        # Cancel also counts after pressing Allow, while Google is still answering.
        app.click("Sign in with Google", "main")
        slow = 5
        allow(page("the sign-in after Cancel", SIGN_IN, 8), B, "late@example.com")
        app.click("Cancel", "main")
        time.sleep(slow + 2)
        slow = 0
        if app.find("main", lambda t: "late@example.com" in t[1]):
            app.fail("the account was added after Cancel")
        app.click("Sign in with Google", "main")
        allow(page("the sign-in after a late Cancel", SIGN_IN, 9), B, "alex@example.com")
        is_mine("alex@example.com")
        on_screen("main", "alex@example.com")
        app.until(10, "the form closing", lambda: not app.find("main", lambda t: "Waiting for the download" in t[1]))
        time.sleep(1)
        app.shot("google-two")
        print("PASS  a second account signs in with its own key")

        # Started again, each renews with the key it was made with.
        os.kill(app.aru_pid(), 15)
        app.until(10, "Aru to close", lambda: not app.aru_pid())
        tokens.clear()
        app.launch()
        app.until(20, "both sign-ins renewed", lambda: {t.get("refresh_token") for t in tokens} >= {"renew sam@example.com", "renew alex@example.com"})
        for t in tokens:
            if t["client_id"] != KEYS[t["refresh_token"].removeprefix("renew ")]:
                app.fail(f"{t['refresh_token']} asked with {t['client_id']}")
        app.main_window("Settings", quiet=True)
        if app.find("main", lambda t: "signed this account out" in t[1]):
            app.fail("an account was signed out by the restart")
        print("PASS  both stay signed in after a restart")

        # Google signs one out (weekly, for a key in testing). Signing in again
        # brings its events back at once, not at the next two-minute round.
        os.kill(app.aru_pid(), 15)
        app.until(10, "Aru to close", lambda: not app.aru_pid())
        signed_out.add("sam@example.com")
        app.launch()
        app.panel("Calendar", quiet=True)
        on_screen("notch", "Google signed you out")
        on_screen("notch", "Lunch of alex")
        app.shot("google-signed-out")
        pages = len(opened())
        app.click("Sign in again", "notch")
        allow(page("the sign-in again", SIGN_IN, pages), A, "sam@example.com")
        if app.find("question", lambda t: "sam@example.com" in t[1]):
            app.fail("asked again about an account Aru knows")
        on_screen("notch", "Lunch of sam", 15)
        app.until(5, "the sign-out note to go", lambda: not app.find("notch", lambda t: "Google signed you out" in t[1]))
        app.shot("google-events-back")
        # A calendar that belongs to someone else waits to be asked for.
        if app.find("notch", lambda t: "Lunch of kim" in t[1]):
            app.fail("someone else's calendar showed up by itself")
        app.close()
        app.main_window("Calendar", quiet=True)
        if app.find("main", lambda t: "Lunch of kim" in t[1]):
            app.fail("someone else's calendar showed up by itself in the main window")
        app.click("Shared", "main")
        on_screen("main", "Lunch of kim")
        app.shot("google-shared-main")
        app.panel("Calendar", quiet=True)
        on_screen("notch", "Kim's calendar", 15)
        app.shot("google-shared-on")
        app.close()
        app.click("Shared", "main")
        app.panel("Calendar", quiet=True)
        app.until(10, "someone else's events to go", lambda: not app.find("notch", lambda t: "Lunch of kim" in t[1]))
        print("PASS  someone else's calendar shows only when asked for")
        print("PASS  signing in again brings the calendar back at once")

        # Taken away on Google's own page while the Inbox is open: the mail
        # already on screen goes at the next mail check.
        app.close()
        app.main_window("Inbox", quiet=True)
        on_screen("main", "Hello alex", 15)
        app.shot("google-inbox")
        signed_out.add("alex@example.com")
        app.until(150, "the signed-out account's mail to go", lambda: not app.find("main", lambda t: "Hello alex" in t[1]))
        on_screen("main", "Google signed Aru out")
        app.shot("google-inbox-signed-out")
        print("PASS  an open Inbox lets go of an account that was signed out")
        app.check()
    finally:
        app.stop()


if __name__ == "__main__":
    main()
