#!/usr/bin/env python3
"""The real Aru handing tasks to the real T3 Code, with real clicks.

    scripts/verify/t3.py            every check
    scripts/verify/t3.py question   just the checks whose name contains that

Needs `npx` and what claude.py needs: T3 Code runs Claude Code here, and
claude.py's stand-in answers for it, so no account or key is used. T3 Code
comes from npm and lives in app.py's made-up home folder.
"""

import json
import os
import shutil
import subprocess
import sys
import threading
import time
from http.server import ThreadingHTTPServer

import app
import claude

PORT = 3899
T3_HOME = app.HOME / ".t3"
SHOP = claude.PROJECTS / "shop"


def env():
    e = {**app.env(), "T3CODE_HOME": str(T3_HOME), "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{claude.PORT}", "ANTHROPIC_API_KEY": "stand-in", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "NO_PROXY": "127.0.0.1"}
    return e


def t3(*args, **kw):
    return subprocess.run(["npx", "-y", "t3@latest", *args], env=env(), cwd=SHOP, text=True, capture_output=True, **kw)


def serve(mode):
    """T3 Code's server, with its permission setting for new threads."""
    f = T3_HOME / "userdata/settings.json"
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text(json.dumps({**(json.loads(f.read_text()) if f.exists() else {}), "defaultRuntimeMode": mode}))
    (T3_HOME / "userdata/server-runtime.json").unlink(missing_ok=True)
    e = env()
    for k in ("HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"):
        e.pop(k, None)
    exe = next((T3_HOME / "runtime/versions").glob("*/t3"))
    with open(app.LAB / "t3.log", "a") as log:
        p = subprocess.Popen([exe, "serve", "--port", str(PORT)], env=e, cwd=SHOP, stdout=log, stderr=log, stdin=subprocess.DEVNULL)
    notes = T3_HOME / "caches/claudeAgent.json"
    app.until(40, "T3 Code with Claude ready", lambda: (T3_HOME / "userdata/server-runtime.json").exists() and notes.exists() and json.loads(notes.read_text())["status"] == "ready")
    return p


def says(words):
    return any(words in t[1] for t in app.texts("notch"))


def begin(ask, *steps):
    """Write a task and press Start, in the panel."""
    app.panel("Cloud tasks", quiet=True)
    if app.find("notch", lambda t: t[1] == "T3 Code" and "button" in t[0]):
        app.click("T3 Code", "notch")
    app.click("Task", "notch")
    subprocess.run(["xclip", "-selection", "clipboard"], input=claude.steps(ask, steps), text=True, check=True, env=env(), stdout=subprocess.DEVNULL)
    app.sh("xdotool", "key", "ctrl+v")
    time.sleep(1)
    app.click("Start on this computer", "notch")
    app.until(20, f'"{ask}" among the sent ones', lambda: app.find("notch", lambda t: t[1].startswith(f"How {ask}")))


def look(ask, words, tries=10):
    for _ in range(tries):
        app.click(f"How {ask}", "notch")
        time.sleep(1)
        if says(words):
            return True
    return False


def check_closed():
    app.panel("Cloud tasks", quiet=True)
    app.click("T3 Code", "notch")
    app.until(5, "T3 Code isn't running", lambda: says("T3 Code isn't running"))


def check_task():
    """Started from the notch, done by T3 Code, its answer read in the notch."""
    begin("Add a file", "touch by-t3.txt")
    if not look("Add a file", "Done."):
        return "the notch never says it's done"
    app.shot("t3-task")
    return "" if (SHOP / "by-t3.txt").exists() else "T3 Code didn't do it"


def check_question():
    begin("Pick one", {"questions": [{"question": "Which colour?", "header": "Colour", "multiSelect": False, "options": [{"label": "Amber", "description": "warm"}, {"label": "Blue", "description": "cold"}]}]})
    if not look("Pick one", "It has a question"):
        return "the notch doesn't say it has a question"
    app.shot("t3-question")
    app.click("Message to Pick one", "notch")
    app.sh("xdotool", "type", "Amber")
    app.sh("xdotool", "key", "Return")
    app.until(10, "the answer sent", lambda: says("Message sent"))
    return "" if look("Pick one", "Done.") else "the answer didn't reach it"


def check_project():
    """The project on show stays when the place changes, and the task goes there.
    Claude Code knows `garden`; T3 Code doesn't until this task."""
    garden = claude.PROJECTS / "garden"
    garden.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "init", "-q", str(garden)], check=True)
    f = app.HOME / ".claude.json"
    d = json.loads(f.read_text()) if f.exists() else {}
    d["projects"] = {**d.get("projects", {}), str(garden): {}}
    f.write_text(json.dumps(d))
    app.panel("Cloud tasks", quiet=True)
    app.click("Claude's cloud", "notch")
    app.until(10, "garden among Claude Code's projects", lambda: app.find("notch", lambda t: t[1] == "Project"))
    app.click("Project", "notch")
    app.sh("xdotool", "type", "garden")
    app.sh("xdotool", "key", "Return")
    time.sleep(0.5)
    app.shot("t3-project-claude")
    begin("In the garden", "touch here.txt")
    wrong = "" if look("In the garden", "Done.") and (garden / "here.txt").exists() else "the task went to another project"
    app.shot("t3-project")
    return wrong


def check_agents():
    claude.agents()
    app.until(8, "Show T3 Code in Agents", lambda: app.find("notch", lambda t: t[1].startswith("Show T3 Code")))
    app.shot("t3-agents")


def check_allow():
    """T3 Code set to ask first, with Claude Code connected to Aru: Aru asks
    for it, and Claude Code inside T3 Code does what was clicked."""
    global running
    app.close()
    claude.connect()
    running.terminate()
    running.wait()
    running = serve("approval-required")
    begin("Ask first", "touch asked.txt")
    claude.asked("touch asked.txt")
    app.shot("t3-allow")
    app.click("Allow once", "notch")
    app.until(15, "the file Claude Code was allowed to make", (SHOP / "asked.txt").exists)


running = None
CHECKS = {n.removeprefix("check_"): f for n, f in list(globals().items()) if n.startswith("check_")}


def signed_in():
    """A `claude` that says it's signed in with a plan, and is the real one for
    everything else: Aru shows its cloud's projects only then."""
    here = app.LAB / "bin"
    real = shutil.which("claude", path=os.pathsep.join(d for d in os.environ["PATH"].split(os.pathsep) if d != str(here)))
    here.mkdir(parents=True, exist_ok=True)
    (here / "claude").write_text(f"""#!/bin/sh
[ "$1 $2" = "auth status" ] && echo '{{"loggedIn":true,"authMethod":"claude.ai","email":"sam@example.com"}}' && exit
exec {real} "$@"
""")
    (here / "claude").chmod(0o755)
    os.environ["PATH"] = f"{here}:{os.environ['PATH']}"


def main():
    global running
    signed_in()
    only = sys.argv[1] if len(sys.argv) > 1 else ""
    app.atspi()
    server = ThreadingHTTPServer(("127.0.0.1", claude.PORT), claude.StandIn)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    claude.go.set()
    app.start()
    SHOP.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "init", "-q", str(SHOP)], check=True)
    if t3("install").returncode:
        app.fail("T3 Code didn't install")
    if app.find("main", lambda t: t[1] == "Skip tour"):
        app.click("Skip tour", "main")
    bad = 0
    for name, run in CHECKS.items():
        if name != "closed" and not running:
            running = serve("full-access")
            if t3("project", "add", ".").returncode:
                app.fail("T3 Code took no project")
        if only not in name:
            continue
        try:
            wrong = run()
        except SystemExit:
            wrong = "see above"
        if wrong:
            app.shot(f"t3-{name}-wrong")
        try:
            app.close()
        except SystemExit:
            pass
        print(f"{'FAIL' if wrong else 'PASS'}  {name}{f'  {wrong}' if wrong else ''}", flush=True)
        bad += bool(wrong)
    if running:
        running.terminate()
        running.wait()
    app.check()
    app.stop()
    os._exit(1 if bad else 0)


if __name__ == "__main__":
    main()
