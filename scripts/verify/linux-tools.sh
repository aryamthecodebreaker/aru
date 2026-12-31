#!/bin/bash
# Uses the Linux tools in the real Aru, as a person would, and fails if one
# doesn't do its job. Build Aru first (see app.py).
#
#   scripts/verify/linux-tools.sh                 Openbox with a compositor
#   scripts/verify/linux-tools.sh bspwm none      another window manager, no compositor
#
# Needs what `app.py setup` installs, xterm and xprop (x11-utils),
# and tesseract-ocr for Text grab. Pictures land in the shots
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
xterm -T "First one" -geometry 80x16+500+500 -e "cat > $typed" & xterm=$!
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

# ---- the window tools, where the window manager allows them
# Is a window tool offered here?
has() { app panel Tools >"$ARU_LAB/panel.txt"; grep -q "^push button: All tools" "$ARU_LAB/panel.txt" && app click "All tools" notch; app click Windows notch; app read notch | grep -q "^push button: $1"; }
state() { xprop -id "$1" _NET_WM_STATE; }
front() { xprop -root _NET_ACTIVE_WINDOW | grep -o '0x[0-9a-f]*' | head -1; }
xterm -T "Second one" -geometry 60x12+200+600 -e cat & second=$!
sleep 1.5; one=$(printf '0x%x' "$(xdotool search --name '^First one$' | tail -1)"); two=$(printf '0x%x' "$(xdotool search --name '^Second one$' | tail -1)")

tool Windows "Window hopper"; app click "First one" notch; sleep .6
[ "$(front)" = "$one" ] && ok "window hopper brings a window forward" || fail "window hopper: $(front) is in front, not $one"

if has "Pin on top"; then
  app click "Pin on top" notch; app click "Second one" notch; sleep .5
  state "$two" | grep -q ABOVE && ok "pin on top" || fail "pin on top: $(state "$two")"
  app click "Second one" notch; sleep .5
  state "$two" | grep -q ABOVE && fail "unpinning does nothing" || ok "unpin"
else echo "skip  pin on top: not offered here"; fi

if has "Window layouts"; then
  xdotool windowactivate "$two"; sleep .4
  app click "Window layouts" notch; app click "Halves" notch; app click "2" notch; sleep .8; shot layouts
  eval "$(xdotool getwindowgeometry --shell "$two")"
  [ "$X" -ge 700 ] && [ "$WIDTH" -ge 600 ] && [ "$HEIGHT" -ge 750 ] && ok "a window fills the right half ($WIDTH × $HEIGHT at $X, $Y)" || fail "the window is $WIDTH × $HEIGHT at $X, $Y"
  # A shortcut that can't do it says why (#740).
  app click "Zone shortcuts" notch; xdotool mousemove 900 620; sleep 1.5
  xdotool key ctrl+alt+super+5; sleep .8; shot layouts-no
  app read notch | grep -q "isn't in the layout" && ok "a shortcut for a missing zone says so" || fail "a shortcut for a missing zone says nothing"
  tool Windows "App sets"; app click "Save what's open" notch; sleep 1; app click "Save set" notch
  kill $second; sleep .8
  app click "Open Set 1" notch; sleep 4; shot sets
  n=0; there=no
  for w in $(xdotool search --class '^XTerm$'); do eval "$(xdotool getwindowgeometry --shell "$w")"; n=$((n + 1)); [ "$X" -ge 700 ] && [ "$WIDTH" -ge 600 ] && there=yes; done
  [ $n = 2 ] && [ $there = yes ] && ok "a saved set starts the app again and puts the windows back" || fail "a saved set: $n windows, one in the right half: $there"
else echo "skip  window layouts and app sets: not offered here"; fi

# ---- text, command and variable tools
if command -v tesseract >/dev/null; then
  xterm -fa Monospace -fs 12 -T Words -geometry 44x4+300+640 -e "tput civis; printf 'Meet at the harbour\nBring three tickets'; sleep 600" & words=$!
  sleep 1.5
  tool Text "Text grab"; app click "Grab text from the screen" notch; sleep 1.2
  read -r X Y WIDTH HEIGHT < <(xwininfo -id "$(xdotool search --name '^Words$' | tail -1)" | awk '/Absolute|Width|Height/ {printf "%s ", $NF} END {print ""}')
  xdotool mousemove $((X + 2)) $((Y + 1)); sleep .1; xdotool mousedown 1; sleep .1
  xdotool mousemove $((X + 200)) $((Y + 30)); sleep .1; xdotool mousemove $((X + WIDTH - 20)) $((Y + HEIGHT - 6)); sleep .1; shot grab; xdotool mouseup 1; sleep 2.5
  [ "$(clip)" = $'Meet at the harbour\nBring three tickets' ] && ok "text grab copies the words" || fail "text grab copied \"$(clip)\""
  app read notch | grep -q "Text copied" && ok "and the notch says so" || fail "the notch doesn't say the text is copied"
  kill $words
else echo "skip  text grab: Tesseract isn't installed"; fi

home=$ARU_LAB/home
tool Developer "Command helper"; app click "Command helper" notch
for _ in 1 2 3 4 5 6 7 8 9 10; do grep -qs "Aru command helper" "$home/.bashrc" && break; sleep .5; done
if grep -q "Aru command helper" "$home/.bashrc" 2>/dev/null; then
  HOME=$home bash -c '. ~/.bashrc; wrangler' 2>&1 | grep -q "npm install -g wrangler" && ok "a terminal says how to get a command" || fail "command helper: the terminal says nothing"
  app click "Command helper" notch; sleep .5
  grep -q "Aru command helper" "$home/.bashrc" 2>/dev/null && fail "command helper stays after switching off" || ok "command helper comes out again"
else fail "command helper isn't in .bashrc"; fi

tool Developer "Environment variables"; app click "New" notch
# The name box is left of this switch (Ubuntu 22.04 gives an empty box no name to find it by).
app click "Edit as a list" notch; xdotool mousemove_relative -- -200 0 click 1; sleep .3; xdotool type --delay 40 PATH; sleep .4
app click "Add entry" notch; xdotool type --delay 40 '~/aru-test'; app click "Save" notch; sleep 1; shot question
variable() { HOME=$home bash -lc 'echo $PATH' | grep -q ":$home/aru-test$"; }
app read question | grep -q "aru-test" && ! variable && ok "Aru asks before it changes a variable" || fail "variables: Aru doesn't ask first"
app click "Change" question; sleep .5
variable && ok "a new terminal has the variable" || fail "variables: a new terminal doesn't have it"

app check || bad=1
kill $xterm 2>/dev/null; app stop
exit $bad
