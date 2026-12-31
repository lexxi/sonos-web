#!/usr/bin/env bash

set -Eeuo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SOURCE_DIR="${SCRIPT_DIR}/../dabstick"

TARGET="arm-unknown-linux-gnueabihf"

export SYSROOT="${SYSROOT:-$HOME/sysroots/raspbian-armv6}"
TOOLCHAIN="${TOOLCHAIN:-$HOME/toolchains/raspbian-armv6/bin}"

echo "=== DABstick ARMv6 Cross-Build ==="
echo "Source:    $SOURCE_DIR"
echo "Target:    $TARGET"
echo "Sysroot:   $SYSROOT"
echo "Toolchain: $TOOLCHAIN"

for compiler in armv6-gcc armv6-g++; do
    if [[ ! -x "$TOOLCHAIN/$compiler" ]]; then
        echo "ERROR: Missing compiler: $TOOLCHAIN/$compiler" >&2
        exit 1
    fi
done

if [[ ! -d "$SYSROOT/usr/include" ]]; then
    echo "ERROR: Invalid sysroot: $SYSROOT" >&2
    exit 1
fi

if ! rustup target list --installed | grep -Fxq "$TARGET"; then
    echo "ERROR: Rust target $TARGET is not installed" >&2
    exit 1
fi

export CARGO_TARGET_ARM_UNKNOWN_LINUX_GNUEABIHF_LINKER="$TOOLCHAIN/armv6-gcc"
export CARGO_TARGET_ARM_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS="-C target-cpu=arm1176jzf-s"

export CC_arm_unknown_linux_gnueabihf="$TOOLCHAIN/armv6-gcc"
export CXX_arm_unknown_linux_gnueabihf="$TOOLCHAIN/armv6-g++"
export AR_arm_unknown_linux_gnueabihf=arm-linux-gnueabihf-ar

export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_SYSROOT_DIR="$SYSROOT"
export PKG_CONFIG_LIBDIR="$SYSROOT/usr/lib/arm-linux-gnueabihf/pkgconfig:$SYSROOT/usr/lib/pkgconfig:$SYSROOT/usr/share/pkgconfig"

echo
echo "=== Build environment ==="

rustc --version
cargo --version
"$TOOLCHAIN/armv6-gcc" --version | sed -n '1p'
pkg-config --modversion alsa

cd "$SOURCE_DIR"

echo
echo "=== Building DABstick ==="

cargo build \
    --release \
    --locked \
    --target "$TARGET" \
    --no-default-features \
    --bin dabstick

BIN="target/$TARGET/release/dabstick"

echo
echo "=== Build artifact ==="

ls -lh "$BIN"
file "$BIN"

echo
echo "=== ARM attributes ==="

arm-linux-gnueabihf-readelf -A "$BIN"

echo
echo "=== Dynamic dependencies ==="

arm-linux-gnueabihf-readelf -d "$BIN" | grep NEEDED

echo
echo "=== SHA256 ==="

sha256sum "$BIN"

echo
echo "Build completed successfully."
