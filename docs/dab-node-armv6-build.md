# DABstick – Raspberry Pi ARMv6 Cross-Compilation

Validated: 2026-12-31

## Target platform

- Raspberry Pi Model B Plus Rev 1.2
- ARM1176JZF-S, single core, 700 MHz
- ARMv6 with VFPv2
- Hard-float ABI
- Raspberry Pi OS armhf
- Kernel 6.18.50+rpt-rpi-v6
- Target glibc 2.41
- Target ALSA 1.2.14

## Build host

- Ubuntu 24.04 under WSL
- Rust 1.100.1
- Cargo 1.100.1
- Ubuntu ARM cross GCC/G++ 13.3.0
- Raspberry Pi GCC 14 target libraries

## Background

The standard Ubuntu armhf cross-toolchain uses ARMv7
startup objects and runtime libraries.

Compiler flags alone do not produce a fully ARMv6-compatible
executable when these objects are linked.

A sysroot copied from the Raspberry Pi is therefore used
together with dedicated compiler wrappers.

## Install build prerequisites

On the build host:

    sudo apt update
    sudo apt install gcc-arm-linux-gnueabihf \
        g++-arm-linux-gnueabihf \
        binutils-arm-linux-gnueabihf \
        pkg-config rsync

    rustup target add arm-unknown-linux-gnueabihf

On the Raspberry Pi:

    sudo apt install gcc g++ libc6-dev libasound2-dev

## Create the sysroot

On the build host:

    export SYSROOT="$HOME/sysroots/raspbian-armv6"

    mkdir -p "$SYSROOT/usr/include"
    mkdir -p "$SYSROOT/usr/lib/arm-linux-gnueabihf"
    mkdir -p "$SYSROOT/usr/lib/gcc/arm-linux-gnueabihf/14"

    ln -sfn usr/lib "$SYSROOT/lib"

    rsync -av dab@dab:/usr/include/ \
        "$SYSROOT/usr/include/"

    rsync -av dab@dab:/usr/lib/arm-linux-gnueabihf/ \
        "$SYSROOT/usr/lib/arm-linux-gnueabihf/"

    rsync -av dab@dab:/usr/lib/gcc/arm-linux-gnueabihf/14/ \
        "$SYSROOT/usr/lib/gcc/arm-linux-gnueabihf/14/"

Adjust the SSH hostname and GCC library version if necessary.

## Normalize absolute symlinks

Absolute symlinks must reference files inside the sysroot
rather than the build host filesystem.

    python3 - "$SYSROOT" <<'PY'
    import os
    import sys
    from pathlib import Path

    root = Path(sys.argv[1]).resolve()

    for directory, dirs, files in os.walk(root):
        for name in dirs + files:
            path = Path(directory) / name
            if not path.is_symlink():
                continue
            target = os.readlink(path)
            if not target.startswith("/"):
                continue
            local = root / target.lstrip("/")
            path.unlink()
            path.symlink_to(os.path.relpath(local, path.parent))
            print(path, "->", os.readlink(path))
    PY

Create the dynamic loader symlink if missing:

    ln -sfn arm-linux-gnueabihf/ld-linux-armhf.so.3 \
        "$SYSROOT/usr/lib/ld-linux-armhf.so.3"

## Compiler wrappers

    mkdir -p "$HOME/toolchains/raspbian-armv6/bin"

Create armv6-gcc in this directory:

    #!/usr/bin/env bash
    set -e
    SYSROOT="${SYSROOT:-$HOME/sysroots/raspbian-armv6}"

    exec arm-linux-gnueabihf-gcc \
        --sysroot="$SYSROOT" \
        -B"$SYSROOT/usr/lib/gcc/arm-linux-gnueabihf/14/" \
        -B"$SYSROOT/usr/lib/arm-linux-gnueabihf/" \
        -march=armv6 \
        -marm \
        -mfpu=vfp \
        -mfloat-abi=hard \
        "$@"

Create the C++ wrapper:

    cd "$HOME/toolchains/raspbian-armv6/bin"

    sed 's/exec arm-linux-gnueabihf-gcc/exec arm-linux-gnueabihf-g++/' \
        armv6-gcc > armv6-g++

    chmod +x armv6-gcc armv6-g++

## Build DABstick

From the Sonos Web repository root:

    ./dab-node/scripts/build-armv6.sh

The script builds the headless CLI without optional GUI
dependencies and uses the existing Cargo.lock.

## Validate the executable

Expected ELF attributes:

- ELF 32-bit ARM EABI5
- Tag_CPU_arch: v6
- Tag_THUMB_ISA_use: Thumb-1
- Tag_FP_arch: VFPv2
- Tag_ABI_VFP_args: VFP registers

Expected dynamic dependencies:

- libasound.so.2
- libgcc_s.so.1
- libc.so.6
- ld-linux-armhf.so.3

Original low-level/headless reference executable size:
approximately 2.9 MiB.

Reference SHA256 (commit `da142db`, before the high-level backend):

    24df506e1a3aee9858905d4f4d58d118eb74f6be30497f46ae9f22ccf3d2e95f

The checksum identifies the tested binary and is not
a guarantee of bit-identical builds on other hosts.

## Deploy for testing

    scp dab-node/dabstick/target/arm-unknown-linux-gnueabihf/release/dabstick \
        dab@dab:/tmp/dabstick-armv6

The commands above use the original reference binary name.
For high-level comparison, keep that file and deploy the
new build under a separate name instead:

    scp dab-node/dabstick/target/arm-unknown-linux-gnueabihf/release/dabstick \
        dab@dab:/tmp/dabstick-hl2

On the Raspberry Pi:

    chmod +x /tmp/dabstick-armv6
    ldd /tmp/dabstick-armv6

    sudo /tmp/dabstick-armv6 scan

    sudo /tmp/dabstick-armv6 play \
        -c 6D -t 60 --no-audio A203

With the new binary:

    chmod +x /tmp/dabstick-hl2
    sudo /tmp/dabstick-hl2 --driver highlevel stations -c 6A
    sudo /tmp/dabstick-hl2 --driver highlevel play \
        -c 6A -t 60 --no-audio AC47

Only C2W firmware level 10 is accepted by the high-level backend.
The command-line default remains low-level. Both backends use
the same build script; GUI dependencies remain optional.

## Validation status

- ARMv6 C executable: passed
- ARMv6 C++ executable: passed
- ARMv6 Rust executable: passed
- DABstick cross-compilation: passed
- DAB ensemble scanning: passed
- 60-second audio decoding: passed
- 30-minute low-level endurance test: passed
- Native Rust unit tests (reference commit da142db): 3 passed
- Native GUI compilation check (reference commit da142db): passed
- High-level Rust ARMv6 cross-compilation and runtime: passed
- High-level station list on 6A: passed
- High-level repeat-start playback: 3 x 60 s passed after USB configuration fix
- High-level 30-minute headless endurance test (OE3, 112 kbit/s): passed
- High-level full Band III scan: pending
- Native Rust unit tests with high-level backend: 6 passed (including 3 new protocol tests)
- Native CLI and GUI compilation checks: passed

## Known limitations

The sysroot is specific to the target operating system.

The compiler wrappers currently reference GCC 14 target
libraries and may require adjustment for other versions.

The headless executable still links against ALSA but does
not initialize an audio output device in --no-audio mode.

GUI runtime operation on ARMv6 has not been tested.

The build script requires a previously prepared sysroot
and compiler wrappers.

See [Performance Benchmarks](dab-node-atoto-benchmarks.md)
for detailed runtime results.
