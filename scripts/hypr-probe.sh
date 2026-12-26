#!/bin/bash
# Temporary: see .github/workflows/hypr-probe.yml
pacman -Syu --noconfirm --needed hyprland xorg-xwayland mesa seatd grim foot wtype dbus xdotool wl-clipboard sqlite imagemagick ttf-dejavu gtk3 >/tmp/pac.log 2>&1 || tail -5 /tmp/pac.log
mkdir -p /host/shots; chmod 777 /host/shots; chmod +x /host/Aru.AppImage; cd /opt && /host/Aru.AppImage --appimage-extract >/dev/null; chmod -R a+rX /opt/squashfs-root
useradd -m -G video,input,seat t; mkdir -p /run/user/1000 /run/dbus; chown t /run/user/1000; chmod 700 /run/user/1000
dbus-daemon --system --fork 2>/dev/null; seatd -u t & sleep 1; chmod a+rw /dev/dri/* /dev/uinput
mkdir -p /home/t/.config/hypr; cat > /home/t/.config/hypr/hyprland.lua <<'C'
hl.monitor({ output = "", mode = "1440x900@60", position = "auto", scale = 1 })
hl.config({ general = { gaps_in = 5, gaps_out = 20, border_size = 2 }, decoration = { rounding = 10, shadow = { enabled = true, range = 14 }, blur = { enabled = true, size = 6, passes = 2 } } })
C
chown -R t:t /home/t
cat > /tmp/in.sh <<'C'
export XDG_RUNTIME_DIR=/run/user/1000 LIBSEAT_BACKEND=seatd XDG_CURRENT_DESKTOP=Hyprland XDG_SESSION_TYPE=wayland AQ_DRM_DEVICES=$(ls /dev/dri/card* | tail -1) LIBGL_ALWAYS_SOFTWARE=1
cd ~; Hyprland --version | head -2
Hyprland > /tmp/hypr.log 2>&1 & sleep 8
export HYPRLAND_INSTANCE_SIGNATURE=$(ls $XDG_RUNTIME_DIR/hypr | head -1) WAYLAND_DISPLAY=$(ls $XDG_RUNTIME_DIR | grep -E '^wayland-[0-9]+$' | head -1) DISPLAY=:0
echo "sig $HYPRLAND_INSTANCE_SIGNATURE wl $WAYLAND_DISPLAY"; hyprctl monitors | head -4
S=/usr/share/hypr/stubs/hl.meta.lua; grep -nE "no_blur|noblur|no_focus|no_shadow|window_rule|class HL.*(Window|Dsp|Rule|Match)|setprop|set_prop" $S | head -60; grep -nE "function hl\.|@field (focus|cursor|window|get_)" $S | head -120
foot & sleep 2
s() { grim /tmp/$1.png && magick /tmp/$1.png -quality 60 /host/shots/$1.jpg; }
mv_() { hyprctl dispatch "hl.dsp.cursor.move({ x = $1, y = $2 })" | grep -v "^ok" || hyprctl cursorpos; }
s 0-before
/opt/squashfs-root/AppRun --background > /tmp/aru.out 2>&1 & sleep 12
s 1-pill; cat ~/.local/share/dev.aru.app/aru.log; hyprctl clients | grep -E "class|title|at:|size|xwayland|floating" 
A=/opt/squashfs-root/AppRun
hyprctl setprop "title:^(Aru notch)$" no_blur 1; sleep 1; s 1b-noblur
mv_ 700 200; sleep .3; mv_ 700 40; sleep .2; mv_ 700 14; sleep .2; mv_ 701 12; sleep 3; s 2-open
mv_ 900 700; sleep .3; mv_ 1200 800; sleep 3; s 3-closed
$A --command-bar; sleep 2; echo "--- active with the bar open"; hyprctl activewindow | grep -E "class|title"; hyprctl layers | head -5
wtype -d 60 "ab"; sleep 1; s 4-bar
for q in 'hl.dsp.focus({ window = "title:^(Aru notch)$" })' 'hl.dsp.window.focus({ window = "title:^(Aru notch)$" })'; do echo "> $q"; hyprctl dispatch "$q"; sleep .7; hyprctl activewindow | grep -E "class|title"; done
wtype -d 60 "12*7"; sleep 1.5; s 5-focused; wtype -k Return; sleep 1; echo "copied: $(timeout 2 wl-paste)"
hyprctl activewindow | grep -E "class"; wtype -d 60 "echo hello"; sleep 1; s 6-after
echo "--- rule"; hyprctl eval 'hl.window_rule({ name = "aru", match = { title = "^(Aru notch)$" }, no_blur = true })'; hyprctl configerrors; pkill -f "aru --background"; sleep 2; $A --background >/dev/null 2>&1 & sleep 9; s 7-rule
hyprctl keyword windowrule "no_blur on, match:title ^(Aru notch)$"
tail -8 ~/.local/share/dev.aru.app/aru.log
C
su t -c "dbus-run-session bash /tmp/in.sh"; tail -30 /tmp/hypr.log
