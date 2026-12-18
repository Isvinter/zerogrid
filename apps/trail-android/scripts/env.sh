# Sourced by the scripts of the Android app: where the SDK, the AVD and the
# Gradle cache live. Anything already set (CI) wins. The SSD folder is only used where it
# exists, so that a runner keeps its own SDK and Gradle's default cache.
android_root="${ZEROGRID_ANDROID_ROOT:-/mnt/data_ssd/Coding/zerogrid/android}"
if [ -d "$android_root" ]; then
  export ANDROID_HOME="${ANDROID_HOME:-$android_root/sdk}"
  export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-$android_root/avd}"
  # Keeps the caches off the system disk.
  export GRADLE_USER_HOME="${GRADLE_USER_HOME:-$android_root/gradle}"
  export ANDROID_USER_HOME="${ANDROID_USER_HOME:-$android_root/user}"
fi
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "${ANDROID_HOME:-/nonexistent}"/ndk/* 2>/dev/null | sort -V | tail -n 1)}"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"
