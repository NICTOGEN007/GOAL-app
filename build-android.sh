#!/usr/bin/env bash
# Builds the Rust library for Android and packages the APK.
#
# Needs: rustup target aarch64-linux-android, cargo-ndk, a JDK (17+),
# and the Android SDK with platform 35, build-tools 35 and an NDK.
#   export ANDROID_HOME=~/Android/Sdk
#   export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/<version>
#
# Usage: ./build-android.sh [debug|release]
set -euo pipefail
cd "$(dirname "$0")"

: "${ANDROID_HOME:?Set ANDROID_HOME to your Android SDK}"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to your NDK}"
export ANDROID_NDK_ROOT="$ANDROID_NDK_HOME"
# Slint compiles a small Java helper and needs to be told which android.jar to use.
export ANDROID_JAR="${ANDROID_JAR:-$(ls -d "$ANDROID_HOME"/platforms/android-* | sort -V | tail -1)/android.jar}"

MODE="${1:-release}"
ABIS="${ABIS:-arm64-v8a}"

TARGETS=()
for abi in $ABIS; do TARGETS+=(-t "$abi"); done

cargo ndk "${TARGETS[@]}" --platform 26 -o android/app/src/main/jniLibs build --release --lib

cd android

# The signing key is not kept in the repository. One is made on first build;
# keep it, because Android only installs an update signed with the same key.
if [ ! -f local.keystore ]; then
  keytool -genkeypair -keystore local.keystore -storepass roadmap-local -keypass roadmap-local \
    -alias roadmap -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Roadmap Tracker local build"
  echo "Created android/local.keystore. Back it up."
fi

if [ "$MODE" = "debug" ]; then
  ./gradlew --no-daemon assembleDebug
  echo "APK: android/app/build/outputs/apk/debug/app-debug.apk"
else
  ./gradlew --no-daemon assembleRelease
  echo "APK: android/app/build/outputs/apk/release/app-release.apk"
fi
