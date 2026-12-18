#!/bin/bash
# Builds the Rust core for Android (jniLibs, arm64-v8a and x86_64), for this
# machine (app/build/host, for the unit tests) and the Kotlin bindings
# (app/build/generated/uniffi), and `share-serve`, the server that the unit tests of the
# region manager start. `--host-only` skips the Android targets.
# Needs: rustup target add aarch64-linux-android x86_64-linux-android
set -euo pipefail

android="$(cd "$(dirname "$0")/.." && pwd)"
root="$(cd "$android/../.." && pwd)"
source "$android/scripts/env.sh"
cd "$root"

host_only=0
[ "${1:-}" = "--host-only" ] && host_only=1

target_dir="${CARGO_TARGET_DIR:-$root/target}"
# Also for the C code in the core (SQLite); API 33 is the app's minSdk.
api=33
llvm="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"

# The crate type is given here, not in Cargo.toml, so that the iOS build stays as it is.
build() {
  local target="$1"
  shift
  cargo rustc --release -p core-ffi --target "$target" --crate-type cdylib -- "$@"
}

if [ "$host_only" = 0 ]; then
  for pair in aarch64-linux-android:arm64-v8a x86_64-linux-android:x86_64; do
    target="${pair%%:*}"
    abi="${pair##*:}"
    underscored="${target//-/_}"
    upper="$(echo "$underscored" | tr '[:lower:]' '[:upper:]')"
    export "CC_$underscored=$llvm/${target}${api}-clang"
    export "AR_$underscored=$llvm/llvm-ar"
    export "CARGO_TARGET_${upper}_LINKER=$llvm/${target}${api}-clang"
    # Pages of 16 KB, which Android 15+ devices may require.
    build "$target" -C link-arg=-Wl,-z,max-page-size=16384
    mkdir -p "$android/app/src/main/jniLibs/$abi"
    cp "$target_dir/$target/release/liboutdoor_core.so" "$android/app/src/main/jniLibs/$abi/"
  done
fi

host="$(rustc -vV | sed -n 's/^host: //p')"
cargo rustc --release -p core-ffi --target "$host" --crate-type cdylib
mkdir -p "$android/app/build/host"
cp "$target_dir/$host/release/liboutdoor_core.so" "$android/app/build/host/"

generated="$android/app/build/generated/uniffi"
rm -rf "$generated"
cargo run -p core-ffi --features bindgen --bin uniffi-bindgen -- generate \
  --library "$android/app/build/host/liboutdoor_core.so" \
  --language kotlin --no-format \
  --config crates/core-ffi/uniffi.kotlin.toml \
  --out-dir "$generated"

# The unit tests of the region manager start it (target/debug/share-serve).
cargo build -p core-share --bin share-serve
