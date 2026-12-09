#!/bin/bash
# Runs the tests in the simulator; arguments go to xcodebuild, e.g.
#   scripts/test.sh -only-testing:ZeroGridTrailTests/RegionImportTests
#
# On a device: DEVICE=<udid> scripts/test.sh -only-testing:ZeroGridTrailUITests/AcceptanceUITests
# (the device unlocked, `isarwinkel-achensee` installed on it; the app keeps its data).
#
# The tests with real routing data need a package of `isarwinkel-achensee`.
# ISARWINKEL_PACKAGE names it; without it, the script takes
# data/regions/isarwinkel-achensee, and if only the routing data lies there
# (routing.tar, as for the spike), it makes a package of that alone.
#
# The tests of the region manager and of the routes from the desktop load over
# real HTTP: the script runs `share-serve` twice while the tests run, on port
# 8766 and, slowed down for the interrupted download, on 8767 (SHARE_PORT
# names another first port). The tests of sending tours get a Base of their
# own each, from port 8768 on.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$(cd ../.. && pwd)"

package="${ISARWINKEL_PACKAGE:-}"
region="$root/data/regions/isarwinkel-achensee"
if [ -z "$package" ] && [ -f "$region/manifest.json" ]; then
  package="$region"
elif [ -z "$package" ] && [ -f "$region/routing.tar" ]; then
  package="$PWD/build/isarwinkel-achensee"
  if [ ! "$package/manifest.json" -nt "$region/routing.tar" ]; then
    rm -rf "$package"
    mkdir -p "$package"
    cp -c "$region/routing.tar" "$package/" 2>/dev/null || cp "$region/routing.tar" "$package/"
    size=$(stat -f %z "$package/routing.tar")
    sum=$(shasum -a 256 "$package/routing.tar" | cut -d' ' -f1)
    cat > "$package/manifest.json" <<JSON
{
  "format": 1,
  "id": "isarwinkel-achensee",
  "name": "Isarwinkel – Achensee (nur Routing, Test)",
  "bbox": [11.35, 47.35, 11.95, 47.80],
  "version": "202611150000",
  "attribution": ["© OpenStreetMap-Mitwirkende (ODbL)"],
  "routing": $(cat "$region/routing.json"),
  "files": [{ "name": "routing.tar", "size": $size, "sha256": "$sum" }],
  "size": $size
}
JSON
  fi
fi
# xcodebuild hands variables named TEST_RUNNER_… to the tests, without the prefix.
if [ -n "$package" ]; then
  export TEST_RUNNER_ISARWINKEL_PACKAGE="$package"
fi

destination="platform=iOS Simulator,name=${SIMULATOR:-iPhone 17}"
# The simulator shares the Mac's network.
share_host=127.0.0.1
if [ -n "${DEVICE:-}" ]; then
  # The Mac's files are out of reach there: the test takes the installed region.
  destination="id=$DEVICE"
  unset TEST_RUNNER_ISARWINKEL_PACKAGE
  export TEST_RUNNER_ISARWINKEL_INSTALLED=1
  # A device reaches the Mac over the WLAN, if at all.
  share_host="$(ipconfig getifaddr en0 || true)"
fi

# The desktop's share, without the desktop app: the fixture region and a route.
cargo build --release --manifest-path "$root/Cargo.toml" -p core-share --bin share-serve
share_serve="${CARGO_TARGET_DIR:-$root/target}/release/share-serve"
share_data="$(mktemp -d)"
share_pids=()
pair_dir="$share_data/pair"
trap 'kill "${share_pids[@]}" 2>/dev/null || true; [ -f "$pair_dir/pids" ] && kill $(cat "$pair_dir/pids") 2>/dev/null; rm -rf "$share_data"' EXIT
share_port="${SHARE_PORT:-8766}"
serve() { # <name> <port> [options of share-serve]
  local name="$1" port="$2"
  shift 2
  "$share_serve" --data "$share_data/$name" --port "$port" --seed-region "$root/fixtures/regions/mini" \
    --seed-route "Sylvenstein Test=47.572,11.545;47.578,11.555" "$@" > "$share_data/$name.log" 2>&1 &
  share_pids+=($!)
  for _ in $(seq 50); do
    grep -q '^serving ' "$share_data/$name.log" && return
    sleep 0.1
  done
  echo "share-serve did not start on port $port:" >&2
  cat "$share_data/$name.log" >&2
  exit 1
}
serve fast "$share_port"
# 200 KiB/s: the fixture takes about four seconds. A second region, so that a
# row can be opened while the first one loads.
serve slow "$((share_port + 1))" --throttle 200 --seed-region "$root/fixtures/regions/mini-contours"
if [ -n "$share_host" ]; then
  export TEST_RUNNER_SHARE_URL="http://$share_host:$share_port/"
  export TEST_RUNNER_SHARE_SLOW_URL="http://$share_host:$((share_port + 1))/"
fi

# Base for the tests of sending tours: each test asks for a pairing code by
# writing `<name>.want`, gets a new share-serve --pair with a folder of its own
# on the next port, and reads the code from `<name>.code`. The code is valid
# once and for 10 minutes, so it is made when the test needs it. It holds a key:
# it stays in this folder, which goes at the end. Only the simulator reaches
# 127.0.0.1, the address in the code; a device does not.
pair_broker() {
  local port=$((share_port + 2)) want name data code
  while true; do
    for want in "$pair_dir"/*.want; do
      [ -e "$want" ] || continue
      name="$(basename "$want" .want)"
      rm -f "$want"
      data="$share_data/pair-$port"
      "$share_serve" --data "$data" --port "$port" --pair > "$data.log" 2>&1 &
      echo $! >> "$pair_dir/pids"
      code=""
      for _ in $(seq 100); do
        code="$(sed -n 's/^pair //p' "$data.log")"
        [ -n "$code" ] && break
        sleep 0.1
      done
      printf '%s' "$code" > "$pair_dir/$name.tmp"
      mv "$pair_dir/$name.tmp" "$pair_dir/$name.code"
      port=$((port + 1))
    done
    sleep 0.2
  done
}
if [ -z "${DEVICE:-}" ]; then
  mkdir -p "$pair_dir"
  pair_broker &
  share_pids+=($!)
  export TEST_RUNNER_PAIR_DIR="$pair_dir"
fi

xcodegen generate --quiet
xcodebuild test -project ZeroGridTrail.xcodeproj -scheme ZeroGridTrail -destination "$destination" "$@"
