#!/usr/bin/env python3
"""Real Claude Code asking the real Aru, answered with real clicks.

    scripts/verify/claude.py            every check
    scripts/verify/claude.py judge      just the checks whose name contains that

Needs `claude` (npm i -g @anthropic-ai/claude-code) and what app.py needs.
A stand-in for Anthropic's server on this computer hands Claude Code the
commands to ask for, so no account or key is used and nothing costs anything.
Everything runs in app.py's made-up home folder.

What it proves that unit tests can't: that Claude Code really asks Aru, that
the notch shows it, and that Claude Code then does what was clicked.
"""

import json
import os
import re
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import app

PORT = 8097
PROJECTS = app.LAB / "projects"
go = threading.Event()  # what each session waits for before its first step


class StandIn(BaseHTTPRequestHandler):
    """Answers as Claude would: one Bash command per turn, then "Done". A list
    in place of a command is files to read, all asked for at once, and a
    dict is a question for the user."""

    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])) or b"{}")
        if "count_tokens" in self.path:
            return self.send(json.dumps({"input_tokens": 1}).encode(), "application/json")
        text = json.dumps(body.get("messages", []))
        plan = re.findall(r"STEPS:([0-9a-f]+)", text)
        done = text.count('"tool_result"')
        commands = json.loads(bytes.fromhex(plan[-1])) if plan else []
        if commands and body.get("tools") and done < len(commands):
            go.wait(60)
            step = commands[done]
            calls = [("AskUserQuestion", step)] if isinstance(step, dict) else [("Read", {"file_path": f}) for f in step] if isinstance(step, list) else [("Bash", {"command": step, "description": "Verify"})]
            blocks = [({"type": "tool_use", "id": f"toolu_{time.time_ns()}{i}", "name": name, "input": {}}, {"type": "input_json_delta", "partial_json": json.dumps(given)}) for i, (name, given) in enumerate(calls)]
            why = "tool_use"
        else:
            blocks, why = [({"type": "text", "text": ""}, {"type": "text_delta", "text": "Done"})], "end_turn"
        message = {"id": f"msg_{time.time_ns()}", "type": "message", "role": "assistant", "model": body.get("model", ""), "content": [], "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}
        events = [
            {"type": "message_start", "message": message},
            *(
                e
                for i, (block, delta) in enumerate(blocks)
                for e in (
                    {"type": "content_block_start", "index": i, "content_block": block},
                    {"type": "content_block_delta", "index": i, "delta": delta},
                    {"type": "content_block_stop", "index": i},
                )
            ),
            {"type": "message_delta", "delta": {"stop_reason": why, "stop_sequence": None}, "usage": {"output_tokens": 1}},
            {"type": "message_stop"},
        ]
        self.send("".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events).encode(), "text/event-stream")

    def do_GET(self):
        self.send(b"{}", "application/json")

    def send(self, data, kind):
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(data)))
        for k, v in {"status": "allowed", "5h-utilization": "0.37", "5h-reset": int(time.time()) + 7200, "7d-utilization": "0.52", "7d-reset": int(time.time()) + 200000}.items():
            self.send_header(f"anthropic-ratelimit-unified-{k}", str(v))
        self.end_headers()
        self.wfile.write(data)


sessions = []


def steps(ask, commands):
    return f"{ask}\n\nSTEPS:{json.dumps(commands).encode().hex()}" if commands else ask


def say(p, ask, *commands):
    """One more message in a session started with `chat`."""
    p.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": steps(ask, commands)}}) + "\n")
    p.stdin.flush()


def claude(project, *commands, ask="Tidy up the build", chat=False, plan=False):
    """A Claude Code session in `project` that will ask to run `commands`.
    With `chat` it stays open and waits for what `say` tells it; with `plan`
    it is signed in with a plan instead of a key."""
    folder = PROJECTS / project
    folder.mkdir(parents=True, exist_ok=True)
    env = {**app.env(), "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{PORT}", "ANTHROPIC_API_KEY": "stand-in", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "NO_PROXY": "127.0.0.1"}
    for k in ("HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", *(["ANTHROPIC_API_KEY"] if plan else [])):
        env.pop(k, None)
    what = ["--input-format", "stream-json", "--output-format", "stream-json", "--verbose"] if chat else [steps(ask, commands)]
    p = subprocess.Popen(["claude", "-p", *what], cwd=folder, env=env, stdin=subprocess.PIPE if chat else subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    sessions.append(p)
    return p, folder


def ended(p):
    try:
        return p.communicate(timeout=40)[0]
    except subprocess.TimeoutExpired:
        return None


def agents():
    app.panel("Agents", quiet=True)


def asked(text):
    """The notch shows the whole command and offers to allow it."""
    agents()
    app.until(15, f'the notch asking about "{text}"', lambda: any(text in t[1] for t in app.texts("notch")) and app.find("notch", lambda t: t[1].startswith("Allow once")))


def rows():
    return [re.sub(r"\s*\b\d+[smh]\b", "", t[1]) for t in app.texts("notch") if t[0] == "list item" and "· Claude" in t[1]]


# ---------------------------------------------------------------- the checks


def check_allow():
    p, folder = claude("shop", "touch allowed.txt")
    go.set()
    asked("touch allowed.txt")
    if (folder / "allowed.txt").exists():
        return "it ran before anyone allowed it"
    app.shot("claude-asks")
    app.click("Allow once", "notch")
    out = ended(p)
    return "" if (folder / "allowed.txt").exists() else f"allowed, but Claude Code didn't run it: {out}"


def check_deny():
    p, folder = claude("shop", "touch denied.txt")
    go.set()
    asked("touch denied.txt")
    app.click("Deny", "notch")
    ended(p)
    return "it ran after Deny" if (folder / "denied.txt").exists() else ""


def check_same_name():
    """Two projects called api ask at once: each card says which folder it is
    for, and Allow reaches that one only."""
    go.set()
    p, a = claude("client-a/api", "touch same.txt")
    asked("touch same.txt")
    _, b = claude("client-b/api", "touch same.txt")
    app.until(20, "both folders on the cards", lambda: all(any(f"In {f}" in t[1] for t in app.texts("notch")) for f in (a, b)))
    app.shot("claude-same-name")
    # The first to ask is on top, and find() takes the first.
    app.click("Allow once", "notch")
    ended(p)
    if not (a / "same.txt").exists():
        return "allowed the first, but it didn't run"
    return "the other project ran it too" if (b / "same.txt").exists() else ""


def check_side_by_side():
    """Claude Code reads files side by side and waits for an answer to each.
    Only the last one used to show; the other was never seen."""
    files = [app.HOME / "Downloads/first.txt", app.HOME / "Downloads/second.txt"]
    for f in files:
        f.write_text("made up")
    p, _ = claude("shop", [str(f) for f in files])
    go.set()
    left = {f.name for f in files}
    while left:
        asked("/Downloads/")
        shown = " ".join(t[1] for t in app.texts("notch"))
        now = next((n for n in left if n in shown), None)
        if not now:
            return f"the notch never asked about {left}"
        app.click("Allow once", "notch")
        left.remove(now)
        time.sleep(1)  # a double click must not answer the next one
    return "" if ended(p) else "both allowed, but Claude Code still waits"


def check_bare_hook():
    """Claude Code from before hooks had "args" (2.1.100) starts plain `aru`
    for each event. That is a hook too, not someone opening Aru."""
    if app.window("main"):
        app.click("Close to tray", "main")
    event = {"session_id": "old", "cwd": str(PROJECTS / "attic"), "hook_event_name": "UserPromptSubmit", "prompt": "Dust the shelves"}
    hook = lambda e: subprocess.run([str(app.EXE)], input=json.dumps(e), env={**app.env(), "CLAUDE_PROJECT_DIR": event["cwd"]}, text=True, timeout=20)
    hook(event)
    agents()
    app.until(8, "the old one's session in the list", lambda: any("attic" in r for r in rows()))
    hook({**event, "hook_event_name": "SessionEnd"})
    return "Aru's window opened by itself" if app.window("main") else ""


def check_twins():
    """Two sessions in one project and one in another: three rows, each of
    which a person can tell from the others."""
    claude("shop", "true", ask="Fix the sign-in page")
    claude("shop", "true", ask="Write tests for the basket")
    claude("website", "true", ask="Fix the sign-in page")
    agents()
    # A session of an earlier check stays as done when it was cut off before
    # its goodbye reached Aru; it isn't one of the three.
    mine = lambda: [r for r in rows() if "Tidy up the build" not in r]
    app.until(15, "three sessions in the list", lambda: len(mine()) >= 3)
    time.sleep(1)
    seen = mine()
    app.shot("claude-twins")
    go.set()
    if len(seen) != 3:
        return f"three sessions run, the list has {seen}"
    return "" if len(set(seen)) == 3 else f"can't tell these apart: {seen}"


def check_judge_auto():
    """Judge on Auto has to answer something by itself, and never a deletion.
    Its tests once all passed while it allowed nothing Claude Code asks."""
    folder = PROJECTS / "judged"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "package.json").write_text(json.dumps({"scripts": {"test": "touch tests-ran.txt"}}))
    (folder / "keep").mkdir(exist_ok=True)
    p, _ = claude("judged", "npm test", "rm -rf keep")
    agents()
    app.until(15, "the session in the list", rows)
    app.click("Auto", "notch")
    app.click("Claude Code session", "notch")
    app.sh("xdotool", "key", "Down", "Return")
    time.sleep(0.5)
    app.click("Enable Auto", "notch")
    app.until(6, "Auto to come on", lambda: app.find("notch", lambda t: t[1].startswith("Stop Auto")))
    app.shot("judge-auto")
    go.set()
    end = time.time() + 20
    while time.time() < end and not (folder / "tests-ran.txt").exists():
        time.sleep(0.5)
    ran = (folder / "tests-ran.txt").exists()
    app.shot("judge-after")
    if not ran:
        return "Auto never allowed the project's own `npm test`"
    ended(p)
    return "" if (folder / "keep").exists() else "Auto let a folder be deleted"


def check_limits():
    """The plan's limits reach Home from a session without a status line, as
    in the Claude app. Only terminals told Aru, and Home showed dashes."""
    home = lambda: (app.panel("Home", quiet=True), " ".join(t[1] for t in app.texts("notch")))[1]
    if "Updates when you use Claude Code" not in home():
        return f"no reading yet, and Home doesn't say why: {home()}"
    app.shot("limits-before")
    login = app.HOME / ".claude/.credentials.json"
    login.write_text(json.dumps({"claudeAiOauth": {"accessToken": "stand-in", "refreshToken": "stand-in", "expiresAt": int(time.time() * 1000) + 10**9, "scopes": ["user:inference"], "subscriptionType": "max"}}))
    try:
        p, _ = claude("shop", plan=True)
        ended(p)
    finally:
        login.unlink()
    app.close()
    app.until(75, "Claude's 37% on Home", lambda: "37%" in home())  # read once a minute
    app.shot("limits-after")
    return "Home still explains a missing number" if "Updates when you use Claude Code" in home() else ""


def check_terminal_cat():
    """The switch in Settings > Dot, then Claude Code in a real terminal: the
    cat is above the prompt, cheers when a turn is done, and a session that is
    open loses it with the next message once the switch is off."""
    tmux = lambda *a: app.sh("tmux", "-L", "aru-cat", *a)
    screen = lambda: tmux("capture-pane", "-p", "-t", "cat")
    switch = lambda: (app.main_window("Settings", quiet=True), app.click("Dot", "main"), app.click("Show in the terminal", "main"))
    ears = "\u2584       \u2584"
    folder = PROJECTS / "shop"
    folder.mkdir(parents=True, exist_ok=True)
    known = app.HOME / ".claude.json"
    was = json.loads(known.read_text()) if known.exists() else {}
    known.write_text(json.dumps({**was, "hasCompletedOnboarding": True, "theme": "dark", "customApiKeyResponses": {"approved": ["stand-in"], "rejected": []}, "projects": {str(folder): {"hasTrustDialogAccepted": True}}}))
    switch()
    mod = app.HOME / ".claude/skills/aru-cat"
    app.until(5, "the cat's folder", lambda: (mod / "dot.json").exists())
    app.shot("terminal-cat-switch")
    go.set()
    env = [f"{k}={v}" for k, v in {"ANTHROPIC_BASE_URL": f"http://127.0.0.1:{PORT}", "ANTHROPIC_API_KEY": "stand-in", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "NO_PROXY": "127.0.0.1"}.items()]
    try:
        tmux("new-session", "-d", "-s", "cat", "-x", "100", "-y", "36", "-c", folder, "env", "-u", "HTTPS_PROXY", "-u", "HTTP_PROXY", *env, "claude")
        app.until(20, "the cat above the prompt", lambda: ears in screen())
        ask = lambda text: (tmux("send-keys", "-t", "cat", text), time.sleep(0.5), tmux("send-keys", "-t", "cat", "Enter"))
        ask("Sort the shelves")
        app.until(20, "the cat to cheer", lambda: re.search(r"\u2588  done", screen()))
        print(screen())
        switch()
        if mod.exists():
            return f"switched off, but {mod} is still there"
        ask("Now the window")
        app.until(20, "the cat to go", lambda: ears not in screen() and screen().count("Done") > 1)
        return ""
    finally:
        tmux("kill-server")


def check_disconnect():
    """Disconnected in Settings, then a session that was done gets more to do:
    its hooks are silent, so its own file has to say that it works again. Keep
    this one last: the others need the hooks."""
    p, _ = claude("shop", chat=True)
    say(p, "Sort the shelves", "true")
    agents()
    app.until(15, "the session to work", lambda: any("WORKING" in r for r in rows()))
    go.set()
    app.until(15, "the session to be done", lambda: any("DONE" in r for r in rows()))
    app.close()
    app.main_window("Settings", quiet=True)
    app.click("Claude Code", "main")
    app.click("Disconnect", "main")
    settings = app.HOME / ".claude/settings.json"
    app.until(8, "Aru's hooks to go", lambda: "--aru-hook" not in settings.read_text())
    app.click("Close to tray", "main")
    go.clear()
    say(p, "Now the window", "true", "true")  # the first of them is done already
    time.sleep(5)
    agents()
    app.shot("claude-disconnected")
    seen = rows()
    if not app.find("notch", lambda t: t[1] == "Connect Claude Code"):
        return "the notch still says it's connected"
    go.set()
    return "" if any("WORKING" in r for r in seen) else f"it works again, the list says {seen}"


CHECKS = {k.removeprefix("check_").replace("_", "-"): v for k, v in list(globals().items()) if k.startswith("check_")}


def connect():
    """As a new user does it: the button in Agents, which says Claude Code can
    then be answered from the notch. (Up to 0.3.42 that stayed off.)"""
    (app.HOME / ".claude").mkdir(parents=True, exist_ok=True)
    if app.find("main", lambda t: t[1] == "Skip tour"):
        app.click("Skip tour", "main")
    agents()
    app.click("Connect Claude Code", "notch")
    settings = app.HOME / ".claude/settings.json"
    app.until(8, "Aru's hooks in Claude Code's settings", lambda: settings.exists() and "--aru-hook" in settings.read_text())
    app.close()
    if "PermissionRequest" not in settings.read_text():
        app.fail("connected, but Claude Code's requests don't come to the notch")


def main():
    only = sys.argv[1] if len(sys.argv) > 1 else ""
    chosen = {n: f for n, f in CHECKS.items() if only in n}
    if not chosen:
        app.fail(f'no check matches "{only}"; there are {", ".join(CHECKS)}')
    app.atspi()
    server = ThreadingHTTPServer(("127.0.0.1", PORT), StandIn)
    server.daemon_threads = True
    server.handle_error = lambda *_: None  # a session that was ended mid-answer
    threading.Thread(target=server.serve_forever, daemon=True).start()
    app.start()
    subprocess.run(["rm", "-rf", str(PROJECTS)], check=True)
    connect()
    bad = 0
    for name, run in chosen.items():
        go.clear()
        try:
            wrong = run()
        except SystemExit:
            wrong = "see above"
        go.set()
        for p in sessions:
            p.kill()
            p.wait()
        sessions.clear()
        try:
            app.close()
        except SystemExit:
            pass
        print(f"{'FAIL' if wrong else 'PASS'}  {name}{f'  {wrong}' if wrong else ''}", flush=True)
        bad += bool(wrong)
    app.check()
    app.stop()
    print(f"\n{len(chosen) - bad}/{len(chosen)} passed")
    os._exit(1 if bad else 0)


if __name__ == "__main__":
    main()
