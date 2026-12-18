#!/bin/bash
# Runs the device tests on the emulator `trail`. Starts it headless if none runs and stops
# only one it started itself. At the end it runs scripts/process-death-check.sh. Every adb call names the emulator by serial, so a phone that is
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
cleanup() {
  if [ -n "$started_pid" ]; then
    adb -s "$serial" emu kill >/dev/null 2>&1 || true
    wait "$started_pid" 2>/dev/null || true
  fi
}
trap cleanup EXIT

adb -s "$serial" wait-for-device
until [ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 2; done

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
