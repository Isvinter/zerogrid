#!/bin/bash
# Builds the core and the signed release APK, installs it over the app on the attached phone
# (never uninstalls, never clears data), pushes the trial region and starts the app on the page "Geräteprüfung".
# Usage: scripts/install-phone.sh [serial]   (without a serial: the one attached phone)
set -euo pipefail

android="$(cd "$(dirname "$0")/.." && pwd)"
root="$(cd "$android/../.." && pwd)"
source "$android/scripts/env.sh"

keys="${ZEROGRID_ANDROID_KEYS:-$HOME/.config/zerogrid/android}"
package_name=isarwinkel-achensee
package_dir="$root/data/regions/$package_name"
apk="$android/app/build/outputs/apk/release/app-release.apk"

fail() { echo "$*" >&2; exit 1; }

serial="${1:-}"
if [ -z "$serial" ]; then
  # Lines of `adb devices` look like "R5CT123ABC<TAB>device"; emulators are not phones.
  phones="$(adb devices | awk 'NR > 1 && $1 != "" && $1 !~ /^emulator-/ { print $1 " " $2 }')"
  [ -n "$phones" ] || fail "Kein Handy gefunden. Kabel anstecken, USB-Debugging einschalten (Entwickleroptionen) und am Handy die Frage \"USB-Debugging zulassen?\" mit OK beantworten."
  [ "$(echo "$phones" | wc -l)" = 1 ] || fail "Mehrere Handys angeschlossen. Alle bis auf eines abziehen oder die Kennung angeben: scripts/install-phone.sh <Kennung>. Gefunden:
$phones"
  serial="${phones% *}"
  state="${phones#* }"
  [ "$state" != unauthorized ] || fail "Das Handy $serial hat dem Rechner noch nicht vertraut. Handy entsperren und \"USB-Debugging zulassen?\" mit OK beantworten, dann das Skript noch einmal starten."
  [ "$state" = device ] || fail "Das Handy $serial meldet \"$state\". Kabel neu anstecken und das Skript noch einmal starten."
fi
[ -f "$package_dir/routing.tar" ] || fail "Das Kartenpaket fehlt: $package_dir"

cd "$android"
scripts/build-core.sh
rm -f "$apk"
./gradlew assembleRelease
[ -f "$apk" ] || fail "Der Release-Bau ist nicht signiert, es fehlt der Schlüssel in $keys (keystore.properties und die .jks-Datei). Siehe README, Abschnitt Android."

# The package is large, so it is only pushed again when the size differs.
local_size="$(stat -c %s "$package_dir/routing.tar")"
remote_size="$(adb -s "$serial" shell stat -c %s "/data/local/tmp/$package_name/routing.tar" 2>/dev/null | tr -d '\r' || true)"
if [ "$local_size" != "$remote_size" ]; then
  adb -s "$serial" push "$package_dir" /data/local/tmp/
fi

if ! out="$(adb -s "$serial" install -r "$apk" 2>&1)"; then
  echo "$out" >&2
  fail "Die Installation ist fehlgeschlagen. Die App wird nie deinstalliert, damit keine Daten verloren gehen; bei \"INSTALL_FAILED_UPDATE_INCOMPATIBLE\" stammt die installierte App von einem anderen Schlüssel."
fi
adb -s "$serial" shell am start -n de.zeibig.zerogrid.trail/.MainActivity --es trial true >/dev/null
echo "Installiert und gestartet auf $serial."
