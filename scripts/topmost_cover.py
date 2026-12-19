"""Stand-in for Numa or another notch app in tests: a nearly invisible,
always-on-top window across the top strip of the screen that takes mouse
presses and raises itself again every 200 ms.

    python scripts/topmost_cover.py
"""

import ctypes
import tkinter as tk

ctypes.windll.user32.SetProcessDPIAware()
root = tk.Tk()
root.overrideredirect(True)
w = root.winfo_screenwidth()
root.geometry(f"{w}x80+0+0")
root.attributes("-topmost", True)
# Alpha 1/255: invisible to the eye but still hit by the mouse, like a
# transparent notch window.
root.attributes("-alpha", 0.01)
root.configure(bg="black")


def lift():
    root.attributes("-topmost", True)
    root.lift()
    root.after(200, lift)


lift()
root.mainloop()
