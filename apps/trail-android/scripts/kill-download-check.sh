#!/bin/bash
# A download that the system kills with the process does not come back as a bar: the next start
# offers the region again, and loading it again finishes. The instrumentation cannot do this
# (it lives in the app's process), so it is driven from outside: start the debug app with the
# throttled share (`scripts/test.sh` starts it on port 8767, 50 KiB/s; the emulator reaches it at 10.0.2.2)
# and have it load `mini-contours`, `am force-stop` it in the middle, start it again.
# Usage: scripts/kill-download-check.sh <emulator serial>
set -euo pipefail

serial="${1:?usage: kill-download-check.sh <emulator serial>}"
case "$serial" in emulator-*) ;; *) echo "only for an emulator, not $serial" >&2; exit 2 ;; esac
pkg=de.zeibig.zerogrid.trail.debug
activity="$pkg/de.zeibig.zerogrid.trail.MainActivity"
adb_() { adb -s "$serial" "$@"; }

wait_for() { # <what> <seconds> <command...>
  local what="$1" end=$((SECONDS + $2)); shift 2
  until "$@"; do
    [ "$SECONDS" -lt "$end" ] || { echo "kill-download-check: timed out waiting for $what" >&2; exit 1; }
    sleep 0.3
  done
}
notification() { adb_ shell dumpsys notification --noredact | grep -q 'Karte wird geladen'; }
no_notification() { ! notification; }
installed() { adb_ shell run-as "$pkg" test -f files/outdoor/regions/mini-contours/manifest.json; }
# What the screen shows, read through uiautomator: whether a text stands on it, and a tap on one.
screen() { adb_ shell uiautomator dump /sdcard/kill-check-ui.xml >/dev/null 2>&1 && adb_ exec-out cat /sdcard/kill-check-ui.xml; }
find_text() { # <exact text>: prints the centre of the first node with it; fails if there is none
  screen | python3 -I -c '
import re, sys
for node in re.findall(r"<node [^>]*>", sys.stdin.read()):
    if re.search(r"\btext=\"" + re.escape(sys.argv[1]) + "\"", node):
        x0, y0, x1, y1 = map(int, re.search(r"bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]\"", node).groups())
        print((x0 + x1) // 2, (y0 + y1) // 2)
        sys.exit(0)
sys.exit(1)
' "$1"
}
shows() { find_text "$1" >/dev/null; }
tap_text() { local xy; xy="$(find_text "$1")" || return 1; adb_ shell input tap $xy; }
gone() { [ -z "$(adb_ shell pidof "$pkg" | tr -d '\r')" ]; }

adb_ shell pm grant "$pkg" android.permission.POST_NOTIFICATIONS
adb_ shell am force-stop "$pkg"
adb_ shell am start -n "$activity" --es resetData true --es catalogSource 10.0.2.2:8767 --es loadRegion mini-contours >/dev/null
wait_for "the download to start" 60 notification
# A second of data, then the kill; the whole package takes about 22 s at this speed.
sleep 1
adb_ shell am force-stop "$pkg"
wait_for "the process to die" 20 gone
! installed || { echo "kill-download-check: FAILED, the region was complete before the kill" >&2; exit 1; }

# As the launcher starts it: nothing is loading, no service, no notification.
adb_ shell am start -n "$activity" >/dev/null
wait_for "the sheet" 30 tap_text "Karten"
wait_for "the offered region" 30 shows "Sylvenstein (Test, mit Höhenlinien)"
no_notification || { echo "kill-download-check: FAILED, a download seems to run after the kill" >&2; exit 1; }
! adb_ shell dumpsys activity services "$pkg" | grep -q DownloadService \
  || { echo "kill-download-check: FAILED, the service is running after the kill" >&2; exit 1; }
! installed || { echo "kill-download-check: FAILED, the region appeared by itself" >&2; exit 1; }
# What the user sees: the row without a bar and without "Abbrechen", and "Laden" behind its tap.
! shows "Abbrechen" || { echo "kill-download-check: FAILED, the row shows a running download after the kill" >&2; exit 1; }
tap_text "Sylvenstein (Test, mit Höhenlinien)"
wait_for "the button Laden" 15 shows "Laden"

# Tapping "Laden" goes on and finishes.
tap_text "Laden"
wait_for "the region to be installed" 120 installed
wait_for "the notification to go" 30 no_notification
echo "kill-download-check: ok (killed in the middle, offered again without a bar, loaded to the end)"
