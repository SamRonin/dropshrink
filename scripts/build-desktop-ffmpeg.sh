#!/usr/bin/env bash
#
# build-desktop-ffmpeg.sh — compile **minimal, pinned, SHA-256 verified**
# FFmpeg and FFprobe binaries with TWO independent profiles:
#   * ffmpeg  — keeps all codecs, muxers, demuxers, filters, lavfi, file/pipe
#               protocols, and platform HW encoders required by DropShrink;
#               strips ffplay, ffprobe, docs, debug symbols, network, unused
#               devices/encoders/muxers/filters.
#   * ffprobe — keeps ONLY decoders, demuxers, parsers, file/pipe protocols,
#               and JSON stream/format probing; strips ALL encoders, muxers,
#               filters, hwaccels, and devices.
#
# Supports Linux (x86_64, aarch64), macOS (aarch64, x86_64 cross-compile), and
# Windows MSYS2 (MINGW64 x86_64, CLANGARM64 aarch64 — called via
# scripts/build-desktop-ffmpeg.ps1).
#
# Usage:
#   bash scripts/build-desktop-ffmpeg.sh [triple] [--link-mode static|shared] [--compare-links]
set -euo pipefail

TRIPLE=""
LINK_MODE="static"
COMPARE_LINKS=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --link-mode)
      LINK_MODE="${2:?missing value for --link-mode}"
      shift 2
      ;;
    --compare-links)
      COMPARE_LINKS=1
      shift
      ;;
    *)
      if [[ -z "$TRIPLE" ]]; then
        TRIPLE="$1"
      fi
      shift
      ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
BIN_DIR="${DROPSHRINK_BIN_DIR:-$REPO_ROOT/src-tauri/binaries}"
mkdir -p "$BIN_DIR"

if [[ -z "$TRIPLE" ]]; then
  OS="$(uname -s)"
  ARCH="$(uname -m)"
  case "$OS/$ARCH" in
    Linux/x86_64)  TRIPLE="x86_64-unknown-linux-gnu" ;;
    Linux/aarch64) TRIPLE="aarch64-unknown-linux-gnu" ;;
    Darwin/arm64)  TRIPLE="aarch64-apple-darwin" ;;
    Darwin/x86_64) TRIPLE="x86_64-apple-darwin" ;;
    MINGW*|MSYS*)
      if [[ "$ARCH" == "aarch64" || "$ARCH" == "arm64" ]]; then
        TRIPLE="aarch64-pc-windows-msvc"
      else
        TRIPLE="x86_64-pc-windows-msvc"
      fi
      ;;
    *) echo "ERROR: Unsupported host $OS/$ARCH" >&2; exit 1 ;;
  esac
fi

# --- Pinned upstream sources & verified SHA-256 checksums --------------------
FFMPEG_VER="9.1"
FFMPEG_URL="https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VER}.tar.xz"
FFMPEG_SHA256="1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433"

X264_COMMIT="b35605ace3ddf7c1a5d67a2eb553f034aef41d55"

X265_VER="4.1"
X265_URL="https://bitbucket.org/multicoreware/x265_git/downloads/x265_${X265_VER}.tar.gz"
X265_SHA256="a31699c6a89806b74b0151e5e6a7df65de4b49050482fe5ebf8a4379d7af8f29"

LIBVPX_VER="1.15.2"
LIBVPX_URL="https://github.com/webmproject/libvpx/archive/refs/tags/v${LIBVPX_VER}.tar.gz"
LIBVPX_SHA256="26fcd3db88045dee380e581862a6ef106f49b74b6396ee95c2993a260b4636aa"

LIBWEBP_VER="1.6.0"
LIBWEBP_URL="https://storage.googleapis.com/downloads.webmproject.org/releases/webp/libwebp-${LIBWEBP_VER}.tar.gz"
LIBWEBP_SHA256="e4ab7009bf0629fd11982d4c2aa83964cf244cffba7347ecd39019a9e38c4564"

LAME_VER="3.100"
LAME_URL="https://downloads.sourceforge.net/project/lame/lame/${LAME_VER}/lame-${LAME_VER}.tar.gz"
LAME_SHA256="ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e"

OPUS_VER="1.5.2"
OPUS_URL="https://downloads.xiph.org/releases/opus/opus-${OPUS_VER}.tar.gz"
OPUS_SHA256="65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1"

LIBOGG_VER="1.3.5"
LIBOGG_URL="https://downloads.xiph.org/releases/ogg/libogg-${LIBOGG_VER}.tar.gz"
LIBOGG_SHA256="0eb4b4b9420a0f51db142ba3f9c64b333f826532dc0f48c6410ae51f4799b664"

LIBVORBIS_VER="1.3.7"
LIBVORBIS_URL="https://downloads.xiph.org/releases/vorbis/libvorbis-${LIBVORBIS_VER}.tar.gz"
LIBVORBIS_SHA256="0e982409a9c3fc82ee06e08205b1355e5c6aa4c36bca58146ef399621b0ce5ab"

SVTAV1_VER="3.0.2"
SVTAV1_URL="https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/v${SVTAV1_VER}/SVT-AV1-v${SVTAV1_VER}.tar.gz"
SVTAV1_SHA256="5af7f4376aa00a4dee32df04be1cdd1983c9940bcc019ee6b29bb8a216bae2f8"

NV_HEADERS_VER="12.2.72.0"
NV_HEADERS_URL="https://github.com/FFmpeg/nv-codec-headers/releases/download/n${NV_HEADERS_VER}/nv-codec-headers-${NV_HEADERS_VER}.tar.gz"
NV_HEADERS_SHA256="c295a2ba8a06434d4bdc5c2208f8a825285210d71d91d572329b2c51fd0d4d03"

# --- Helpers -----------------------------------------------------------------
sha_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

fetch_verified() {
  local url="$1" out="$2" expected="$3" label="$4"
  echo "-> Fetching ${label}..."
  curl -fsSL --retry 4 --retry-delay 3 --connect-timeout 20 --max-time 600 "$url" -o "$out"
  local actual
  actual="$(sha_of "$out")"
  if [[ "$actual" != "$expected" ]]; then
    echo "ERROR: SHA-256 mismatch for ${label} (expected ${expected}, got ${actual})" >&2
    exit 1
  fi
  echo "  OK SHA-256 verified: ${label}"
}

JOBS="$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)"
if (( JOBS > 8 )); then JOBS=8; fi

# --- Platform configuration --------------------------------------------------
EXT=""
IS_DARWIN=0
IS_LINUX=0
IS_WIN=0
FF_TARGET_OS=""
FF_ARCH=""
CROSS_FLAGS=()
PLATFORM_CFLAGS="-O2 -ffunction-sections -fdata-sections"
PLATFORM_LDFLAGS=""
STRIP_CMD="strip"
HOST_ARCH="$(uname -m)"

case "$TRIPLE" in
  x86_64-unknown-linux-gnu)
    IS_LINUX=1; FF_TARGET_OS="linux"; FF_ARCH="x86_64"
    PLATFORM_LDFLAGS="-Wl,--gc-sections"
    ;;
  aarch64-unknown-linux-gnu)
    IS_LINUX=1; FF_TARGET_OS="linux"; FF_ARCH="aarch64"
    PLATFORM_LDFLAGS="-Wl,--gc-sections"
    ;;
  aarch64-apple-darwin)
    IS_DARWIN=1; FF_TARGET_OS="darwin"; FF_ARCH="arm64"
    PLATFORM_CFLAGS="-O2 -arch arm64 -mmacosx-version-min=11.0 -ffunction-sections -fdata-sections"
    PLATFORM_LDFLAGS="-arch arm64 -mmacosx-version-min=11.0 -Wl,-dead_strip"
    STRIP_CMD="strip -x"
    ;;
  x86_64-apple-darwin)
    IS_DARWIN=1; FF_TARGET_OS="darwin"; FF_ARCH="x86_64"
    PLATFORM_CFLAGS="-O2 -arch x86_64 -mmacosx-version-min=11.0 -ffunction-sections -fdata-sections"
    PLATFORM_LDFLAGS="-arch x86_64 -mmacosx-version-min=11.0 -Wl,-dead_strip"
    STRIP_CMD="strip -x"
    if [[ "$HOST_ARCH" != "x86_64" ]]; then
      CROSS_FLAGS+=(--enable-cross-compile --arch=x86_64 --target-os=darwin --cc="clang -arch x86_64" --cxx="clang++ -arch x86_64")
    fi
    ;;
  x86_64-pc-windows-msvc)
    IS_WIN=1; EXT=".exe"; FF_TARGET_OS="mingw32"; FF_ARCH="x86_64"
    PLATFORM_CFLAGS="-O2 -ffunction-sections -fdata-sections"
    PLATFORM_LDFLAGS="-Wl,--gc-sections -static-libgcc -static-libstdc++"
    ;;
  aarch64-pc-windows-msvc)
    IS_WIN=1; EXT=".exe"; FF_TARGET_OS="mingw32"; FF_ARCH="aarch64"
    PLATFORM_CFLAGS="-O2 -ffunction-sections -fdata-sections"
    PLATFORM_LDFLAGS="-Wl,--gc-sections"
    ;;
  *)
    echo "ERROR: Unsupported triple: $TRIPLE" >&2
    exit 1
    ;;
esac

FF_OUT="$BIN_DIR/ffmpeg-$TRIPLE$EXT"
FP_OUT="$BIN_DIR/ffprobe-$TRIPLE$EXT"
MANIFEST="$BIN_DIR/manifest-$TRIPLE.sha256"
PIN_ID="custom-min/$FFMPEG_VER/$LINK_MODE/x264-${X264_COMMIT:0:8}/x265-$X265_VER/vpx-$LIBVPX_VER/webp-$LIBWEBP_VER/lame-$LAME_VER/opus-$OPUS_VER/vorbis-$LIBVORBIS_VER"

if [[ "$COMPARE_LINKS" -eq 0 && -f "$MANIFEST" && -f "$FF_OUT" && -f "$FP_OUT" ]]; then
  if grep -qx "# triple=$TRIPLE" "$MANIFEST" && grep -qx "# pin=$PIN_ID" "$MANIFEST"; then
    FF_HASH="$(sha_of "$FF_OUT")"
    FP_HASH="$(sha_of "$FP_OUT")"
    if grep -qx "$FF_HASH  $(basename "$FF_OUT")" "$MANIFEST" && grep -qx "$FP_HASH  $(basename "$FP_OUT")" "$MANIFEST"; then
      echo "OK Verified cached minimal FFmpeg/FFprobe for ${TRIPLE} (${LINK_MODE})"
      exit 0
    fi
  fi
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
PREFIX="$WORK/prefix"
SRC="$WORK/src"
mkdir -p "$PREFIX/lib/pkgconfig" "$SRC"

export PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
if [[ "$IS_DARWIN" -eq 1 && "$HOST_ARCH" != "$FF_ARCH" ]]; then
  # Do not accidentally link Homebrew host arm64 dylibs when cross-compiling x86_64.
  export PKG_CONFIG_LIBDIR="$PREFIX/lib/pkgconfig"
fi

CC_BIN="${CC:-cc}"
CXX_BIN="${CXX:-c++}"
if [[ "$IS_DARWIN" -eq 1 ]]; then
  CC_BIN="clang"
  CXX_BIN="clang++"
elif [[ "$IS_WIN" -eq 1 && "$FF_ARCH" == "aarch64" ]]; then
  CC_BIN="${CC:-clang}"
  CXX_BIN="${CXX:-clang++}"
elif [[ "$IS_WIN" -eq 1 ]]; then
  CC_BIN="${CC:-gcc}"
  CXX_BIN="${CXX:-g++}"
fi
AR_BIN="${AR:-$(command -v ar || command -v llvm-ar || echo ar)}"
RANLIB_BIN="${RANLIB:-$(command -v ranlib || command -v llvm-ranlib || echo ranlib)}"
NM_BIN="${NM:-$(command -v nm || command -v llvm-nm || echo nm)}"
if [[ "$IS_WIN" -eq 1 && "$FF_ARCH" == "aarch64" ]]; then
  export AR="$AR_BIN" RANLIB="$RANLIB_BIN" NM="$NM_BIN"
fi
if [[ "$IS_DARWIN" -eq 0 ]]; then
  STRIP_CMD="$(command -v strip || command -v llvm-strip || echo true)"
fi
WIN_TOOL_FLAGS=()
if [[ "$IS_WIN" -eq 1 ]]; then
  WIN_TOOL_FLAGS=(--cc="$CC_BIN" --cxx="$CXX_BIN" --ar="$AR_BIN" --ranlib="$RANLIB_BIN")
  if [[ "$FF_ARCH" == "aarch64" ]]; then
    WIN_TOOL_FLAGS+=(--arch=aarch64 --target-os=mingw32 --nm="$NM_BIN")
  fi
fi

# --- 1. Build static codec dependencies --------------------------------------
echo "=== Building pinned static codec dependencies for $TRIPLE ==="

# libogg
fetch_verified "$LIBOGG_URL" "$WORK/libogg.tar.gz" "$LIBOGG_SHA256" "libogg $LIBOGG_VER"
tar -xzf "$WORK/libogg.tar.gz" -C "$SRC"
mkdir -p "$WORK/b-ogg" && (cd "$WORK/b-ogg"
  OGG_HOST=""
  [[ "$IS_DARWIN" -eq 1 && "$FF_ARCH" == "x86_64" && "$HOST_ARCH" != "x86_64" ]] && OGG_HOST="--host=x86_64-apple-darwin"
  CC="$CC_BIN" CFLAGS="$PLATFORM_CFLAGS" LDFLAGS="$PLATFORM_LDFLAGS" \
    "$SRC/libogg-${LIBOGG_VER}/configure" --prefix="$PREFIX" --enable-static --disable-shared --with-pic $OGG_HOST \
    || { cat config.log >&2 || true; exit 1; }
  make -j"$JOBS" && make install
)

# libvorbis
fetch_verified "$LIBVORBIS_URL" "$WORK/libvorbis.tar.gz" "$LIBVORBIS_SHA256" "libvorbis $LIBVORBIS_VER"
tar -xzf "$WORK/libvorbis.tar.gz" -C "$SRC"
if [[ "$IS_DARWIN" -eq 1 ]]; then
  # Xcode 16 ld removed -force_cpusubtype_ALL which libvorbis 1.3.7 hardcodes on darwin.
  sed -i.bak 's/-force_cpusubtype_ALL//g' "$SRC/libvorbis-${LIBVORBIS_VER}/configure"
  rm -f "$SRC/libvorbis-${LIBVORBIS_VER}/configure.bak"
fi
mkdir -p "$WORK/b-vorbis" && (cd "$WORK/b-vorbis"
  VB_HOST=""
  [[ "$IS_DARWIN" -eq 1 && "$FF_ARCH" == "x86_64" && "$HOST_ARCH" != "x86_64" ]] && VB_HOST="--host=x86_64-apple-darwin"
  CC="$CC_BIN" CFLAGS="$PLATFORM_CFLAGS -I$PREFIX/include" LDFLAGS="$PLATFORM_LDFLAGS -L$PREFIX/lib" \
    "$SRC/libvorbis-${LIBVORBIS_VER}/configure" --prefix="$PREFIX" --enable-static --disable-shared --with-pic --disable-oggtest $VB_HOST
  make -j"$JOBS" && make install
)

# libopus
fetch_verified "$OPUS_URL" "$WORK/opus.tar.gz" "$OPUS_SHA256" "libopus $OPUS_VER"
tar -xzf "$WORK/opus.tar.gz" -C "$SRC"
mkdir -p "$WORK/b-opus" && (cd "$WORK/b-opus"
  OP_HOST=""
  OP_EXTRA=""
  [[ "$IS_DARWIN" -eq 1 && "$FF_ARCH" == "x86_64" && "$HOST_ARCH" != "x86_64" ]] && OP_HOST="--host=x86_64-apple-darwin"
  [[ "$IS_WIN" -eq 1 && "$FF_ARCH" == "aarch64" ]] && OP_EXTRA="--disable-rtcd"
  CC="$CC_BIN" CFLAGS="$PLATFORM_CFLAGS" LDFLAGS="$PLATFORM_LDFLAGS" \
    "$SRC/opus-${OPUS_VER}/configure" --prefix="$PREFIX" --enable-static --disable-shared --with-pic --disable-doc --disable-extra-programs $OP_HOST $OP_EXTRA
  make -j"$JOBS" && make install
)

# LAME (libmp3lame)
fetch_verified "$LAME_URL" "$WORK/lame.tar.gz" "$LAME_SHA256" "LAME $LAME_VER"
tar -xzf "$WORK/lame.tar.gz" -C "$SRC"
mkdir -p "$WORK/b-lame" && (cd "$WORK/b-lame"
  LM_HOST=""
  [[ "$IS_DARWIN" -eq 1 && "$FF_ARCH" == "x86_64" && "$HOST_ARCH" != "x86_64" ]] && LM_HOST="--host=x86_64-apple-darwin"
  CC="$CC_BIN" CFLAGS="$PLATFORM_CFLAGS" LDFLAGS="$PLATFORM_LDFLAGS" \
    "$SRC/lame-${LAME_VER}/configure" --prefix="$PREFIX" --enable-static --disable-shared --with-pic --disable-frontend --disable-decoder --disable-gtktest $LM_HOST
  make -j"$JOBS" && make install
)

# libwebp
fetch_verified "$LIBWEBP_URL" "$WORK/libwebp.tar.gz" "$LIBWEBP_SHA256" "libwebp $LIBWEBP_VER"
tar -xzf "$WORK/libwebp.tar.gz" -C "$SRC"
mkdir -p "$WORK/b-webp" && (cd "$WORK/b-webp"
  WP_HOST=""
  [[ "$IS_DARWIN" -eq 1 && "$FF_ARCH" == "x86_64" && "$HOST_ARCH" != "x86_64" ]] && WP_HOST="--host=x86_64-apple-darwin"
  CC="$CC_BIN" CXX="$CXX_BIN" CFLAGS="$PLATFORM_CFLAGS" LDFLAGS="$PLATFORM_LDFLAGS" \
    "$SRC/libwebp-${LIBWEBP_VER}/configure" --prefix="$PREFIX" --enable-static --disable-shared --enable-libwebpmux \
    --disable-gl --disable-sdl --disable-png --disable-jpeg --disable-tiff --disable-gif --disable-wic $WP_HOST
  make -j"$JOBS" && make install
)

# libvpx (VP8 + VP9)
fetch_verified "$LIBVPX_URL" "$WORK/libvpx.tar.gz" "$LIBVPX_SHA256" "libvpx $LIBVPX_VER"
tar -xzf "$WORK/libvpx.tar.gz" -C "$SRC"
VPX_TARGET=""
case "$TRIPLE" in
  x86_64-unknown-linux-gnu)   VPX_TARGET="x86_64-linux-gcc" ;;
  aarch64-unknown-linux-gnu)  VPX_TARGET="arm64-linux-gcc" ;;
  aarch64-apple-darwin)       VPX_TARGET="arm64-darwin20-gcc" ;;
  x86_64-apple-darwin)        VPX_TARGET="x86_64-darwin20-gcc" ;;
  x86_64-pc-windows-msvc)     VPX_TARGET="x86_64-win64-gcc" ;;
  aarch64-pc-windows-msvc)    VPX_TARGET="generic-gnu" ;;
esac
VPX_EXTRA=()
[[ "$IS_WIN" -eq 1 && "$FF_ARCH" == "aarch64" ]] && VPX_EXTRA+=(--disable-unit-tests --disable-docs --disable-examples --disable-tools)
mkdir -p "$WORK/b-vpx" && (cd "$WORK/b-vpx"
  CC="$CC_BIN" CXX="$CXX_BIN" AR="$AR_BIN" CFLAGS="$PLATFORM_CFLAGS" LDFLAGS="$PLATFORM_LDFLAGS" \
    "$SRC/libvpx-${LIBVPX_VER}/configure" --target="$VPX_TARGET" --prefix="$PREFIX" \
    --enable-static --disable-shared --enable-pic --enable-vp8 --enable-vp9 \
    --disable-examples --disable-tools --disable-docs --disable-unit-tests --enable-runtime-cpu-detect ${VPX_EXTRA[@]+"${VPX_EXTRA[@]}"}
  make -j"$JOBS" && make install
)

# x264
echo "-> Cloning x264 (${X264_COMMIT})..."
git clone --depth 1 https://code.videolan.org/videolan/x264.git "$SRC/x264"
(cd "$SRC/x264"
  git fetch --depth 1 origin "$X264_COMMIT" && git checkout "$X264_COMMIT"
  X264_FLAGS=(--prefix="$PREFIX" --enable-static --enable-pic --disable-cli --disable-opencl --disable-avs --disable-ffms --disable-gpac --disable-lavf --disable-swscale)
  if [[ "$IS_DARWIN" -eq 1 && "$FF_ARCH" == "x86_64" && "$HOST_ARCH" != "x86_64" ]]; then
    X264_FLAGS+=(--host=x86_64-apple-darwin)
  elif [[ "$IS_WIN" -eq 1 && "$FF_ARCH" == "aarch64" ]]; then
    X264_FLAGS+=(--host=aarch64-w64-mingw32 --disable-asm)
  fi
  # Do NOT force AS=$CC_BIN: x264 requires nasm on x86_64 and picks $CC itself on arm64.
  env -u AS CC="$CC_BIN" AR="$AR_BIN" RANLIB="$RANLIB_BIN" CFLAGS="$PLATFORM_CFLAGS" LDFLAGS="$PLATFORM_LDFLAGS" \
    ./configure "${X264_FLAGS[@]}"
  make -j"$JOBS" && make install
)

# x265 (HEVC)
fetch_verified "$X265_URL" "$WORK/x265.tar.gz" "$X265_SHA256" "x265 $X265_VER"
tar -xzf "$WORK/x265.tar.gz" -C "$SRC"
# CMake 4.x removed OLD behavior for CMP0025 and CMP0054; rewrite x265 4.1 policies to NEW.
sed -i.bak -E 's/(cmake_policy[[:space:]]*\([[:space:]]*SET[[:space:]]+CMP[0-9]+[[:space:]]+)OLD/\1NEW/g' "$SRC/x265_${X265_VER}/source/CMakeLists.txt"
rm -f "$SRC/x265_${X265_VER}/source/CMakeLists.txt.bak"
CMAKE_X265_ARGS=(
  -DCMAKE_INSTALL_PREFIX="$PREFIX"
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5
  -DENABLE_SHARED=OFF
  -DENABLE_CLI=OFF
  -DENABLE_PIC=ON
  -DCMAKE_BUILD_TYPE=Release
)
if [[ "$IS_DARWIN" -eq 1 ]]; then
  # Avoid x265 4.1 AppleClang aarch64 NEON intrinsic compile error (with CMake 4 CMP0025 NEW)
  # and cross-compile mismatch on x86_64; macOS users still have VideoToolbox HW HEVC.
  CMAKE_X265_ARGS+=(-DCMAKE_OSX_ARCHITECTURES="$FF_ARCH" -DCMAKE_OSX_DEPLOYMENT_TARGET="11.0" -DENABLE_ASSEMBLY=OFF)
elif [[ "$IS_LINUX" -eq 1 && "$FF_ARCH" == "aarch64" ]]; then
  # Ubuntu 22.04 GCC 11.4 rejects -march=armv9-a+i8mm+sve2 emitted by x265 4.1 SVE2 assembly.
  CMAKE_X265_ARGS+=(-DENABLE_ASSEMBLY=OFF)
elif [[ "$IS_WIN" -eq 1 && "$FF_ARCH" == "aarch64" ]]; then
  CMAKE_X265_ARGS+=(-DENABLE_ASSEMBLY=OFF -G "Ninja")
elif [[ "$IS_WIN" -eq 1 ]]; then
  CMAKE_X265_ARGS+=(-G "Ninja")
fi
cmake -S "$SRC/x265_${X265_VER}/source" -B "$WORK/b-x265" "${CMAKE_X265_ARGS[@]}"
cmake --build "$WORK/b-x265" -j "$JOBS"
cmake --install "$WORK/b-x265"

# Ensure x265.pc links C++ runtime cleanly for static FFmpeg
if [[ -f "$PREFIX/lib/pkgconfig/x265.pc" ]]; then
  if [[ "$IS_DARWIN" -eq 1 || ( "$IS_WIN" -eq 1 && "$FF_ARCH" == "aarch64" ) ]]; then
    sed -i.bak 's/-lstdc++/-lc++/g' "$PREFIX/lib/pkgconfig/x265.pc" 2>/dev/null || true
    rm -f "$PREFIX/lib/pkgconfig/x265.pc.bak"
  fi
fi

# SVT-AV1 (fast software AV1 encoder on Linux/macOS)
HAVE_SVTAV1=0
if [[ "$IS_WIN" -eq 0 ]]; then
  fetch_verified "$SVTAV1_URL" "$WORK/svtav1.tar.gz" "$SVTAV1_SHA256" "SVT-AV1 $SVTAV1_VER"
  tar -xzf "$WORK/svtav1.tar.gz" -C "$SRC"
  CMAKE_AV1_ARGS=(
    -DCMAKE_INSTALL_PREFIX="$PREFIX"
    -DCMAKE_POLICY_VERSION_MINIMUM=3.5
    -DBUILD_SHARED_LIBS=OFF
    -DBUILD_TESTING=OFF
    -DBUILD_APPS=OFF
    -DBUILD_DEC=OFF
    -DCMAKE_BUILD_TYPE=Release
  )
  if [[ "$IS_DARWIN" -eq 1 ]]; then
    CMAKE_AV1_ARGS+=(-DCMAKE_OSX_ARCHITECTURES="$FF_ARCH" -DCMAKE_OSX_DEPLOYMENT_TARGET="11.0")
    [[ "$FF_ARCH" == "x86_64" && "$HOST_ARCH" != "x86_64" ]] && CMAKE_AV1_ARGS+=(-DENABLE_NASM=OFF)
  fi
  if cmake -S "$SRC/SVT-AV1-v${SVTAV1_VER}" -B "$WORK/b-svtav1" "${CMAKE_AV1_ARGS[@]}" && \
     cmake --build "$WORK/b-svtav1" -j "$JOBS" && \
     cmake --install "$WORK/b-svtav1"; then
    HAVE_SVTAV1=1
    echo "  OK Built SVT-AV1 ${SVTAV1_VER}"
  else
    echo "  WARN SVT-AV1 build skipped for ${TRIPLE} (continuing without libsvtav1)"
  fi
fi

# NVIDIA NVENC headers (Linux x86_64 & Windows x86_64)
HW_FLAGS=()
HW_ENCODERS=""
if [[ "$FF_ARCH" == "x86_64" && ( "$IS_LINUX" -eq 1 || "$IS_WIN" -eq 1 ) ]]; then
  fetch_verified "$NV_HEADERS_URL" "$WORK/nv-headers.tar.gz" "$NV_HEADERS_SHA256" "nv-codec-headers $NV_HEADERS_VER"
  tar -xzf "$WORK/nv-headers.tar.gz" -C "$SRC"
  make -C "$SRC/nv-codec-headers-${NV_HEADERS_VER}" install PREFIX="$PREFIX"
  HW_FLAGS+=(--enable-nvenc --enable-ffnvcodec)
  HW_ENCODERS="h264_nvenc,hevc_nvenc,av1_nvenc"
fi
if [[ "$IS_LINUX" -eq 1 ]]; then
  if pkg-config --exists libva libva-drm 2>/dev/null; then
    HW_FLAGS+=(--enable-vaapi)
    HW_ENCODERS="${HW_ENCODERS:+$HW_ENCODERS,}h264_vaapi,hevc_vaapi,av1_vaapi"
  fi
elif [[ "$IS_DARWIN" -eq 1 ]]; then
  HW_FLAGS+=(--enable-videotoolbox --enable-audiotoolbox)
  HW_ENCODERS="h264_videotoolbox,hevc_videotoolbox"
fi

# --- 2. Fetch & extract pinned FFmpeg ----------------------------------------
fetch_verified "$FFMPEG_URL" "$WORK/ffmpeg.tar.xz" "$FFMPEG_SHA256" "FFmpeg $FFMPEG_VER"
tar -xJf "$WORK/ffmpeg.tar.xz" -C "$SRC"
FF_SRC="$SRC/ffmpeg-${FFMPEG_VER}"

REQ_ENCODERS="libx264,libx265,libvpx_vp8,libvpx_vp9,mpeg4,mpeg2video,wmv2,flv,libwebp,mjpeg,png,gif,bmp,tiff,targa,ppm,libmp3lame,libopus,libvorbis,aac,flac,alac,wmav2,ac3,mp2,pcm_s16le,pcm_s16be,rawvideo,wrapped_avframe"
[[ "$HAVE_SVTAV1" -eq 1 ]] && REQ_ENCODERS="$REQ_ENCODERS,libsvtav1"
[[ -n "$HW_ENCODERS" ]] && REQ_ENCODERS="$REQ_ENCODERS,$HW_ENCODERS"

REQ_DECODERS="h264,hevc,vp8,vp9,av1,mpeg4,mpeg2video,mpeg1video,wmv1,wmv2,wmv3,vc1,flv,h263,theora,mjpeg,png,webp,gif,bmp,tiff,targa,ppm,ico,mp3,aac,opus,vorbis,flac,alac,wmav1,wmav2,ac3,eac3,mp2,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s32le,pcm_f32le,pcm_u8,rawvideo,wrapped_avframe"
REQ_MUXERS="mp4,mov,ipod,matroska,webm,avi,asf,flv,mpegts,mpeg1system,mpeg2vob,ogg,opus,mp3,adts,flac,wav,aiff,ac3,webp,image2,image2pipe,gif,mjpeg,ico,null"
REQ_DEMUXERS="mov,matroska,avi,asf,flv,mpegts,mpegps,mpegvideo,ogg,mp3,aac,flac,wav,aiff,ac3,image_webp_pipe,image_png_pipe,image_bmp_pipe,image_tiff_pipe,image_ppm_pipe,image2,image2pipe,gif,mjpeg,ico"
REQ_PARSERS="h264,hevc,vp8,vp9,av1,mpeg4video,mpegvideo,mpegaudio,aac,opus,vorbis,flac,ac3,mjpeg,png,webp,bmp,gif"
REQ_FILTERS="scale,fps,format,palettegen,paletteuse,split,color,sine,testsrc,null,anull,aresample,aformat,transpose,crop,pad,hwupload,scale_vaapi,hwdownload,vpp_qsv"
[[ "$IS_LINUX" -eq 1 ]] || REQ_FILTERS="scale,fps,format,palettegen,paletteuse,split,color,sine,testsrc,null,anull,aresample,aformat,transpose,crop,pad"

build_profile_pair() {
  local mode="$1" out_dir="$2"
  local link_flags=()
  local win_static_ld=""
  if [[ "$mode" == "shared" ]]; then
    link_flags=(--enable-shared --disable-static)
  else
    link_flags=(--disable-shared --enable-static)
    [[ "$IS_WIN" -eq 1 ]] && win_static_ld="-static"
  fi
  local svt_flag=()
  [[ "$HAVE_SVTAV1" -eq 1 ]] && svt_flag=(--enable-libsvtav1)

  mkdir -p "$out_dir" "$WORK/b-ffmpeg-$mode" "$WORK/b-ffprobe-$mode"

  # Profile A: FFmpeg (minimal encoders/muxers/decoders/demuxers/filters/HW)
  echo "-> Building minimal FFmpeg (${mode}) for ${TRIPLE}..."
  (cd "$WORK/b-ffmpeg-$mode"
    "$FF_SRC/configure" \
      --prefix="$out_dir/ff" \
      --pkg-config-flags="--static" \
      ${CROSS_FLAGS[@]+"${CROSS_FLAGS[@]}"} \
      ${WIN_TOOL_FLAGS[@]+"${WIN_TOOL_FLAGS[@]}"} \
      ${link_flags[@]+"${link_flags[@]}"} \
      ${HW_FLAGS[@]+"${HW_FLAGS[@]}"} \
      ${svt_flag[@]+"${svt_flag[@]}"} \
      --enable-gpl --enable-version3 \
      --enable-libx264 --enable-libx265 --enable-libvpx \
      --enable-libwebp --enable-libmp3lame --enable-libopus --enable-libvorbis \
      --enable-zlib \
      --disable-ffplay --disable-ffprobe \
      --disable-doc --disable-htmlpages --disable-manpages --disable-podpages --disable-txtpages \
      --disable-debug --disable-network --disable-symver \
      --disable-devices --enable-indev=lavfi \
      --disable-encoders --enable-encoder="$REQ_ENCODERS" \
      --disable-decoders --enable-decoder="$REQ_DECODERS" \
      --disable-muxers --enable-muxer="$REQ_MUXERS" \
      --disable-demuxers --enable-demuxer="$REQ_DEMUXERS" \
      --disable-parsers --enable-parser="$REQ_PARSERS" \
      --disable-filters --enable-filter="$REQ_FILTERS" \
      --disable-protocols --enable-protocol=file,pipe \
      --extra-cflags="-I$PREFIX/include $PLATFORM_CFLAGS" \
      --extra-ldflags="-L$PREFIX/lib $PLATFORM_LDFLAGS $win_static_ld" \
      || { tail -n 120 ffbuild/config.log >&2 || true; exit 1; }
    make -j"$JOBS" && make install
  )

  # Profile B: FFprobe (NO encoders, NO muxers, NO filters -- probe/JSON only!)
  echo "-> Building minimal FFprobe (${mode}) for ${TRIPLE}..."
  (cd "$WORK/b-ffprobe-$mode"
    "$FF_SRC/configure" \
      --prefix="$out_dir/fp" \
      --pkg-config-flags="--static" \
      ${CROSS_FLAGS[@]+"${CROSS_FLAGS[@]}"} \
      ${WIN_TOOL_FLAGS[@]+"${WIN_TOOL_FLAGS[@]}"} \
      ${link_flags[@]+"${link_flags[@]}"} \
      --disable-ffmpeg --disable-ffplay \
      --disable-doc --disable-htmlpages --disable-manpages --disable-podpages --disable-txtpages \
      --disable-debug --disable-network --disable-symver \
      --disable-avdevice --disable-devices --disable-hwaccels \
      --disable-encoders --disable-muxers --disable-filters \
      --disable-decoders --enable-decoder="$REQ_DECODERS" \
      --disable-demuxers --enable-demuxer="$REQ_DEMUXERS" \
      --disable-parsers --enable-parser="$REQ_PARSERS" \
      --disable-protocols --enable-protocol=file,pipe \
      --extra-cflags="-I$PREFIX/include $PLATFORM_CFLAGS" \
      --extra-ldflags="-L$PREFIX/lib $PLATFORM_LDFLAGS $win_static_ld" \
      || { tail -n 120 ffbuild/config.log >&2 || true; exit 1; }
    make -j"$JOBS" && make install
  )

  cp "$out_dir/ff/bin/ffmpeg$EXT" "$out_dir/ffmpeg$EXT"
  cp "$out_dir/fp/bin/ffprobe$EXT" "$out_dir/ffprobe$EXT"
  $STRIP_CMD "$out_dir/ffmpeg$EXT" "$out_dir/ffprobe$EXT" || true
  if [[ "$mode" == "shared" ]]; then
    mkdir -p "$out_dir/libs"
    find "$out_dir/ff/lib" -maxdepth 1 \( -name "*.so*" -o -name "*.dylib" -o -name "*.dll" \) -exec cp -P {} "$out_dir/libs/" \;
  fi
}

if [[ "$COMPARE_LINKS" -eq 1 ]]; then
  echo "=== Comparing static vs shared minimal FFmpeg/FFprobe sizes for $TRIPLE ==="
  build_profile_pair static "$WORK/out-static"
  build_profile_pair shared "$WORK/out-shared"
  STATIC_BYTES="$(du -sb "$WORK/out-static/ffmpeg$EXT" "$WORK/out-static/ffprobe$EXT" 2>/dev/null | awk '{s+=$1} END{print s}' || wc -c < "$WORK/out-static/ffmpeg$EXT")"
  SHARED_FF="$(wc -c < "$WORK/out-shared/ffmpeg$EXT" | tr -d ' ')"
  SHARED_FP="$(wc -c < "$WORK/out-shared/ffprobe$EXT" | tr -d ' ')"
  SHARED_LIBS="$(find "$WORK/out-shared/libs" -type f -exec wc -c {} + 2>/dev/null | awk 'END{print ($1?$1:0)}')"
  SHARED_TOTAL=$((SHARED_FF + SHARED_FP + SHARED_LIBS))
  echo "| Link Mode | FFmpeg | FFprobe | Shared Libs | Total |" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  echo "| --- | ---: | ---: | ---: | ---: |" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  echo "| static | $(wc -c < "$WORK/out-static/ffmpeg$EXT") B | $(wc -c < "$WORK/out-static/ffprobe$EXT") B | 0 B | $STATIC_BYTES B |" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  echo "| shared | $SHARED_FF B | $SHARED_FP B | $SHARED_LIBS B | $SHARED_TOTAL B |" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  CHOSEN="$WORK/out-$LINK_MODE"
else
  build_profile_pair "$LINK_MODE" "$WORK/out-$LINK_MODE"
  CHOSEN="$WORK/out-$LINK_MODE"
fi

cp "$CHOSEN/ffmpeg$EXT" "$FF_OUT"
cp "$CHOSEN/ffprobe$EXT" "$FP_OUT"
chmod +x "$FF_OUT" "$FP_OUT"

if [[ "$IS_DARWIN" -eq 1 ]]; then
  codesign --force --sign - "$FF_OUT"
  codesign --force --sign - "$FP_OUT"
fi

{
  echo "# dropshrink-sidecar-manifest v1"
  echo "# triple=$TRIPLE"
  echo "# pin=$PIN_ID"
  echo "$(sha_of "$FF_OUT")  $(basename "$FF_OUT")"
  echo "$(sha_of "$FP_OUT")  $(basename "$FP_OUT")"
} > "$MANIFEST"

echo "OK Installed minimal sidecars for ${TRIPLE} (${LINK_MODE}):"
ls -lh "$FF_OUT" "$FP_OUT" "$MANIFEST"
