# Sourced by the scripts of the Android app: where the SDK, the AVD and the
# Gradle cache live. Anything already set (CI) wins.
android_root="${ZEROGRID_ANDROID_ROOT:-/mnt/data_ssd/Coding/zerogrid/android}"
export ANDROID_HOME="${ANDROID_HOME:-$android_root/sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -n 1)}"
export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-$android_root/avd}"
# Keeps the caches off the system disk.
export GRADLE_USER_HOME="${GRADLE_USER_HOME:-$android_root/gradle}"
export ANDROID_USER_HOME="${ANDROID_USER_HOME:-$android_root/user}"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"
