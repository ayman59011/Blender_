#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ANDROID_HOME="${ANDROID_HOME:-/opt/android-sdk}"
NDK_DIR="${NDK_DIR:-$ANDROID_HOME/ndk/28.2.13676358}"
BUILD_TOOLS="${BUILD_TOOLS:-$ANDROID_HOME/build-tools/35.0.0}"
PLATFORM_JAR="$ANDROID_HOME/platforms/android-35/android.jar"
TOOLCHAIN="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin"

AAPT2="$BUILD_TOOLS/aapt2"
D8="$BUILD_TOOLS/d8"
ZIPALIGN="$BUILD_TOOLS/zipalign"
APKSIGNER="$BUILD_TOOLS/apksigner"

BUILD_DIR="$ROOT/build_out"
APK_UNALIGNED="$BUILD_DIR/blender-rs-unaligned.apk"
APK_ALIGNED="$BUILD_DIR/blender-rs-aligned.apk"
APK_OUT="$ROOT/blender-mobile-rs.apk"
KEYSTORE="$BUILD_DIR/debug.keystore"

echo "==> Cleaning build directory..."
rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR/compiled_res" "$BUILD_DIR/gen" "$BUILD_DIR/classes" "$BUILD_DIR/dex" \
         "$BUILD_DIR/stage/lib/arm64-v8a" "$BUILD_DIR/stage/lib/x86_64"

echo "==> Building Rust native library (arm64-v8a)..."
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android24-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --manifest-path "$ROOT/Cargo.toml" --target aarch64-linux-android --release

echo "==> Building Rust native library (x86_64)..."
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$TOOLCHAIN/x86_64-linux-android24-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --manifest-path "$ROOT/Cargo.toml" --target x86_64-linux-android --release

cp "$ROOT/target/aarch64-linux-android/release/libblender_mobile_rs.so" "$BUILD_DIR/stage/lib/arm64-v8a/"
cp "$ROOT/target/x86_64-linux-android/release/libblender_mobile_rs.so" "$BUILD_DIR/stage/lib/x86_64/"

echo "==> Compiling Android resources with aapt2..."
"$AAPT2" compile --dir "$ROOT/android/res" -o "$BUILD_DIR/compiled_res/res.zip"
"$AAPT2" link \
    -I "$PLATFORM_JAR" \
    --manifest "$ROOT/android/AndroidManifest.xml" \
    -o "$APK_UNALIGNED" \
    --java "$BUILD_DIR/gen" \
    "$BUILD_DIR/compiled_res/res.zip" \
    --auto-add-overlay

echo "==> Compiling Java sources..."
javac --release 11 \
    -classpath "$PLATFORM_JAR" \
    -d "$BUILD_DIR/classes" \
    "$BUILD_DIR/gen/com/blenderrs/app/R.java" \
    "$ROOT/android/src/com/blenderrs/app/NativeBridge.java" \
    "$ROOT/android/src/com/blenderrs/app/BlenderGLSurfaceView.java" \
    "$ROOT/android/src/com/blenderrs/app/MainActivity.java"

echo "==> Converting bytecode to DEX with d8..."
"$D8" --min-api 24 --lib "$PLATFORM_JAR" --output "$BUILD_DIR/dex" \
    $(find "$BUILD_DIR/classes" -name "*.class")

echo "==> Packaging classes.dex and Rust .so libraries into APK..."
cp "$BUILD_DIR/dex/classes.dex" "$BUILD_DIR/stage/classes.dex"
(
    cd "$BUILD_DIR/stage"
    zip -r -q "$APK_UNALIGNED" classes.dex lib/
)

echo "==> Zip-aligning APK..."
"$ZIPALIGN" -f -p 4 "$APK_UNALIGNED" "$APK_ALIGNED"

if [ ! -f "$KEYSTORE" ]; then
    echo "==> Generating signing keystore..."
    keytool -genkeypair -v \
        -keystore "$KEYSTORE" \
        -storepass android \
        -keypass android \
        -alias blender_rs_key \
        -keyalg RSA \
        -keysize 2048 \
        -validity 10000 \
        -dname "CN=Blender Mobile RS, O=Rust3D, C=SA" >/dev/null 2>&1
fi

echo "==> Signing APK..."
"$APKSIGNER" sign \
    --ks "$KEYSTORE" \
    --ks-key-alias blender_rs_key \
    --ks-pass pass:android \
    --key-pass pass:android \
    --out "$APK_OUT" \
    "$APK_ALIGNED"

echo "==> Verifying APK..."
"$APKSIGNER" verify --verbose "$APK_OUT" | head -n 12
ls -lh "$APK_OUT"
echo "DONE: $APK_OUT"
