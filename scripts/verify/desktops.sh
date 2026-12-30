#!/bin/bash
# Uses Aru under other window managers, where the notch has to look after
# itself (src-tauri/src/linux_notch.rs), and fails if
#   - anything but the notch shows on the desktop: old frames that stay, a
#     shadow, a blurred or black block, room reserved for a bar
#   - hovering doesn't open the board, or leaving it doesn't close it
#   - the command bar doesn't get the keys, or the app before it doesn't get
#     them back
#   - "Stay on top of full screen", switched on from Home, doesn't keep the
#     pill over a full-screen app, takes the app's keys, or opens without a click
#
#   scripts/verify/desktops.sh Aru.AppImage           every one installed here
#   scripts/verify/desktops.sh Aru.AppImage bspwm+rice
#
# Needs Xvfb, dbus, xdotool, ImageMagick, feh and xterm, and any of bspwm, i3,
# openbox, xfwm4, kwin_x11, metacity, marco, cinnamon and picom. Pictures land in /tmp/aru-desktops.
exe=$(realpath "$1"); shift
out=/tmp/aru-desktops; mkdir -p $out
export LANG=C.UTF-8 LC_ALL=C.UTF-8 XDG_SESSION_TYPE=x11 APPIMAGE_EXTRACT_AND_RUN=1 LIBGL_ALWAYS_SOFTWARE=1 DISPLAY=${ARU_DISPLAY:-:96}
unset WAYLAND_DISPLAY XAUTHORITY
bad=0
has() { command -v "$1" >/dev/null; }
im() { if has magick; then magick "$@"; else convert "$@"; fi; }
shot() { if has magick; then magick import -window root "$1"; else import -window root "$1"; fi; }
fail() { echo "FAIL  $name: $1"; bad=1; }

# How many pixels of a part of the screen aren't the full-screen app's magenta.
notch() { im "$1" -crop "$2" +repage -fuzz 5% -fill black +opaque '#ff00ff' -fill white -opaque '#ff00ff' -negate -colorspace Gray -format '%[fx:round(mean*w*h)]' info:; }

# How many pixels differ from the empty desktop in a part of the screen.
changed() { im "$1" "$out/$name-0-before.png" -compose difference -composite -crop "$2" +repage -colorspace Gray -threshold 4% -format '%[fx:round(mean*w*h)]' info:; }

over() {
  leave() { for y in 150 400 520 640 740; do xdotool mousemove 1200 $y; sleep .05; done; sleep 2; }
  point() { xdotool mousemove 341 80; sleep .2; xdotool mousemove 341 14; sleep .2; xdotool mousemove 341 11; sleep 2; }
  # Clicked, as some desktops don't give a window that opens itself the keys.
  full() { xterm -fullscreen +sb -bg '#ff00ff' -fg '#ff00ff' -cr '#ff00ff' -bw 0 -e "cat > $lab/movie" & movie=$!; sleep 2; xdotool mousemove 1200 700 click 1; sleep 4; }
  point; xdotool mousemove 560 409; sleep .3; shot "$out/$name-6-home.png"; leave
  full; shot "$out/$name-7-tucked.png"
  [ "$(notch "$out/$name-7-tucked.png" 200x24+241+0)" -lt 100 ] || fail "the pill didn't tuck away under a full-screen app"
  kill $movie; sleep 2
  point; xdotool mousemove 560 409; sleep .3; xdotool click 1; sleep .5; leave
  full; xdotool type --delay 40 "film"; sleep .3; shot "$out/$name-7-over.png"
  [ "$(notch "$out/$name-7-over.png" 200x24+241+0)" -gt 2000 ] || fail "the pill isn't over a full-screen app"
  # Where Aru's window is. (Arch's Xvfb has a 1280 wide screen and black beside it.)
  rest=$(notch "$out/$name-7-over.png" 1200x480+0+60)
  [ "$rest" -lt 200 ] || fail "more than the pill shows over a full-screen app ($rest pixels)"
  point; shot "$out/$name-8-rest.png"
  [ "$(notch "$out/$name-8-rest.png" 700x300+20+60)" -lt 5000 ] || fail "resting on the pill opened the board over a full-screen app"
  xdotool click 1; sleep 2; shot "$out/$name-8-click.png"
  [ "$(notch "$out/$name-8-click.png" 700x300+20+60)" -gt 90000 ] || fail "a click didn't open the board over a full-screen app"
  leave; sleep 2; shot "$out/$name-8-left.png"
  [ "$(notch "$out/$name-8-left.png" 200x24+241+0)" -gt 2000 ] || fail "the pill went once the board closed over a full-screen app"
  xdotool key --clearmodifiers "${key:-alt+space}"; sleep 1.8
  xdotool type --delay 40 "12*12"; sleep .8; shot "$out/$name-8-bar.png"
  [ "$(notch "$out/$name-8-bar.png" 700x60+20+60)" -gt 20000 ] || fail "the command bar didn't open over a full-screen app"
  xdotool key Escape; sleep .5; xdotool key Escape; sleep 3
  xdotool type --delay 40 "goeson"; xdotool key Return; sleep .5
  [ "$(cat "$lab/movie")" = "filmgoeson" ] || fail "the full-screen app lost its keys: it got \"$(cat "$lab/movie")\""
  kill $movie; sleep 4; shot "$out/$name-9-done.png"
  [ "$(changed "$out/$name-9-done.png" 200x24+241+0)" -gt 2000 ] || fail "no pill after the full-screen app closed"
}

try() {
  name=$1; wm=${1%%+*}; look=${1#*+}; [ "$look" = "$1" ] && look=""
  has "$wm" || { echo "skip  $name: no $wm here"; return; }
  [ -z "$look" ] || has picom || { echo "skip  $name: no picom here"; return; }
  lab=$(mktemp -d); pids=()
  export HOME=$lab/home XDG_RUNTIME_DIR=$lab/run XDG_CURRENT_DESKTOP=$wm; unset XDG_CONFIG_HOME XDG_DATA_HOME
  mkdir -p "$HOME"/.config/{i3,bspwm} "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
  echo 'font pango:monospace 9' > "$HOME/.config/i3/config"
  printf '#!/bin/sh\nbspc monitor -d I\nbspc config border_width 0\n' > "$HOME/.config/bspwm/bspwmrc"; chmod +x "$HOME/.config/bspwm/bspwmrc"
  # What people's picom does to every window it isn't told to leave alone.
  echo 'backend = "xrender"; shadow = true; shadow-radius = 12; corner-radius = 10; blur-background = true; blur: { method = "gaussian"; size = 15; deviation = 6.0; };' > "$lab/rice.conf"
  echo 'backend = "xrender";' | tee "$lab/plain.conf" "$lab/nvidia.conf" > "$lab/large.conf"
  # Text a quarter larger, as people with sharp or far-away screens set it.
  unset GDK_DPI_SCALE; [ "$look" != large ] || export GDK_DPI_SCALE=1.25
  # What guides for NVIDIA cards have people set for every app.
  unset ${!WEBKIT_DISABLE_*}; [ "$look" != nvidia ] || export WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1
  Xvfb $DISPLAY -screen 0 1366x768x24 >/dev/null 2>&1 & pids+=($!)
  export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
  dbus-daemon --session --nofork --address="$DBUS_SESSION_BUS_ADDRESS" >/dev/null 2>&1 & pids+=($!)
  sleep 1
  "$wm" >"$lab/wm.log" 2>&1 & pids+=($!)
  if [ "$wm" = cinnamon ]; then sleep 15; else sleep 1.5; fi
  if [ -n "$look" ]; then picom --config "$lab/$look.conf" >"$lab/picom.log" 2>&1 & pids+=($!); fi
  im -size 1366x768 pattern:checkerboard "$lab/bg.png"; feh --no-fehbg --bg-center "$lab/bg.png"
  # An app that writes down what it is typed. Tiled, it fills the screen.
  xterm -geometry 60x12+100+430 -e "cat > $lab/typed" & pids+=($!)
  xdotool mousemove 900 700; sleep 1.5
  xdotool mousemove 300 520 click 1; sleep .5; xdotool mousemove 1200 740; sleep .5
  shot "$out/$name-0-before.png"

  setsid "$exe" --background >"$lab/out.log" 2>&1 & aru=$!
  log=$HOME/.local/share/dev.aru.app/aru.log
  for _ in $(seq 60); do grep -qs "started in" "$log" && break; sleep 1; done
  sleep 3
  shot "$out/$name-1-pill.png"
  # In those ways of drawing a second board shows behind the one that opens,
  # for too short a time to catch in a picture. (Without OpenGL ES there is no
  # other way.)
  page=$(pgrep -g $aru -f WebKitWebProcess | head -1)
  /sbin/ldconfig -p | grep -q libGLESv2.so.2 && tr '\0' '\n' < "/proc/$page/environ" | grep "^WEBKIT_DISABLE" && fail "the page doesn't clear old pictures"
  # The pill is at the top, a quarter of the way along.
  [ "$(changed "$out/$name-1-pill.png" 200x24+241+0)" -gt 2000 ] || fail "no pill"
  rest=$(changed "$out/$name-1-pill.png" 1366x350+0+60)
  [ "$rest" -lt 200 ] || fail "the desktop changed under the pill ($rest pixels)"
  # Cut out along its own lower edge, except where it may fade out softly.
  low=32; [ "$look" != large ] || low=39
  rest=$(changed "$out/$name-1-pill.png" 200x4+241+$low)
  [ "$wm" = kwin_x11 ] || [ "$wm" = cinnamon ] || [ "$rest" -lt 20 ] || fail "a strip shows along the pill's lower edge ($rest pixels)"

  xdotool mousemove 341 80; sleep .2; xdotool mousemove 341 14; sleep .2; xdotool mousemove 341 11; sleep 2
  shot "$out/$name-2-open.png"
  [ "$(changed "$out/$name-2-open.png" 700x300+20+60)" -gt 90000 ] || fail "hovering didn't open the board"
  for y in 150 400 520 640 740; do xdotool mousemove 1200 $y; sleep .05; done; sleep 2
  shot "$out/$name-3-closed.png"
  rest=$(changed "$out/$name-3-closed.png" 1366x350+0+60)
  [ "$rest" -lt 200 ] || fail "something of the board stayed ($rest pixels)"

  key=$(sed -n 's/.*command bar shortcut: \([a-z+]*\)$/\1/p' "$log" | tail -1 | sed 's/win/super/')
  xdotool type --delay 40 "one"; sleep .3
  xdotool key --clearmodifiers "${key:-alt+space}"; sleep 1.8
  xdotool type --delay 40 "wrong"; sleep .8
  shot "$out/$name-4-bar.png"
  xdotool key Escape; sleep .5; xdotool key Escape; sleep 1.2
  xdotool type --delay 40 "two"; xdotool key Return; sleep .5
  [ "$(cat "$lab/typed")" = "onetwo" ] || fail "typing went to the wrong place: the app got \"$(cat "$lab/typed")\""
  shot "$out/$name-5-after.png"
  # Its switch is the third on Home. MATE has none: it can't work there.
  [ "$look" = large ] || [ "$wm" = marco ] || over
  grep -iE "panic|page stopped" "$log" "$lab/out.log" && fail "see the log above"
  [ $bad = 0 ] && echo "ok    $name" || { cat "$log"; tail -5 "$lab/out.log"; }
  # An AppImage runs the app as a child, so end the whole group.
  kill -- -$aru 2>/dev/null; sleep .5
  for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done
  # One of the desktop's own programs once never went, and held the job for good.
  for _ in $(seq 50); do [ -n "$(jobs -rp)" ] || break; sleep .1; done
  for p in $(jobs -rp); do
    echo "note  $name: still there 5 s after being told to stop: $(ps -o args= -p "$p")"
    [ "$p" != $aru ] || fail "Aru didn't stop when told to"
    kill -9 "$p" 2>/dev/null
  done
  wait 2>/dev/null
  rm -rf "$lab"
}

[ $# -gt 0 ] || set -- bspwm+rice bspwm+plain bspwm+nvidia bspwm i3+plain i3+large openbox+rice xfwm4 kwin_x11 metacity marco cinnamon
for d in "$@"; do try "$d"; done
exit $bad
