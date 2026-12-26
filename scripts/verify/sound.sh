#!/bin/bash
# Can Aru be heard? Lets a timer run out and listens to the speakers.
#
#   scripts/verify/sound.sh Aru.AppImage      (or any built aru)
#
# 0.3.3 to 0.3.34's AppImage was silent: no chime, no focus sounds. Needs
# Xvfb, dbus-daemon, pulseaudio with its pactl and parec, and sqlite3.
# Everything lives in its own folder and stops at the end.
set -u
aru=$(realpath "${1:?which Aru?}")
lab=$(mktemp -d)
pids=()
trap 'kill "${pids[@]}" 2>/dev/null; sleep 1; rm -rf "$lab"' EXIT
mkdir -m 700 "$lab/run" "$lab/home"
export HOME=$lab/home XDG_RUNTIME_DIR=$lab/run DISPLAY=:86 XDG_SESSION_TYPE=x11 LIBGL_ALWAYS_SOFTWARE=1 APPIMAGE_EXTRACT_AND_RUN=1
export DBUS_SESSION_BUS_ADDRESS=unix:path=$lab/run/bus
unset WAYLAND_DISPLAY XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME PULSE_SERVER
data=$HOME/.local/share/dev.aru.app

Xvfb :86 -noreset -screen 0 1280x800x24 >/dev/null 2>&1 & pids+=($!)
dbus-daemon --session --nofork --address="$DBUS_SESSION_BUS_ADDRESS" >/dev/null 2>&1 & pids+=($!)
pulseaudio -n --daemonize=no --exit-idle-time=-1 -L module-native-protocol-unix -L "module-null-sink sink_name=out" >"$lab/pulse.log" 2>&1 & pids+=($!)
for _ in $(seq 20); do pactl info >/dev/null 2>&1 && break; sleep 0.5; done
pactl set-default-sink out || { echo "FAIL  no sound server"; tail -5 "$lab/pulse.log"; exit 1; }

launch() {
  setsid "$aru" --background >"$lab/out.log" 2>&1 & app=$!
  pids+=("-$app") # with all it starts
  for _ in $(seq 120); do [ "$(grep -c 'started in' "$data/aru.log" 2>/dev/null)" -ge "$1" ] 2>/dev/null && return; sleep 0.5; done
  echo "FAIL  Aru didn't start"; tail -20 "$lab/out.log" "$data/aru.log"; exit 1
}
launch 1
kill -- "-$app"; sleep 2
# A timer from before the restart, about to end.
ends=$(($(date +%s%3N) + 30000))
sqlite3 "$data/aru.db" "insert or replace into settings(key, value) values('timers.state', '{\"v\":1,\"timers\":[{\"id\":1,\"label\":\"Tea\",\"kind\":\"timer\",\"duration_ms\":60000,\"ends_at\":$ends,\"paused_left\":null,\"cycles\":0}]}')"
launch 2
timeout 45 parec -d out.monitor --format=s16le --rate=8000 --channels=1 >"$lab/heard.raw"
loudest=$(od -An -v -td2 "$lab/heard.raw" | tr -s ' ' '\n' | tr -d - | sort -n | tail -1)
if [ "${loudest:-0}" -gt 500 ]; then
  echo "ok    the timer rings (loudest $loudest of 32767)"
else
  echo "FAIL  the timer ends in silence (loudest ${loudest:-nothing recorded})"
  grep -i "gst\|audio" "$lab/out.log" | sort | uniq -c | head -8
  exit 1
fi
