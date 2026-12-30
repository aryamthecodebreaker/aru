"""The song bar with Apple Music playing, in the real app on a Mac."""
import sys
full = open("scripts/try-mac.py").read()
head = full.split("hits = []")[0]
exec(compile(head, "try-mac", "exec"))
import wave, struct, math, json, sqlite3
def osa(s):
    r = subprocess.run(["osascript", "-e", s], capture_output=True, text=True, timeout=60); return (r.stdout + r.stderr).strip()
w = wave.open("/tmp/one.wav", "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000)
w.writeframes(b"".join(struct.pack("<h", int(800 * math.sin(i / 3))) for i in range(8000 * 200))); w.close()
subprocess.run(["afconvert", "-f", "m4af", "-d", "aac", "/tmp/one.wav", "/tmp/Long Road.m4a"])
print("open Music", osa('tell application "Music" to activate')); time.sleep(15); shot("m0-music")
print("add", osa('with timeout of 50 seconds\ntell application "Music" to play (add POSIX file "/tmp/Long Road.m4a")\nend timeout')); time.sleep(5); shot("m1-music")
st = 'tell application "Music" to return (player state as string) & "|" & (player position as string) & "|" & (duration of current track as string) & "|" & (name of current track)'
print("Music says", osa(st))
pos = lambda: float(osa('tell application "Music" to return player position').replace(",", "."))
if "playing" not in osa(st): print("no player here"); sys.exit(1)
osa('tell application "System Events" to set visible of process "Music" to false')
p = subprocess.Popen([ARU]); time.sleep(14); key(ESC); time.sleep(1); key(13, COMMAND); time.sleep(1)
shot("m2-aru"); board()
if tap("Apps") and tap("Now playing"):
    time.sleep(2); shot("m3-panel"); at0 = look("-10")[0] or look("−10")[0] or look("+10")[0]; print("skip buttons at", at0)
    a, _ = look("Long Road"); print("title at", a)
    import re as _re
    end = look("3:20")[0] or look("3:19")[0]; print("end label at", end)
    if end:
        # Two clicks tell where the bar begins; a third shows the sum is right.
        y = end[1]; right = end[0] - 22; p0 = pos()
        click(right - 60, y); time.sleep(1.5); a = pos(); click(right - 260, y); time.sleep(1.5); b = pos(); print("two clicks", p0, a, b); shot("m3-clicked")
        if a - b < 20: check("a click moves the song", False, (p0, a, b)); p.terminate(); print(open(DATA + "/aru.log").read()[-1500:]); sys.exit(1)
        ln = 200 * 200 / (a - b); left = right - 60 - ln * a / 200
        def drag(f0, f1, dy=0):
            hover(left + ln * f0 - 8, y); mouse(1, left + ln * f0, y)
            for i in range(1, 15): mouse(6, left + ln * (f0 + (f1 - f0) * i / 14), y + dy * i / 14)
            mouse(2, left + ln * f1, y + dy)
        click(left + ln * .75, y); time.sleep(1.5); v = pos(); check("click three quarters", 135 < v < 165, v); shot("m4-click")
        drag(.75, .25, 50); time.sleep(1.5); v = pos(); check("drag to a quarter", 38 < v < 65, v); shot("m5-drag")
        b = pos(); tap("+10"); time.sleep(.5); v = pos(); check("+10", b + 9 < v < b + 18, (b, v))
        click(left + ln * .5, y); time.sleep(.8); b = pos()
        for _ in range(5): key(124)
        time.sleep(1); v = pos(); check("5 right arrows", b + 5 <= v < b + 9, (b, v)); shot("m6-end")
check("still running", p.poll() is None); p.terminate(); time.sleep(2)
print(open(DATA + "/aru.log").read()[-1500:]); print(bad, "failed"); sys.exit(bool(bad))
