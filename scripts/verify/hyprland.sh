#!/bin/bash
# Uses Aru on a real Hyprland, and fails if
#   - Hyprland blurs or shades the desktop around the notch
#   - hovering the notch doesn't open it, or leaving it doesn't close it
#   - the command bar doesn't get the keys, or the app before it doesn't get
#     them back
#
# Hyprland needs a graphics device, so this runs as root in an Arch Linux
# container on a machine with a pretend one: see .github/workflows/hyprland-smoke.yml,
# which also makes the mouse and keyboard that /ptr/p moves and types with.
#
#   scripts/verify/hyprland.sh path/to/aru path/for/pictures
#
# SCALE=2 makes the screen sharp, and SHARP_X11=true lets X11 apps draw at its
# own pixels, as many people set it. SINCE=2026/03/01 takes the Hyprland of
# that day.
aru=$1 out=$2 scale=${SCALE:-1} sharp=${SHARP_X11:-false}
if [ "$(id -u)" = 0 ]; then
  if [ -n "$SINCE" ]; then
    echo "Server=https://archive.archlinux.org/repos/$SINCE/\$repo/os/\$arch" > /etc/pacman.d/mirrorlist
    sed -i 's/^SigLevel.*/SigLevel = Never/' /etc/pacman.conf
  fi
  # The archive of old packages often stalls: carry on with what's left.
  for try in $(seq 10); do
    pacman -Syyuu --noconfirm --needed --overwrite '*' hyprland xorg-xwayland mesa seatd webkit2gtk-4.1 libayatana-appindicator xdotool grim foot dbus imagemagick ttf-dejavu >/tmp/pacman.log 2>&1 && break
    tail -5 /tmp/pacman.log; [ $try = 10 ] && exit 1; sleep 20
  done
  useradd -m -G video,input,seat t
  mkdir -p "$out" /run/user/1000 /home/t/.config/hypr; chmod 777 "$out"; chmod 700 /run/user/1000
  mode=$((1440 * scale))x$((900 * scale))@60
  cat > /home/t/.config/hypr/hyprland.lua <<C
hl.monitor({ output = "", mode = "$mode", position = "auto", scale = $scale })
hl.config({ input = { accel_profile = "flat" }, decoration = { rounding = 10, shadow = { enabled = true, range = 14 }, blur = { enabled = true, size = 6, passes = 2 } }, misc = { disable_hyprland_logo = true }, xwayland = { force_zero_scaling = $sharp } })
C
  # The same for versions from before its config was in Lua.
  cat > /home/t/.config/hypr/hyprland.conf <<C
monitor = , $mode, auto, $scale
input:accel_profile = flat
decoration:rounding = 10
decoration:blur:size = 6
misc:disable_hyprland_logo = true
xwayland:force_zero_scaling = $sharp
C
  chown -R t:t /run/user/1000 /home/t
  seatd -u t >/dev/null 2>&1 & sleep 1; chmod a+rw /dev/dri/*
  exec su t -c "SCALE=$scale SHARP_X11=$sharp dbus-run-session bash '$0' '$aru' '$out'"
fi

export XDG_RUNTIME_DIR=/run/user/1000 LIBSEAT_BACKEND=seatd XDG_CURRENT_DESKTOP=Hyprland XDG_SESSION_TYPE=wayland LIBGL_ALWAYS_SOFTWARE=1
# The pretend screen's card (some machines have one of their own, where Hyprland crashes).
card=$(readlink -f /sys/class/drm/card? | grep vkms | tail -1)
export AQ_DRM_DEVICES=/dev/dri/$(basename "${card:?no pretend screen}")
cd ~ || exit 1
Hyprland --version | head -1
Hyprland >/tmp/hyprland.log 2>&1 & hypr=$!; sleep 8
kill -0 $hypr 2>/dev/null || { echo "FAIL  Hyprland didn't start"; tail -20 /tmp/hyprland.log; exit 1; }
export HYPRLAND_INSTANCE_SIGNATURE=$(ls $XDG_RUNTIME_DIR/hypr | head -1) WAYLAND_DISPLAY=$(ls $XDG_RUNTIME_DIR | grep -E '^wayland-[0-9]+$' | head -1) DISPLAY=:0

if [ "$sharp" = true ]; then export GDK_SCALE=$scale; fi

bad=0
fail() { echo "FAIL  $1"; bad=1; }
shot() { grim -s 1 "$out/$1.png"; }
say() { echo "$1" > /ptr/p; sleep "${2:-.3}"; }
# How many pixels differ between two pictures in a part of the screen.
changed() { magick "$out/$1.png" "$out/$2.png" -compose difference -composite -crop "$3" +repage -colorspace Gray -threshold 4% -format '%[fx:round(mean*w*h)]' info:; }
state() { hyprctl cursorpos; hyprctl getprop "title:^(Aru.notch)$" no_focus; hyprctl clients; }
front() { hyprctl activewindow | sed -n 's/^\tclass: //p'; }
log=~/.local/share/dev.aru.app/aru.log
start() {
  "$aru" --background >/tmp/aru.log 2>&1 & pid=$!
  for _ in $(seq 60); do grep -qs "started in" $log && break; sleep 1; done; sleep 3
}
below=1300x700+70+150
# The notch's window is far larger than the pill. The app under the empty part
# must still get the mouse, and with it the keyboard.
under() {
  say "1200 800 again"; say "700 300"; say "710 310" 1
  [ "$(front)" = foot ] || { fail "the app under the notch's empty part lost the keyboard $1"; state; }
}

# An app that writes down what it is typed. It fills the screen, and
# Hyprland's own greeting is gone after a while.
foot sh -c 'cat > /tmp/typed' 2>/dev/null & sleep 20
say "1200 800 again" 1; shot 0-before
start; shot 1-pill
n=$(changed 0-before 1-pill 240x30+240+0); [ "$n" -gt 1500 ] || fail "no pill a quarter in from the left ($n pixels)"
n=$(changed 0-before 1-pill $below); [ "$n" -lt 200 ] || fail "the desktop changed under the pill ($n pixels)"
[ "$(front)" = foot ] || fail "the notch took the keyboard when it appeared"
under "at rest"; shot 1-under

say "360 200"; say "360 40"; for x in 350 354 358 362 366; do say "$x 14" .1; done; sleep 2
shot 2-open
[ "$(changed 0-before 2-open 700x250+300+150)" -gt 90000 ] || fail "hovering didn't open the board"
say "900 700"; say "1200 800" 3
shot 3-closed
n=$(changed 0-before 3-closed $below); [ "$n" -lt 200 ] || fail "something of the board stayed ($n pixels)"

for i in 1 2; do
  "$aru" --command-bar; sleep 2
  [ "$(front)" = Aru ] || fail "the command bar didn't get the keyboard ($i)"
  say "k timer" 1.5; shot "4-bar-$i"
  say "k !" .6; say "k !" 2
  [ "$(front)" = foot ] || fail "the app didn't get the keyboard back ($i)"
  say "k ok" 1
  under "after the command bar ($i)"; shot "5-after-$i"
  n=$(changed 0-before "5-after-$i" 240x30+240+0); [ "$n" -gt 1500 ] || fail "the pill moved after the command bar ($n pixels)"
  # Reading its config again makes Hyprland forget what it was asked.
  hyprctl reload >/dev/null; sleep 2; shot "6-reloaded-$i"
  # (Blur doesn't show on this plain app, so ask about it.)
  for p in no_blur noblur; do hyprctl getprop "title:^(Aru.notch)$" $p; done | grep -qx true || fail "Hyprland blurs around the notch after a reload"
  n=$(changed "5-after-$i" "6-reloaded-$i" $below); [ "$n" -lt 200 ] || fail "the desktop changed under the pill after a reload ($n pixels)"
done
# Closed and opened again at once: it keeps the keyboard (#746).
"$aru" --command-bar; sleep 2; say "k !" .1; "$aru" --command-bar; sleep 2
[ "$(front)" = Aru ] || fail "the command bar lost the keyboard when opened again at once"
say "k !" 2
[ "$(front)" = foot ] || fail "the app didn't get the keyboard back after a quick reopening"
# Hyprland sometimes misses that the notch is shown again after the bar (seen
# in one of a hundred runs). Taken off the screen in that moment, it must
# come back by itself.
"$aru" --command-bar; sleep 2; say "k !" .8
xdotool search --name '^Aru notch$' windowunmap; sleep 3; shot 7-lost
n=$(changed 0-before 7-lost 240x30+240+0); [ "$n" -gt 1500 ] || fail "the notch went off the screen and stayed away ($n pixels)"
under "after it came back"
say "1200 800 again" 1; say "k ." 1
[ "$(cat /tmp/typed)" = okok ] || fail "typing went to the wrong place: the app got \"$(cat /tmp/typed)\""

# Hyprland was once asked before the window was up, about one start in five.
for i in 1 2 3 4 5; do
  kill "$pid"; sleep 1; rm -f $log; start; under "after start $i"
done
grep -iE "panic|page stopped" $log /tmp/aru.log && fail "see the log above"
[ $bad = 0 ] && echo "ok    Hyprland" || { cat $log; tail -5 /tmp/aru.log; }
exit $bad
