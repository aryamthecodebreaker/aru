"""A plain white window for screen_tools_smoke.py: it writes down every key
and click that reaches it, so the test can tell what the ring let through.

    python scripts/ring_target.py <log file> [full]
"""

import sys
import tkinter

log = open(sys.argv[1], "w", encoding="utf-8", buffering=1)
root = tkinter.Tk()
root.title("Ring target")
root.configure(bg="white")
root.attributes("-topmost", True)
if "full" in sys.argv:
    root.attributes("-fullscreen", True)
else:
    root.geometry("700x420+120+140")
root.bind("<KeyPress>", lambda e: log.write(f"key {e.char or e.keysym}\n" if e.keysym != "Escape" else "key Escape\n"))
root.bind("<ButtonPress-1>", lambda e: log.write("click\n"))
root.after(200, root.focus_force)
root.after(120_000, root.destroy)
root.mainloop()
