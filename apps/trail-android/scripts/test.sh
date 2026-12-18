#!/bin/bash
# Runs the device tests on the emulator `trail`. Starts it headless if none runs and stops
# only one it started itself. It also starts two `share-serve` on this machine (8766 fast with
# `mini`, 8767 throttled to 50 KiB/s (about 22 s for the package, so that a download is still going after 10 s in the background) with `mini-contours`; the emulator reaches them at 10.0.2.2)
# and stops those. At the end it runs scripts/process-death-check.sh and scripts/kill-download-check.sh. Every adb call names the emulator by serial, so a phone that is
# attached is never touched. Extra arguments go to Gradle, e.g.
#   scripts/test.sh -Pandroid.testInstrumentationRunnerArguments.class=de.zeibig.zerogrid.trail.ValhallaEngineTest
set -euo pipefail

android="$(cd "$(dirname "$0")/.." && pwd)"
root="$(cd "$android/../.." && pwd)"
source "$android/scripts/env.sh"

package_name=isarwinkel-achensee
package_dir="$root/data/regions/$package_name"
package_on_device="/data/local/tmp/$package_name"

emulators() { adb devices | awk '$2 == "device" && $1 ~ /^emulator-/ { print $1 }'; }

serial="$(emulators | head -n 1)"
started_pid=""
if [ -z "$serial" ]; then
  port=5584
  serial="emulator-$port"
  emulator -avd trail -port "$port" -no-window -no-audio -no-snapshot -no-boot-anim \
    >"${TMPDIR:-/tmp}/trail-emulator.log" 2>&1 &
  started_pid=$!
fi
server_pids=()
server_data="$(mktemp -d)"
cleanup() {
  # Only the servers started here, by their pids.
  for pid in "${server_pids[@]}"; do kill "$pid" 2>/dev/null || true; done
  for pid in "${server_pids[@]}"; do wait "$pid" 2>/dev/null || true; done
  rm -rf "$server_data"
  if [ -n "$started_pid" ]; then
    adb -s "$serial" emu kill >/dev/null 2>&1 || true
    wait "$started_pid" 2>/dev/null || true
  fi
}
trap cleanup EXIT

# The two map servers of the region tests. A port that is taken belongs to something else: stop, do not guess.
(cd "$root" && cargo build -q -p core-share --bin share-serve)
serve() { # <port> <seed> [extra share-serve arguments...]
  local port="$1" seed="$2"; shift 2
  if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
    echo "port $port is already in use; the region tests need it" >&2
    exit 1
  fi
  "$root/target/debug/share-serve" --data "$server_data/$port" --port "$port" \
    --seed-region "$root/fixtures/regions/$seed" "$@" >"$server_data/$port.log" 2>&1 &
  server_pids+=($!)
  local waited=0
  until grep -q '^serving ' "$server_data/$port.log" 2>/dev/null; do
    waited=$((waited + 1))
    if [ "$waited" -gt 600 ] || ! kill -0 "${server_pids[-1]}" 2>/dev/null; then
      echo "share-serve on $port did not start:" >&2
      cat "$server_data/$port.log" >&2
      exit 1
    fi
    sleep 0.1
  done
}
serve 8766 mini
serve 8767 mini-contours --throttle 50

# Waits at most five minutes for the boot, and says so if the emulator started here has died meanwhile.
timeout 300 adb -s "$serial" wait-for-device || { echo "no emulator came up within five minutes" >&2; exit 1; }
boot_waited=0
until [ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do
  if [ -n "$started_pid" ] && ! kill -0 "$started_pid" 2>/dev/null; then
    echo "the emulator stopped while it was starting; see ${TMPDIR:-/tmp}/trail-emulator.log" >&2
    exit 1
  fi
  boot_waited=$((boot_waited + 1))
  if [ "$boot_waited" -gt 150 ]; then
    echo "the emulator did not finish booting within five minutes" >&2
    exit 1
  fi
  sleep 2
done

# The tests that need real routing data skip when the package is not on the emulator.
if [ -f "$package_dir/routing.tar" ]; then
  if ! adb -s "$serial" shell test -f "$package_on_device/routing.tar"; then
    adb -s "$serial" push "$package_dir" /data/local/tmp/ >/dev/null
  fi
else
  echo "warning: $package_dir is missing; tests with real routing data will skip" >&2
fi

# A fresh install: what an earlier run left behind (permissions refused for good) would change what the tests meet.
for leftover in de.zeibig.zerogrid.trail.debug de.zeibig.zerogrid.trail.debug.test; do
  adb -s "$serial" uninstall "$leftover" >/dev/null 2>&1 || true
done

cd "$android"
ANDROID_SERIAL="$serial" ./gradlew connectedDebugAndroidTest "$@"

# processDeathKeepsCamera cannot run inside the instrumentation (it would die with the process it
# kills), so it is driven from here with the debug app and the fixture `mini`.
if adb -s "$serial" shell test -d /data/local/tmp/mini; then :; else
  adb -s "$serial" push "$root/fixtures/regions/mini" /data/local/tmp/ >/dev/null
fi
ANDROID_SERIAL="$serial" ./gradlew installDebug installDebugAndroidTest -q
scripts/process-death-check.sh "$serial"
scripts/kill-download-check.sh "$serial"

# LocationPermissionTest needs the app without the exact position, and taking a permission away
# kills the app's process, which the instrumentation cannot survive. So the permission is taken
# away here and the class runs on its own; each of its two tests runs in its own state and skips
# in the other. The app is installed anew first: after two refusals Android no longer shows its
# dialog, and the test walks through both. A run counts when exactly one test ran (status 0) and none failed (-1, -2).
pkg=de.zeibig.zerogrid.trail.debug
adb -s "$serial" uninstall "$pkg" >/dev/null
ANDROID_SERIAL="$serial" ./gradlew installDebug installDebugAndroidTest -q
permission_run() { # <test that must run>
  local out
  out="$(adb -s "$serial" shell am instrument -w -r -e class de.zeibig.zerogrid.trail.LocationPermissionTest \
    "$pkg.test/androidx.test.runner.AndroidJUnitRunner")"
  if [ "$(grep -c '^INSTRUMENTATION_STATUS_CODE: 0' <<<"$out")" != 1 ] || grep -qE '^INSTRUMENTATION_STATUS_CODE: -[12]' <<<"$out" \
    || ! grep -q "test=$1" <<<"$out"; then
    echo "LocationPermissionTest: $1 did not pass" >&2
    echo "$out" >&2
    exit 1
  fi
  echo "LocationPermissionTest: $1 passed"
}
adb -s "$serial" shell pm revoke "$pkg" android.permission.ACCESS_FINE_LOCATION
adb -s "$serial" shell pm revoke "$pkg" android.permission.ACCESS_COARSE_LOCATION
permission_run refusedPermissionIsAskedForAgainUntilItIsRefusedForGood
adb -s "$serial" shell pm grant "$pkg" android.permission.ACCESS_COARSE_LOCATION
permission_run approximatePermissionAsksForTheExactOne

adb -s "$serial" uninstall "$pkg.test" >/dev/null
adb -s "$serial" uninstall "$pkg" >/dev/null
