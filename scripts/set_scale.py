"""Set the display scale of the screen whose top-left corner is at (x, y).

    python scripts/set_scale.py <x> <y> <steps up from the recommended scale>

Windows has no public call for this. Its Settings app uses the two
DisplayConfig requests below (-3 reads, -4 writes), and so does this. Only
for test machines.
"""

import ctypes
import sys
from ctypes import wintypes

user32 = ctypes.WinDLL("user32")
X, Y, STEP = (int(a) for a in sys.argv[1:4])


class LUID(ctypes.Structure):
    _fields_ = [("lo", wintypes.DWORD), ("hi", wintypes.LONG)]


class Header(ctypes.Structure):
    _fields_ = [("type", ctypes.c_int), ("size", wintypes.UINT), ("adapter", LUID), ("id", wintypes.UINT)]


class Get(ctypes.Structure):
    _fields_ = [("h", Header), ("lo", ctypes.c_int), ("cur", ctypes.c_int), ("hi", ctypes.c_int)]


class Set(ctypes.Structure):
    _fields_ = [("h", Header), ("rel", ctypes.c_int)]


np, nm = wintypes.UINT(), wintypes.UINT()
user32.GetDisplayConfigBufferSizes(2, ctypes.byref(np), ctypes.byref(nm))
paths = (ctypes.c_byte * (72 * np.value))()  # DISPLAYCONFIG_PATH_INFO
modes = (ctypes.c_byte * (64 * nm.value))()  # DISPLAYCONFIG_MODE_INFO
if user32.QueryDisplayConfig(2, ctypes.byref(np), paths, ctypes.byref(nm), modes, None):
    sys.exit("QueryDisplayConfig failed")
for i in range(nm.value):
    raw = bytes(modes)[64 * i : 64 * (i + 1)]
    kind, ident, lo, hi = (int.from_bytes(raw[k : k + 4], "little", signed=k == 12) for k in (0, 4, 8, 12))
    # A source mode: width, height, pixel format, then its place.
    x, y = (int.from_bytes(raw[k : k + 4], "little", signed=True) for k in (28, 32))
    if kind != 1 or (x, y) != (X, Y):
        continue
    g = Get(Header(-3, ctypes.sizeof(Get), LUID(lo, hi), ident))
    print("read", user32.DisplayConfigGetDeviceInfo(ctypes.byref(g)), "range", g.lo, g.cur, g.hi)
    s = Set(Header(-4, ctypes.sizeof(Set), LUID(lo, hi), ident), min(g.hi, STEP))
    r = user32.DisplayConfigSetDeviceInfo(ctypes.byref(s))
    print("set", s.rel, "->", r)
    sys.exit(1 if r or s.rel == g.cur else 0)
sys.exit("no screen there")
