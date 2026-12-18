#!/usr/bin/env bash
#
# build-android-ffmpeg.sh — cross-compile pinned FFmpeg + FFprobe (with libx264
# and libwebp) for Android using the Android NDK, and install them as:
#   src-tauri/gen/android/app/src/main/jniLibs/<abi>/libffmpeg.so
#   src-tauri/gen/android/app/src/main/jniLibs/<abi>/libffprobe.so
#
# Usage: bash scripts/build-android-ffmpeg.sh [arm64-v8a|x86_64]
set -euo pipefail

ABI="${1:-arm64-v8a}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
JNI_DIR="$REPO_ROOT/src-tauri/gen/android/app/src/main/jniLibs/$ABI"
mkdir -p "$JNI_DIR"

if [[ -f "$JNI_DIR/libffmpeg.so" && -f "$JNI_DIR/libffprobe.so" ]]; then
  echo "✓ Android FFmpeg binaries already present in $JNI_DIR"
  exit 0
fi

NDK="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
if [[ -z "$NDK" ]]; then
  echo "ERROR: ANDROID_NDK_HOME is not set" >&2
  exit 1
fi

HOST_TAG="linux-x86_64"
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG"
API=24

case "$ABI" in
  arm64-v8a)
    TARGET="aarch64-linux-android"
    ARCH="aarch64"
    CPU="armv8-a"
    ;;
  x86_64)
    TARGET="x86_64-linux-android"
    ARCH="x86_64"
    CPU="x86-64"
    ;;
  *)
    echo "Unsupported ABI: $ABI" >&2
    exit 1
    ;;
esac

CC="$TOOLCHAIN/bin/${TARGET}${API}-clang"
CXX="$TOOLCHAIN/bin/${TARGET}${API}-clang++"
AR="$TOOLCHAIN/bin/llvm-ar"
RANLIB="$TOOLCHAIN/bin/llvm-ranlib"
STRIP="$TOOLCHAIN/bin/llvm-strip"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
PREFIX="$WORK/prefix"
mkdir -p "$PREFIX"

FFMPEG_VER="9.1"
FFMPEG_SHA256="1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433"
LIBWEBP_VER="1.6.0"
LIBWEBP_SHA256="e4ab7009bf0629fd11982d4c2aa83964cf244cffba7347ecd39019a9e38c4564"
X264_COMMIT="b35605ace3ddf7c1a5d67a2eb553f034aef41d55"

echo "→ Downloading & verifying libwebp $LIBWEBP_VER…"
curl -fsSL "https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-${LIBWEBP_VER}.tar.gz" -o "$WORK/libwebp.tar.gz"
echo "$LIBWEBP_SHA256  $WORK/libwebp.tar.gz" | sha256sum -c -
tar -xzf "$WORK/libwebp.tar.gz" -C "$WORK"

echo "→ Building libwebp for $ABI…"
mkdir -p "$WORK/build-webp"
cd "$WORK/build-webp"
CC="$CC" CXX="$CXX" AR="$AR" RANLIB="$RANLIB" \
  "$WORK/libwebp-${LIBWEBP_VER}/configure" \
  --host="$TARGET" --prefix="$PREFIX" \
  --enable-static --disable-shared \
  --disable-gl --disable-sdl --disable-png --disable-jpeg --disable-tiff --disable-gif --disable-wic
make -j"$(nproc)"
make install

echo "→ Cloning x264 ($X264_COMMIT)…"
git clone --depth 1 https://code.videolan.org/videolan/x264.git "$WORK/x264"
cd "$WORK/x264"
git fetch --depth 1 origin "$X264_COMMIT" && git checkout "$X264_COMMIT"
CC="$CC" AR="$AR" RANLIB="$RANLIB" STRIP="$STRIP" \
  ./configure --host="$TARGET" --prefix="$PREFIX" \
  --enable-static --disable-cli --disable-asm --enable-pic
make -j"$(nproc)"
make install

echo "→ Downloading & verifying FFmpeg $FFMPEG_VER…"
curl -fsSL "https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VER}.tar.xz" -o "$WORK/ffmpeg.tar.xz"
echo "$FFMPEG_SHA256  $WORK/ffmpeg.tar.xz" | sha256sum -c -
tar -xJf "$WORK/ffmpeg.tar.xz" -C "$WORK"

echo "→ Building FFmpeg + FFprobe for $ABI…"
cd "$WORK/ffmpeg-${FFMPEG_VER}"
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
export PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig"
./configure \
  --prefix="$PREFIX" \
  --pkg-config=pkg-config \
  --target-os=android \
  --arch="$ARCH" \
  --cpu="$CPU" \
  --cc="$CC" \
  --cxx="$CXX" \
  --ar="$AR" \
  --ranlib="$RANLIB" \
  --strip="$STRIP" \
  --enable-cross-compile \
  --enable-pic \
  --enable-gpl \
  --enable-libx264 \
  --enable-libwebp \
  --disable-doc \
  --disable-debug \
  --disable-shared \
  --enable-static \
  --extra-cflags="-I$PREFIX/include -O3" \
  --extra-ldflags="-L$PREFIX/lib"

make -j"$(nproc)" ffmpeg ffprobe
cp ffmpeg "$JNI_DIR/libffmpeg.so"
cp ffprobe "$JNI_DIR/libffprobe.so"
"$STRIP" "$JNI_DIR/libffmpeg.so" "$JNI_DIR/libffprobe.so"
chmod 755 "$JNI_DIR/libffmpeg.so" "$JNI_DIR/libffprobe.so"
echo "✓ Built Android sidecars in $JNI_DIR"
