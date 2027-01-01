#!/usr/bin/env bash
#
# build-android-ffmpeg.sh — cross-compile pinned FFmpeg + FFprobe (with
# MediaCodec NDK hardware H.264/HEVC encoding, libx264, libwebp, libmp3lame,
# and libopus) for Android using the Android NDK, and install them as:
#   src-tauri/gen/android/app/src/main/jniLibs/<abi>/libffmpeg.so
#   src-tauri/gen/android/app/src/main/jniLibs/<abi>/libffprobe.so
#
# Usage: bash scripts/build-android-ffmpeg.sh [arm64-v8a|armeabi-v7a|x86_64|x86]
set -euo pipefail

ABI="${1:-arm64-v8a}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
JNI_DIR="$REPO_ROOT/src-tauri/gen/android/app/src/main/jniLibs/$ABI"
mkdir -p "$JNI_DIR"

if [[ -s "$JNI_DIR/libffmpeg.so" && -s "$JNI_DIR/libffprobe.so" ]]; then
  echo "✓ Android FFmpeg binaries already present in $JNI_DIR"
  chmod 755 "$JNI_DIR/libffmpeg.so" "$JNI_DIR/libffprobe.so"
  exit 0
fi

NDK="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-${NDK_HOME:-}}}"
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
    GNU_HOST="aarch64-linux-gnu"
    ARCH="aarch64"
    CPU="armv8-a"
    ELF_MACHINE="AArch64"
    FF_EXTRA_ARCH=""
    ;;
  armeabi-v7a)
    TARGET="armv7a-linux-androideabi"
    GNU_HOST="arm-linux-gnueabihf"
    ARCH="arm"
    CPU="armv7-a"
    ELF_MACHINE="ARM"
    FF_EXTRA_ARCH="--enable-neon --disable-asm"
    ;;
  x86_64)
    TARGET="x86_64-linux-android"
    GNU_HOST="x86_64-linux-gnu"
    ARCH="x86_64"
    CPU="x86-64"
    ELF_MACHINE="Advanced Micro Devices X86-64"
    FF_EXTRA_ARCH=""
    ;;
  x86)
    TARGET="i686-linux-android"
    GNU_HOST="i686-linux-gnu"
    ARCH="x86"
    CPU="i686"
    ELF_MACHINE="Intel 80386"
    FF_EXTRA_ARCH="--disable-asm"
    ;;
  *)
    echo "Unsupported ABI: $ABI" >&2
    exit 1
    ;;
esac

CC="$TOOLCHAIN/bin/${TARGET}${API}-clang"
CXX="$TOOLCHAIN/bin/${TARGET}${API}-clang++"
AR="$TOOLCHAIN/bin/llvm-ar"
NM="$TOOLCHAIN/bin/llvm-nm"
RANLIB="$TOOLCHAIN/bin/llvm-ranlib"
STRIP="$TOOLCHAIN/bin/llvm-strip"
READELF="$TOOLCHAIN/bin/llvm-readelf"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
PREFIX="$WORK/prefix"
mkdir -p "$PREFIX"

FFMPEG_VER="9.1"
FFMPEG_SHA256="1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433"
LIBWEBP_VER="1.6.0"
LIBWEBP_SHA256="e4ab7009bf0629fd11982d4c2aa83964cf244cffba7347ecd39019a9e38c4564"
LAME_VER="3.100"
LAME_SHA256="ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e"
OPUS_VER="1.5.2"
OPUS_SHA256="65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1"
X264_COMMIT="b35605ace3ddf7c1a5d67a2eb553f034aef41d55"

echo "→ Downloading & verifying libwebp $LIBWEBP_VER…"
curl -fsSL --retry 3 "https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-${LIBWEBP_VER}.tar.gz" -o "$WORK/libwebp.tar.gz"
echo "$LIBWEBP_SHA256  $WORK/libwebp.tar.gz" | sha256sum -c -
tar -xzf "$WORK/libwebp.tar.gz" -C "$WORK"

echo "→ Building libwebp (including libsharpyuv + libwebpmux) for $ABI…"
mkdir -p "$WORK/build-webp"
cd "$WORK/build-webp"
CC="$CC" CXX="$CXX" AR="$AR" RANLIB="$RANLIB" CFLAGS="-O3 -fPIC" \
  "$WORK/libwebp-${LIBWEBP_VER}/configure" \
  --host="$TARGET" --prefix="$PREFIX" \
  --enable-static --disable-shared \
  --enable-libwebpmux \
  --disable-gl --disable-sdl --disable-png --disable-jpeg --disable-tiff --disable-gif --disable-wic
make -j"$(nproc)"
make install

echo "→ Downloading & verifying LAME $LAME_VER…"
curl -fsSL --retry 3 "https://downloads.sourceforge.net/project/lame/lame/${LAME_VER}/lame-${LAME_VER}.tar.gz" -o "$WORK/lame.tar.gz"
echo "$LAME_SHA256  $WORK/lame.tar.gz" | sha256sum -c -
tar -xzf "$WORK/lame.tar.gz" -C "$WORK"

echo "→ Building libmp3lame for $ABI…"
mkdir -p "$WORK/build-lame"
cd "$WORK/build-lame"
CC="$CC" AR="$AR" RANLIB="$RANLIB" CFLAGS="-O3 -fPIC" \
  "$WORK/lame-${LAME_VER}/configure" \
  --host="$GNU_HOST" --prefix="$PREFIX" \
  --enable-static --disable-shared \
  --disable-frontend --disable-decoder --disable-gtktest --with-pic
make -j"$(nproc)"
make install

echo "→ Downloading & verifying libopus $OPUS_VER…"
curl -fsSL --retry 3 "https://downloads.xiph.org/releases/opus/opus-${OPUS_VER}.tar.gz" -o "$WORK/opus.tar.gz"
echo "$OPUS_SHA256  $WORK/opus.tar.gz" | sha256sum -c -
tar -xzf "$WORK/opus.tar.gz" -C "$WORK"

echo "→ Building libopus for $ABI…"
mkdir -p "$WORK/build-opus"
cd "$WORK/build-opus"
CC="$CC" AR="$AR" RANLIB="$RANLIB" CFLAGS="-O3 -fPIC" \
  "$WORK/opus-${OPUS_VER}/configure" \
  --host="$TARGET" --prefix="$PREFIX" \
  --enable-static --disable-shared \
  --disable-doc --disable-extra-programs --with-pic
make -j"$(nproc)"
make install

echo "→ Cloning x264 ($X264_COMMIT)…"
git clone --depth 1 https://code.videolan.org/videolan/x264.git "$WORK/x264"
cd "$WORK/x264"
git fetch --depth 1 origin "$X264_COMMIT" && git checkout "$X264_COMMIT"
X264_ASM_FLAG=""
if [[ "$ABI" != "arm64-v8a" ]]; then
  X264_ASM_FLAG="--disable-asm"
fi
CC="$CC" AS="$CC" AR="$AR" RANLIB="$RANLIB" STRIP="$STRIP" \
  ./configure --host="$TARGET" --prefix="$PREFIX" \
  --enable-static --disable-cli $X264_ASM_FLAG --enable-pic
make -j"$(nproc)"
make install

echo "→ Verifying static pkg-config resolution…"
export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
export PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig"
pkg-config --static --exists --print-errors "libwebp >= 0.2.0"
pkg-config --static --exists --print-errors "x264"
pkg-config --static --exists --print-errors "opus"

echo "→ Downloading & verifying FFmpeg $FFMPEG_VER…"
curl -fsSL --retry 3 "https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VER}.tar.xz" -o "$WORK/ffmpeg.tar.xz"
echo "$FFMPEG_SHA256  $WORK/ffmpeg.tar.xz" | sha256sum -c -
tar -xJf "$WORK/ffmpeg.tar.xz" -C "$WORK"

echo "→ Building FFmpeg + FFprobe for $ABI…"
cd "$WORK/ffmpeg-${FFMPEG_VER}"
./configure \
  --prefix="$PREFIX" \
  --pkg-config=pkg-config \
  --pkg-config-flags="--static" \
  --target-os=android \
  --arch="$ARCH" \
  --cpu="$CPU" \
  --cc="$CC" \
  --cxx="$CXX" \
  --ar="$AR" \
  --nm="$NM" \
  --ranlib="$RANLIB" \
  --strip="$STRIP" \
  --enable-cross-compile \
  --enable-pic \
  --enable-gpl \
  --enable-jni \
  --enable-mediacodec \
  --enable-libx264 \
  --enable-libwebp \
  --enable-libmp3lame \
  --enable-libopus \
  --enable-zlib \
  --disable-vulkan \
  --disable-avdevice \
  --disable-devices \
  --disable-network \
  --disable-ffplay \
  --disable-doc \
  --disable-htmlpages \
  --disable-manpages \
  --disable-podpages \
  --disable-txtpages \
  --disable-debug \
  --disable-shared \
  --enable-static \
  --disable-encoders \
  --enable-encoder=h264_mediacodec,hevc_mediacodec,libx264,mpeg4,flv,wmv2,mpeg2video,libwebp,mjpeg,png,gif,bmp,tiff,tga,ppm,libmp3lame,libopus,aac,flac,alac,wmav2,ac3,mp2,pcm_s16le,pcm_s16be,rawvideo,wrapped_avframe \
  --disable-muxers \
  --enable-muxer=mp4,mov,ipod,matroska,webm,avi,asf,flv,mpegts,mpeg,ogg,opus,mp3,adts,flac,wav,aiff,ac3,webp,image2,gif,mjpeg,ico,null \
  --disable-protocols \
  --enable-protocol=file,pipe \
  $FF_EXTRA_ARCH \
  --extra-cflags="-I$PREFIX/include -O2 -fPIE -ffunction-sections -fdata-sections" \
  --extra-ldflags="-L$PREFIX/lib -Wl,-z,max-page-size=16384 -Wl,--gc-sections -lmediandk -landroid" \
  --extra-ldexeflags="-pie" \
  || {
    echo "ERROR: FFmpeg ./configure failed — last 120 lines of ffbuild/config.log:" >&2
    tail -n 120 ffbuild/config.log >&2 || true
    exit 1
  }

make -j"$(nproc)" ffmpeg ffprobe
cp ffmpeg "$JNI_DIR/libffmpeg.so"
cp ffprobe "$JNI_DIR/libffprobe.so"
"$STRIP" "$JNI_DIR/libffmpeg.so" "$JNI_DIR/libffprobe.so"
chmod 755 "$JNI_DIR/libffmpeg.so" "$JNI_DIR/libffprobe.so"

for BIN in "$JNI_DIR/libffmpeg.so" "$JNI_DIR/libffprobe.so"; do
  test -s "$BIN"
  HDR="$("$READELF" -h "$BIN")"
  grep -q "Type:[[:space:]]*DYN" <<< "$HDR" || {
    echo "ERROR: $BIN is not a PIE executable (ET_DYN)!" >&2
    echo "$HDR" >&2
    exit 1
  }
  grep -q "Machine:[[:space:]]*$ELF_MACHINE" <<< "$HDR" || {
    echo "ERROR: $BIN has wrong ELF architecture (expected $ELF_MACHINE)!" >&2
    echo "$HDR" >&2
    exit 1
  }
done

if ! "$READELF" -d "$JNI_DIR/libffmpeg.so" | grep -q "libmediandk.so"; then
  echo "ERROR: libffmpeg.so does not link libmediandk.so — MediaCodec would be unavailable!" >&2
  exit 1
fi

echo "✓ Built and verified Android PIE sidecars in $JNI_DIR:"
ls -lh "$JNI_DIR/libffmpeg.so" "$JNI_DIR/libffprobe.so"
