# <img src="assets/dabstick-gui.png" width="40" alt="" align="top"> dabstick

DAB+ radio for the cheap USB sticks sold as "DAB/DAB+ digital radio receiver for Android"
(USB ID `16C0:05DC`, product string `DAB USB Dongle`). These sticks normally only work with
Android head units; this project drives them from a PC.

![dabstick-gui playing a station, with station text and slideshow image](docs/screenshot.png)

- Station scan over all Band III channels
- DAB+ playback (HE-AAC v1/v2, decoded at full quality with SBR)
- Station text (Dynamic Label)
- Slideshow images (MOT slideshow, JPEG and PNG)
- A small GUI (`dabstick-gui`) and a command line tool (`dabstick`)

## Hardware

The stick contains a Raontech DAB demodulator behind a small USB bridge. The chip does the
radio work and error correction itself and hands over finished DAB data, so this is not an
SDR and needs very little CPU.

`16C0:05DC` is a shared hobbyist USB ID that other devices (for example the USBasp AVR
programmer) use too. dabstick talks to the first device with that ID, so unplug such devices
while using it.

## Usage

### GUI

Start `dabstick-gui`. Press **Scan** once (about 1.5 minutes), then pick a station from the
list. The station list and the volume are remembered between runs in
`%APPDATA%\dabstick\config.json` (Linux: `~/.config/dabstick/config.json`).

A station name can be given as an argument to start playing right away:

```
dabstick-gui "dlf kultur"
```

### Command line

```
dabstick scan                     search all Band III channels
dabstick stations -c 5C           list the stations of one channel
dabstick play "dlf kultur" -c 5C  play a station
```

`play` takes part of the station name or its SId in hex. It prints the station text as it
changes and saves slideshow images to `./slides` (change with `--slides DIR`). `-t SECONDS`
stops after a while; otherwise stop with Ctrl+C.

## Building

Requires a Rust toolchain (edition 2024, Rust 1.88 or newer) and a C/C++ compiler, because
libusb and the FDK AAC decoder are built from source.

```
cargo build --release
```

The executables end up in `target/release/`.

### Windows

The stick needs a libusb-compatible driver. Development and testing were done with the
libusb-win32 driver, installed with [Zadig](https://zadig.akeo.ie/). WinUSB should work as
well but has not been tried.

### Linux

Not tested yet. It should need the ALSA development headers (`libasound2-dev` on Debian and
Ubuntu) to build, and a udev rule so the stick can be opened without root:

```
SUBSYSTEM=="usb", ATTR{idVendor}=="16c0", ATTR{idProduct}=="05dc", TAG+="uaccess"
```

## Limitations

- Classic DAB (MPEG Layer II) stations are listed but cannot be played.
- Only Band III; one station at a time.
- DL Plus tags (separate title and artist fields) are not decoded, only the plain text.
- The command line tool never cleans up the slides directory.

## How it works

| Module | Job |
| --- | --- |
| `raon.rs` | USB protocol of the stick: chip initialisation, tuning, reading data |
| `fic.rs` | Fast Information Channel: ensemble, stations, sub-channels (ETSI EN 300 401) |
| `dabplus.rs` | DAB+ superframes: sync, Reed-Solomon correction, access units (ETSI TS 102 563) |
| `pad.rs` | Programme Associated Data: station text and MOT slideshow (EN 301 234, TS 101 499) |
| `audio.rs` | AAC decoding with fdk-aac, playback with rodio |
| `receiver.rs` | Background thread with a command/event interface for user interfaces |

## Icons

The icons are rendered from the radio emoji (U+1F4FB) of the monochrome
[Noto Emoji](https://fonts.google.com/noto/specimen/Noto+Emoji) font (SIL Open Font License)
by `assets/make_icons.py`.

## Credits and license

The chip register sequences in `raon.rs` are ported from
[hradio/omri-usb](https://github.com/hradio/omri-usb) (Copyright (C) 2018 IRT GmbH,
LGPL 2.1). dabstick is therefore licensed under the GNU Lesser General Public License,
version 2.1 or later; see [LICENSE](LICENSE).

Audio decoding uses the Fraunhofer FDK AAC library through the `fdk-aac` crate. It has its
own license, and HE-AAC is covered by patents in some countries; check both before
distributing binaries.
