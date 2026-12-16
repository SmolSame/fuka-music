#!/bin/bash
# Compiles the Rust core for Android and writes its Kotlin bindings where the app picks them up.
#
#   build-core.sh [--debug] [abi...]     the abis default to arm64-v8a, which every current phone is
#
# It needs ANDROID_HOME with an NDK in it, and clang for the bindings made while compiling.
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")/.."
profile=release
if [ "${1:-}" = --debug ]; then profile=dev; shift; fi
abis=("${@:-arm64-v8a}")
# the oldest Android the app installs on, as `minSdk` in app/build.gradle.kts says
api=29

ndk="${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}"
tools="$ndk/toolchains/llvm/prebuilt/linux-x86_64"
app=android/app/src/main
# the bindings and other build scripts run on this machine, so each target gets its own folder
target="${CARGO_TARGET_DIR:-target/android}"
export CARGO_TARGET_DIR="$target"
# the bindings are read from the library's symbols, so it is stripped only once they are written
export CARGO_PROFILE_RELEASE_STRIP=none

for abi in "${abis[@]}"; do
  case "$abi" in
    arm64-v8a) triple=aarch64-linux-android ;;
    x86_64) triple=x86_64-linux-android ;;
    *) echo "unknown abi $abi" >&2; exit 1 ;;
  esac
  rustup target add "$triple" 2>/dev/null
  name="${triple//-/_}"
  upper="$(tr a-z A-Z <<< "$name")"
  export "CC_$name=$tools/bin/$triple$api-clang"
  export "CXX_$name=$tools/bin/$triple$api-clang++"
  export "AR_$name=$tools/bin/llvm-ar"
  export "CARGO_TARGET_${upper}_LINKER=$tools/bin/$triple$api-clang"
  # Android 15 devices may page memory in 16 KiB
  export "CARGO_TARGET_${upper}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  export "BINDGEN_EXTRA_CLANG_ARGS_$name=--sysroot=$tools/sysroot"
  cargo build --locked --profile "$profile" --target "$triple" --package mobile --lib

  folder="$profile"
  if [ "$profile" = dev ]; then folder=debug; fi
  built="$target/$triple/$folder/libfuka_mobile.so"
  mkdir -p "$app/jniLibs/$abi"
  "$tools/bin/llvm-strip" --strip-debug -o "$app/jniLibs/$abi/libfuka_mobile.so" "$built"
done

rm -rf "$app/java/uniffi"
cargo run --locked --package mobile-bindgen -- \
  generate --library "$built" --language kotlin --no-format --out-dir "$app/java"
# the page that mints YouTube's tokens runs the same script on the desktop
mkdir -p "$app/assets"
cp crates/state/src/potoken.js "$app/assets/"
ls -l "$app"/jniLibs/*/libfuka_mobile.so
