#!/bin/bash
# Uses Aru on a Linux system, in a container of it, and fails if
#   - it doesn't start, or the notch, board or command bar don't work (desktops.sh)
#   - it can't reach its updates
#   - without a D-Bus session, opening Aru again makes a second one
#   - its own window has holes once the notch's board has closed over it
#   - GDK_BACKEND=wayland, which guides tell people to set, breaks it
#   - on Sway the notch is a window like any other, or it is lost or stuck
#     once every screen has been off
#   - on a desktop without XWayland it doesn't say what is missing
#
#   scripts/verify/distro.sh path/to/Aru.AppImage-or-aru path/for/pictures
#
# As root it first installs a small desktop with the system's own package
# manager. Without Sway there (Mint, Void...) that part is skipped, and says so.
exe=$(realpath "$1") out=$2; here=$(dirname "$(realpath "$0")")
mkdir -p "$out"; . /etc/os-release; echo "== $PRETTY_NAME $(uname -m)"
if [ "$(id -u)" = 0 ] && [ -z "$NO_INSTALL" ]; then
  log=/tmp/install.log
  if command -v apt-get; then
    export DEBIAN_FRONTEND=noninteractive; apt-get update -qq
    more=""; for p in sway foot grim xwayland libxcb-xtest0; do apt-cache show $p >/dev/null 2>&1 && more="$more $p"; done
    apt-get install -y -qq --no-install-recommends xvfb openbox xdotool imagemagick feh xterm dbus libegl1 libgles2 libgl1-mesa-dri procps x11-utils fonts-dejavu-core ca-certificates $more
    case "$exe" in *.deb) apt-get install -y "$exe" && exe=/usr/bin/aru ;; esac
  elif command -v dnf; then
    dnf install -y -q xorg-x11-server-Xvfb openbox xdotool ImageMagick feh xterm dbus-daemon mesa-dri-drivers mesa-libEGL mesa-libGLES procps-ng xwininfo xprop dejavu-sans-fonts sway foot grim xorg-x11-server-Xwayland findutils
  elif command -v pacman; then
    pacman -Syu --noconfirm --needed xorg-server-xvfb openbox xdotool imagemagick feh xterm dbus mesa libglvnd procps-ng xorg-xwininfo xorg-xprop ttf-dejavu sway foot grim xorg-xwayland
  elif command -v zypper; then
    zypper -n --ignore-unknown install --no-recommends xorg-x11-server-Xvfb openbox xdotool ImageMagick feh xterm dbus-1-daemon Mesa Mesa-dri Mesa-libEGL1 libGLESv2-2 procps xwininfo xprop dejavu-fonts sway foot grim xwayland util-linux findutils gawk
  elif command -v xbps-install; then
    xbps-install -Syu xbps; xbps-install -Syu; xbps-install -Sy xorg-server-xvfb openbox xdotool ImageMagick feh xterm dbus mesa-dri libEGL libGLES procps-ng xwininfo xprop dejavu-fonts-ttf sway foot grim xorg-server-xwayland util-linux coreutils
  elif command -v emerge; then
    getuto; emerge-webrsync -q
    printf 'FEATURES="${FEATURES} getbinpkg binpkg-request-signature"\nUSE="X wayland"\nACCEPT_LICENSE="*"\n' >> /etc/portage/make.conf
    echo 'x11-base/xorg-server xvfb' > /etc/portage/package.use/aru; echo 'gui-wm/sway X' >> /etc/portage/package.use/aru
    emerge -q --autounmask-write=y --autounmask-continue=y --getbinpkg --noreplace x11-base/xorg-server x11-wm/openbox x11-misc/xdotool media-gfx/imagemagick media-gfx/feh x11-terms/xterm sys-apps/dbus media-libs/mesa x11-apps/xwininfo media-fonts/dejavu
  fi >$log 2>&1
  for p in Xvfb openbox xdotool xterm feh dbus-daemon xwininfo; do command -v $p >/dev/null || { echo "FAIL  couldn't install $p"; tail -15 $log; exit 1; }; done
  # People don't use their desktop as root, and an older Sway won't either.
  grep -q '^[^:]*:[^:]*:1000:' /etc/passwd || echo 'aru:x:1000:1000::/tmp:/bin/bash' >> /etc/passwd
  mkdir -p /tmp/.X11-unix; chmod 1777 /tmp/.X11-unix; chown 1000:1000 "$out"
  # (Gentoo's image has no setpriv.)
  if command -v setpriv >/dev/null; then set -- setpriv --reuid 1000 --regid 1000 --clear-groups; else set -- chroot --userspec=1000:1000 --groups= /; fi
  exec "$@" bash "$here/distro.sh" "$exe" "$(realpath "$out")"
fi

bad=0
fail() { echo "FAIL  $1"; bad=1; }
export LIBGL_ALWAYS_SOFTWARE=1 APPIMAGE_EXTRACT_AND_RUN=1 LANG=C.UTF-8 LC_ALL=C.UTF-8
unset WAYLAND_DISPLAY DISPLAY GDK_BACKEND
# Aru's processes that aren't pages or the AppImage around it.
copies() { pgrep -xc aru; }
fresh() { lab=$(mktemp -d); export HOME=$lab/home XDG_RUNTIME_DIR=$lab/run; unset XDG_CONFIG_HOME XDG_DATA_HOME DBUS_SESSION_BUS_ADDRESS; mkdir -p "$HOME/.config/sway" "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"; log=$HOME/.local/share/dev.aru.app/aru.log; }
# Without a notch there is no page that writes "started in".
up() { for _ in $(seq 60); do grep -qsE "started in|there is no notch" "$log" && return; sleep .5; done; fail "Aru didn't start $1"; tail -5 "$lab/out.log"; }
finish() { pkill -x aru; sleep 1; grep -hiE "panic|page stopped" "$log" "$lab/out.log" 2>/dev/null && fail "see the line above ($1)"; }

echo "-- a plain X11 desktop"
"$here/desktops.sh" "$exe" openbox || bad=1
cp /tmp/aru-desktops/openbox-*.png "$out/"

echo "-- no D-Bus session, and GDK_BACKEND=wayland"
fresh; export DISPLAY=:97 XDG_SESSION_TYPE=x11
Xvfb :97 -screen 0 1366x768x24 >/dev/null 2>&1 & x=$!; sleep 1; openbox >/dev/null 2>&1 & sleep 1
GDK_BACKEND=wayland "$exe" --background >"$lab/out.log" 2>&1 &
up "with GDK_BACKEND=wayland on X11"
sleep 1; timeout 20 "$exe" >"$lab/second.log" 2>&1 & sleep 6
n=$(copies); [ "$n" = 1 ] || fail "opening Aru again made $n of them"
xwininfo -name Aru >/dev/null 2>&1 || fail "opening Aru again didn't show its window"
# Without a compositor Aru's window has to draw again what the board covered.
# (The tour is skipped first: it moves. The greeting at the top may stay.)
at() { xdotool mousemove "$1" "$2"; sleep "${3:-.2}"; }
xdotool windowmove "$(xdotool search --name '^Aru$' | tail -1)" 60 0; sleep 1; at 846 550; xdotool click 1; sleep 1; at 1300 740 2; import -window root "$lab/before.png"
at 341 80; at 341 14; at 341 11 2; import -window root "$lab/open.png"; at 1300 150; at 1300 740 2; import -window root "$out/window-after-board.png"
gone() { compare -metric AE -extract 1366x670+0+90 "$lab/before.png" "$1" null: 2>&1 | grep -oE '^[0-9]+' || echo 9999; }
grep -q "notch: open" "$log" && [ "$(gone "$lab/open.png")" -gt 5000 ] || fail "the board didn't open over Aru's window"
[ "$(gone "$out/window-after-board.png")" -lt 100 ] || fail "Aru's window has holes where the board was"
# The first look for an update comes a minute after the start.
sleep 58; # (There are no releases for ARM yet.)
grep -h "update check\|updater unavailable" "$log" | grep -v linux-aarch64 && fail "Aru can't reach its updates here"
finish "no D-Bus"; kill $x; sleep .5

if ! command -v sway >/dev/null || ! command -v dbus-run-session >/dev/null; then echo "skip  Sway: not here"; [ $bad = 0 ] && echo "ok    $PRETTY_NAME"; exit $bad; fi
# Arch gives Sway a permission that containers don't have, and it won't start
# with it. A copy has none.
sway=$(mktemp -d)/sway; cp "$(command -v sway)" "$sway"
sway_with() { # what to add to its settings, and to Aru's environment
  fresh; export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman XDG_CURRENT_DESKTOP=sway XDG_SESSION_TYPE=wayland; unset DISPLAY WAYLAND_DISPLAY SWAYSOCK
  { echo "output * resolution 1366x768 bg #336699 solid_color"; echo "$1"; echo "exec bash $lab/go"; } > "$HOME/.config/sway/config"
  echo "env | grep -E '^(DISPLAY|WAYLAND_DISPLAY|SWAYSOCK)=' > $lab/env; GDK_BACKEND=wayland '$exe' --background >$lab/out.log 2>&1" > "$lab/go"
  dbus-run-session "$sway" --unsupported-gpu >"$lab/sway.log" 2>&1 &
  for _ in $(seq 20); do [ -e "$lab/env" ] && break; sleep .5; done
  [ -e "$lab/env" ] || { fail "Sway itself doesn't start here"; tail -5 "$lab/sway.log"; exit 1; }
  up "on Sway"; sleep 3; set -a; . "$lab/env"; set +a
}
managed() { swaymsg -t get_tree | grep -q '"name": "Aru notch"'; }

echo "-- Sway, with GDK_BACKEND=wayland"
sway_with ""
managed && fail "the notch is a window like any other"
grim "$out/sway-1-pill.png"
where() { xwininfo -name "Aru notch" 2>/dev/null | awk '/Absolute upper-left|Width/ { printf "%s ", $NF }'; }
before=$(where)
swaymsg "output HEADLESS-1 disable" >/dev/null; sleep 4; swaymsg "output HEADLESS-1 enable" >/dev/null; sleep 4
grim "$out/sway-2-after-off.png"
[ -n "$before" ] && [ "$(where)" = "$before" ] || fail "after the screen was off the notch is at $(where), not $before"
grep -q "notch: open" "$log" && fail "the notch opened by itself while the screen was off"
finish Sway; swaymsg exit >/dev/null; sleep 1

echo "-- Sway without XWayland"
sway_with "xwayland disable"
managed && fail "a notch that can't work is on screen"
said() { swaymsg -t get_tree | grep -q "can't show its notch"; }
for _ in $(seq 20); do said && break; sleep .5; done
said || { fail "Aru doesn't say that XWayland is missing"; cat "$log"; tail -20 "$lab/out.log"; swaymsg -t get_tree | grep '"name"'; pgrep -a aru; }
grim "$out/sway-3-no-xwayland.png"
finish "no XWayland"; swaymsg exit >/dev/null

[ $bad = 0 ] && echo "ok    $PRETTY_NAME"
exit $bad
