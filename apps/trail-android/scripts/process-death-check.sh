#!/bin/bash
# The camera survives the death of the app's process. The instrumentation lives in the app's own
# process and cannot outlive it, so this is driven from outside: move the map with a swipe, press
# Home, `am kill`, open the app again and compare where the camera stands (the debug app logs it
# as "TrailCamera idle <lat> <lon> <zoom>"). Needs the debug app and the fixture `mini` on the
# emulator. Usage: scripts/process-death-check.sh <emulator serial>
set -euo pipefail

serial="${1:?usage: process-death-check.sh <emulator serial>}"
case "$serial" in emulator-*) ;; *) echo "only for an emulator, not $serial" >&2; exit 2 ;; esac
pkg=de.zeibig.zerogrid.trail.debug
adb_() { adb -s "$serial" "$@"; }

wait_for() { # <what> <seconds> <command...>
  local what="$1" end=$((SECONDS + $2)); shift 2
  until "$@"; do
    [ "$SECONDS" -lt "$end" ] || { echo "timed out waiting for $what" >&2; exit 1; }
    sleep 0.3
  done
}
last_camera() { adb_ logcat -d -s TrailCamera:I | grep ' idle ' | tail -n 1 | sed 's/.* idle //'; }
camera_count() { adb_ logcat -d -s TrailCamera:I | grep -c ' idle ' || true; }
resting() { # the camera log has not grown for a second
  local a b; a="$(camera_count)"; sleep 1; b="$(camera_count)"; [ "$a" -gt 0 ] && [ "$a" = "$b" ]
}
gone() { [ -z "$(adb_ shell pidof "$pkg" | tr -d '\r')" ]; }
stopped() { ! adb_ shell dumpsys activity activities | grep -q "ResumedActivity.*$pkg"; }

adb_ shell am force-stop "$pkg"
adb_ logcat -c
adb_ shell am start -n "$pkg/de.zeibig.zerogrid.trail.MainActivity" \
  --es resetData true --es importFixture /data/local/tmp/mini --es startCenter 47.575,11.55 --es startZoom 12 >/dev/null
wait_for "the first camera" 60 resting
before_swipe="$(last_camera)"
changed() { [ "$(last_camera)" != "$before_swipe" ]; }
adb_ shell input swipe 700 600 300 900 300
wait_for "the swipe to move the map" 20 changed
sleep 1; wait_for "the camera to rest" 20 resting
moved="$(last_camera)"
[ "$moved" != "$before_swipe" ] || { echo "the swipe did not move the map" >&2; exit 1; }

# Data written now must survive the restart: a restored task brings its first intent back,
# whose resetData must not run again over it.
adb_ shell run-as "$pkg" sh -c "'echo kept > files/outdoor/marker'"
[ "$(adb_ shell run-as "$pkg" cat files/outdoor/marker | tr -d '\r')" = kept ] || { echo "could not write the marker" >&2; exit 1; }
adb_ shell run-as "$pkg" ls files/outdoor/regions | grep -q mini || { echo "the fixture region was not installed" >&2; exit 1; }

old_pid="$(adb_ shell pidof "$pkg" | tr -d '\r')"
adb_ shell input keyevent KEYCODE_HOME
wait_for "the app to stop" 20 stopped
# `am kill` only takes a process that is cached; right after Home it still counts as the previous app.
killed() { adb_ shell am kill "$pkg"; sleep 1; gone; }
wait_for "the process to die" 40 killed

# As the launcher starts it: no extras. The task is still there and the system restores its saved state.
adb_ logcat -c
adb_ shell am start -n "$pkg/de.zeibig.zerogrid.trail.MainActivity" >/dev/null
wait_for "the camera after the restart" 60 resting
restored="$(last_camera)"
new_pid="$(adb_ shell pidof "$pkg" | tr -d '\r')"
[ "$new_pid" != "$old_pid" ] || { echo "the process was not killed" >&2; exit 1; }

[ "$(adb_ shell run-as "$pkg" cat files/outdoor/marker 2>/dev/null | tr -d '\r')" = kept ] \
  || { echo "processDeathKeepsCamera: FAILED, the data was reset by the restart" >&2; exit 1; }
adb_ shell run-as "$pkg" ls files/outdoor/regions | grep -q mini \
  || { echo "processDeathKeepsCamera: FAILED, the region is gone after the restart" >&2; exit 1; }

# Same latitude and longitude to 4 decimals, same zoom to 3.
norm() { awk '{ printf "%.4f %.4f %.3f", $1, $2, $3 }' <<<"$1"; }
if [ "$(norm "$moved")" = "$(norm "$restored")" ]; then
  echo "processDeathKeepsCamera: ok (pid $old_pid -> $new_pid, camera $restored, marker and region kept)"
else
  echo "processDeathKeepsCamera: FAILED, before the kill: $moved, after: $restored" >&2
  exit 1
fi
