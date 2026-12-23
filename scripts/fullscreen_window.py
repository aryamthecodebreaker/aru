"""Stand-in for a full-screen video or game in tests: a plain magenta window
over the whole screen, brought to the front.

    python scripts/fullscreen_window.py [topmost]

With `topmost` it is always-on-top as well, and stacks itself above the notch
when it opens, as some players and games do.
"""

import ctypes
import sys
import tkinter as tk

user32 = ctypes.windll.user32
user32.SetProcessDPIAware()
root = tk.Tk()
root.overrideredirect(True)
root.geometry(f"{root.winfo_screenwidth()}x{root.winfo_screenheight()}+0+0")
root.configure(bg="#ff00ff")
root.attributes("-topmost", "topmost" in sys.argv)


def front():
    # A tap on Alt lets a background process take the foreground.
    user32.keybd_event(0x12, 0, 0, 0)
    user32.keybd_event(0x12, 0, 2, 0)
    root.lift()
    root.focus_force()
    user32.SetForegroundWindow(user32.GetAncestor(root.winfo_id(), 2))


root.after(300, front)
root.mainloop()
