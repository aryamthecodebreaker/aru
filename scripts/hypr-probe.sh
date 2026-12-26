#!/bin/bash
# Temporary: see .github/workflows/hypr-probe.yml
pacman -Syu --noconfirm --needed hyprland xorg-xwayland mesa seatd webkit2gtk-4.1 libayatana-appindicator grim foot wtype dbus xdotool wl-clipboard sqlite imagemagick ttf-dejavu gtk3 >/tmp/pac.log 2>&1 || tail -5 /tmp/pac.log
mkdir -p /host/shots; chmod 777 /host/shots; chmod +x /host/Aru.AppImage; cd /opt && /host/Aru.AppImage --appimage-extract >/dev/null; cp /host/aru /opt/squashfs-root/usr/bin/aru; chmod -R a+rX /opt/squashfs-root
useradd -m -G video,input,seat t; mkdir -p /run/user/1000 /run/dbus; chown t /run/user/1000; chmod 700 /run/user/1000
dbus-daemon --system --fork 2>/dev/null; seatd -u t & sleep 1; chmod a+rw /dev/dri/* /dev/uinput
mkdir -p /home/t/.config/hypr; cat > /home/t/.config/hypr/hyprland.lua <<'C'
hl.monitor({ output = "", mode = "1440x900@60", position = "auto", scale = 1 })
hl.config({ input = { accel_profile = "flat" }, general = { gaps_in = 5, gaps_out = 20, border_size = 2 }, decoration = { rounding = 10, shadow = { enabled = true, range = 14 }, blur = { enabled = true, size = 6, passes = 2 } } })
C
chown -R t:t /home/t
cat > /tmp/in.sh <<'C'
export XDG_RUNTIME_DIR=/run/user/1000 LIBSEAT_BACKEND=seatd XDG_CURRENT_DESKTOP=Hyprland XDG_SESSION_TYPE=wayland AQ_DRM_DEVICES=$(ls /dev/dri/card* | tail -1) LIBGL_ALWAYS_SOFTWARE=1
cd ~; Hyprland --version | head -2
Hyprland > /tmp/hypr.log 2>&1 & sleep 8
export HYPRLAND_INSTANCE_SIGNATURE=$(ls $XDG_RUNTIME_DIR/hypr | head -1) WAYLAND_DISPLAY=$(ls $XDG_RUNTIME_DIR | grep -E '^wayland-[0-9]+$' | head -1) DISPLAY=:0
echo "sig $HYPRLAND_INSTANCE_SIGNATURE wl $WAYLAND_DISPLAY"; hyprctl monitors | head -4
foot & sleep 2
s() { grim /tmp/$1.png && magick /tmp/$1.png -quality 60 /host/shots/$1.jpg; }
mv_() { echo "$1 $2" > /ptr/p; }
s 0-before
/opt/squashfs-root/AppRun --background > /tmp/aru.out 2>&1 & sleep 12
s 1-pill; cat ~/.local/share/dev.aru.app/aru.log; hyprctl clients | grep -E "class|title|at:|size|xwayland|floating" 
A=/opt/squashfs-root/AppRun
c() { hyprctl clients -j | tr -d '\n\t ' | grep -oE '"mapped":[a-z]+,"hidden":[a-z]+|"at":\[[-0-9,]+\],"size":\[[0-9,]+\]|"class":"[A-Za-z]+"' | tr '\n' ' '; echo; }
xm() { echo "X: $(xdotool getmouselocation 2>&1 | tr '\n' ' ') hypr: $(hyprctl cursorpos)"; }
echo "active after start: $(hyprctl activewindow | grep class)"; mv_ 700 200; sleep .3; xm; mv_ 700 40; sleep .2; xm; for x in 690 692 694 696 698 700 702 704 706 708; do mv_ $x 14; sleep .1; done; xm; sleep 2; xm; s 2-open; hyprctl activewindow | grep class
xdotool search --name "Aru notch" | while read w; do echo "win $w"; xdotool getwindowgeometry $w; done; tail -2 ~/.local/share/dev.aru.app/aru.log
mv_ 900 700; sleep .3; mv_ 1200 800; sleep 3; s 3-closed; xm; hyprctl activewindow | grep class
for i in 1 2 3; do
$A --command-bar; sleep .7; s 4-$i-a; c; sleep 1.5; hyprctl activewindow | grep -E "class"
echo "k timer" > /ptr/p; sleep 1.5; s 4-$i-bar; echo "k !" > /ptr/p; sleep .6; echo "k !" > /ptr/p; sleep 1.5; hyprctl activewindow | grep -E "class"; c
echo "k ls" > /ptr/p; sleep 1; s 5-$i-after
[ $i = 1 ] && { hyprctl reload; sleep 2; }
done
tail -8 ~/.local/share/dev.aru.app/aru.log
C
su t -c "dbus-run-session bash /tmp/in.sh"; tail -30 /tmp/hypr.log
