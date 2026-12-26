#!/bin/bash
# Uses the Linux tools in the real Aru, as a person would, and fails if one
# doesn't do its job. Build Aru first (see app.py).
#
#   scripts/verify/linux-tools.sh                 Openbox with a compositor
#   scripts/verify/linux-tools.sh bspwm none      another window manager, no compositor
#
# Needs what `app.py setup` installs, and xterm. Pictures land in the shots
# folder app.py prints. To run several at once, give each its own ARU_LAB and
# ARU_DISPLAY.
cd "$(dirname "$0")/../.."
export ARU_WM=${1:-openbox} ARU_COMPOSITOR=${2:-xcompmgr} ARU_LAB=${ARU_LAB:-/tmp/aru-verify}
export ARU_DISPLAY=${ARU_DISPLAY:-:87}; export DISPLAY=$ARU_DISPLAY
app() { python3 scripts/verify/app.py "$@"; }
bad=0
ok() { echo "PASS  $1"; }
fail() { echo "FAIL  $1"; bad=1; }
clip() { timeout 3 xclip -o -selection clipboard 2>/dev/null; }
shot() { import -window root "$ARU_LAB/shots/tool-$1.png"; }
# A person holds a key for a moment.
tap() { xdotool keydown "$1"; sleep .06; xdotool keyup "$1"; sleep .1; }
tool() { # group, tool
  app panel Tools >"$ARU_LAB/panel.txt"
  grep -q '^push button: All tools' "$ARU_LAB/panel.txt" && app click "All tools" notch
  app click "$1" notch; app click "$2" notch
}
left() { xdotool search --name '^Aru overlay$' >/dev/null 2>&1; }
marks() { xwininfo -root -tree | grep -c '"Aru pointer mark"'; }

app start || exit 1
app click "Skip tour" main
# An app that writes down what it is typed.
typed=$ARU_LAB/typed; rm -f "$typed"
xterm -geometry 80x16+500+500 -e "cat > $typed" & xterm=$!
sleep 1.5; xdotool mousemove 900 620 click 1; sleep .4

echo -n none | xclip -selection clipboard
tool Screen "Colour picker"; xdotool mousemove 899 621; sleep .6; shot colour
# The pill has grown to show the colour, and isn't cut off.
app read notch | grep -q '#FFFFFF' && ok "the notch says the colour" || fail "the notch doesn't say the colour"
xdotool click 1; sleep .6
[ "$(clip)" = "#FFFFFF" ] && ok "colour picker copies the colour" || fail "colour picker copied \"$(clip)\""

tool Screen "Screen ruler"; app click "Measure now" notch; sleep 1.2
xdotool mousemove 900 620; sleep .4; shot ruler; xdotool click 1; sleep .4
[[ "$(clip)" =~ ^[0-9]+\ ×\ [0-9]+$ ]] && ok "ruler copies the size ($(clip))" || fail "ruler copied \"$(clip)\""
tap Escape; sleep .6
left && fail "the ruler stays after Esc" || ok "Esc ends the ruler"
xdotool type abc; xdotool key Return; sleep .4
[ "$(cat "$typed")" = abc ] && ok "the app before gets the keyboard back" || fail "the app before got \"$(cat "$typed")\""

tool Screen "Zoom & draw"; app click "Zoom now" notch; sleep 1.2
xdotool mousemove 700 500; sleep .1; xdotool mousedown 1; for x in 750 800 850; do xdotool mousemove $x 560; sleep .05; done; xdotool mouseup 1
sleep .2; xdotool key ctrl+c; sleep 1; shot zoom
timeout 3 xclip -o -selection clipboard -t image/png 2>/dev/null | file - | grep -q PNG && ok "zoom copies the picture" || fail "zoom copied no picture"
xdotool click 3; sleep .8
left && fail "zoom stays after a right-click" || ok "a right-click ends zoom"

tool Keys "Mouse helpers"
[ "$(marks)" = 0 ] || fail "there are marks before anything is on"
app click "Crosshairs" notch; sleep .5
[ "$(marks)" = 4 ] && ok "crosshairs are there" || fail "crosshairs: $(marks) lines instead of 4"
app click "Crosshairs" notch; sleep .5
[ "$(marks)" = 0 ] && ok "crosshairs are gone" || fail "crosshairs stay after switching off"
app click "Click rings" notch; app click "Find my pointer" notch; app click "Wrap around the edges" notch
xdotool mousemove 900 620; sleep 1; xdotool mousedown 1; sleep .15; n=$(marks); shot ring; xdotool mouseup 1; sleep .8
[ "$n" -ge 1 ] && ok "a click has a ring" || fail "a click has no ring"
[ "$(marks)" = 0 ] || fail "the click's ring stays"
tap Control_L; tap Control_L; sleep .3; n=$(marks); shot spotlight
[ "$n" -ge 1 ] && ok "Ctrl twice shows the pointer" || fail "Ctrl twice does nothing"
tap Escape; sleep .4
xdotool mousemove 5 500; for _ in 1 2 3 4 5; do xdotool mousemove_relative -- -3 0; sleep .05; done; sleep .3
eval "$(xdotool getmouselocation --shell)"; [ "$X" -gt 1000 ] && ok "the pointer wraps around" || fail "the pointer stays at $X"

app check || bad=1
kill $xterm 2>/dev/null; app stop
exit $bad
