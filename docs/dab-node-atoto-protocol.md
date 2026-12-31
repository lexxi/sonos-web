# ATOTO AC-4475S – High-Level USB Protocol

## Status

Initial USB protocol validation: 2026-12-30 (Python/WSL).
Rust live decoding and repeat-start validation: 2026-12-31
(Raspberry Pi Model B+ Rev 1.2, ARMv6).

The ATOTO AC-4475S supports both direct demodulator
register access and a high-level USB protocol.

The high-level protocol has been successfully tested
from USB initialization through offline and live HE-AAC decoding.
The Rust CLI backend is opt-in and accepts C2W firmware level 10.
The register-based low-level backend remains the default.

## Hardware identification

| Parameter | Value |
|---|---|
| Device | ATOTO AC-4475S |
| Demodulator | wRadio C100 |
| USB VID:PID | 16c0:05dc |
| Manufacturer | yonghx |
| USB product | DAB USB Dongle |
| Device identification | C2W |
| Firmware level | 10 |
| Interface | 0 |
| Bulk OUT | 0x02 |
| Bulk IN | 0x82 |
| USB packet size | 64 bytes |

## Verified USB commands

All multibyte numeric parameters below use little-endian
byte order.

| Opcode | Function | Response | Status |
|---|---|---|---|
| 0x00 | Echo | 0x80 | Verified |
| 0x01 | Firmware version | 0x81 | Verified |
| 0x02 | Device identification | 0x82 | Verified |
| 0x40 | Read MSC data | 0xC0 | Verified |
| 0x43 | Stream control | 0xC3 | Verified |
| 0x44 | Read FIC data | 0xC4 | Verified |
| 0x46 | Receiver status | 0xC6 | Verified |
| 0x48 | Tune frequency | 0xC8 | Verified |
| 0x49 | Select audio service | 0xC9 | Verified |
| 0x58 | Stop audio | 0xD8 | ACK verified |

### Initialization

TX: 00 00 00 00
RX: 80 44 41 42

TX: 01 00 00 00
RX: 81 00 00 0A

TX: 02 00 00 00
RX: 82 43 32 57

TX: 01 00 00 00
RX: 81 00 00 0A

TX: 43 00 00 00 00
RX: C3 00 00 00

### USB configuration and repeat-start fix

The first run of the initial Rust high-level implementation
after a physical USB reconnection succeeded. Subsequent
invocations of either `stations` or `play` timed out while
reading the response to the first echo command (0x00).

This also occurred after a successful playback that had sent
stream-off (0x43) and stop-audio (0x58), so missing audio
shutdown was not sufficient to explain the failure.

The initial implementation called `set_active_configuration(1)`
unconditionally and ignored any error. The high-level backend
now checks the active configuration and only changes it if
necessary:

```rust
if handle.active_configuration()? != 1 {
    handle.set_active_configuration(1)?;
}
```

The corrected backend claims interface 0, waits one second,
then performs echo, version, identification, version again
and stream-off. It validates the C2W identity and firmware
level 10 before operating the receiver.

After the change, repeated station-list requests and three
consecutive 60-second playback runs completed without
disconnecting the receiver. This establishes that the change
fixes the reproduced repeat-start scenario. The precise
firmware/USB mechanism underlying the earlier failures remains
unverified.

If initialization still fails, stop other receiver processes,
physically disconnect the USB receiver briefly, reconnect it,
and retry the selected backend. Unattended recovery and switching
between backends without a power cycle remain untested.

### Tune frequency

Request:

    48 00 [frequency in kHz: uint32 LE]

Example: channel 6A, 181936 kHz.

    TX: 48 00 B0 C6 02 00
    RX: C8 01 00 00 00

Response byte 1 indicates successful tuning when set to 1.
Actual reception must be confirmed through FIC data.

### Receiver status

Request:

    46 00 00 00

Response length: 12 bytes for C2W.

| Offset | Length | Meaning |
|---|---|---|
| 0 | 1 | Response opcode C6 |
| 1 | 1 | Not fully characterized |
| 2 | 2 | Available MSC data |
| 4 | 2 | Available FIC data |
| 6 | 2 | Not verified |
| 8 | 2 | Raw signal quality metric |
| 10 | 2 | Not verified |

Lower signal metric values indicate better reception.
A value of 8000 was observed without usable reception.

### FIC read

Request:

    44 00 80 01

Response:

    C4 00 80 01 [384 bytes FIC payload]

Total response length: 388 bytes.

Each payload contains 12 FIBs of 32 bytes.
Each FIB contains 30 data bytes and a 16-bit CRC.

FIC data should be drained continuously during scanning and MSC reception.
Without draining, reception stopped after approximately
one second during earlier tests. Buffer overflow is a
possible explanation but has not been proven.

### Select audio service

Request:

    49 00 [frequency: uint32 LE]
          [bitrate: uint16 LE]
          [subchannel ID: uint8]
          01

Example: 88.6, service AC47, channel 6A,
subchannel 11, 72 kbit/s.

    TX: 49 00 B0 C6 02 00 48 00 0B 01
    RX: C9 00 00 00 00

The complete meaning of the response fields and the
final request byte has not been established.

### Stream control

Start:

    TX: 43 00 00 01 00
    RX: C3 00 00 00

Stop:

    TX: 43 00 00 00 00
    RX: C3 00 00 00

These five-byte requests were verified on firmware 10.

### MSC read

Logical frame size in bytes:

    bitrate_kbps * 3

For 72 kbit/s:

    72 * 3 = 216 bytes

Request:

    TX: 40 00 D8 00

Response:

    RX: C0 00 D8 00 [216 bytes MSC payload]

Total response length: 220 bytes.

Five logical frames form one 120 ms DAB+ superframe.

### Stop audio

    TX: 58 00 00 00
    RX: D8 00

The stream-off and stop-audio sequence completed
without USB errors during the successful MSC test.

## Hardware validation results

### FIC reception

| Parameter | Result |
|---|---|
| Channel | 6A |
| Frequency | 181936 kHz |
| Ensemble | DAB+ Austria |
| Ensemble ID | A101 |
| Audio services | 16 |
| FIC frames | 151 |
| FIC bytes | 57984 |
| Valid FIBs | 1812 |
| Invalid FIBs | 0 |

### MSC reception

| Parameter | Result |
|---|---|
| Station | 88.6 |
| Service ID | AC47 |
| Subchannel | 11 |
| Protection | EEP-3A |
| Bitrate | 72 kbit/s |
| Capture duration | 15 seconds |
| MSC blocks | 581 |
| MSC bytes | 125496 |
| Invalid USB blocks | 0 |

Capture SHA256:

    39f36b6e7bf9dbb0251e6bdf0fc5516e621f3f9b4ab6614e9a669ce3e41a2769

### Offline audio decoding

The existing Rust SuperframeDecoder and FDK-AAC decoder
were reused without modifying the existing USB driver.

| Parameter | Result |
|---|---|
| Superframes | 116 |
| RS corrected bytes | 0 |
| RS uncorrectable codewords | 0 |
| Bad access units | 0 |
| Valid access units | 348 |
| Decoded access units | 348 |
| AAC decode errors | 0 |
| Audio format | HE-AAC |
| PCM format | Signed 16-bit LE |
| Sample rate | 48000 Hz |
| Channels | 2 |
| PCM bytes | 2672640 |
| Audio duration | 13.920 seconds |
| Audible playback | Confirmed |

## Rust live backend

Implementation: `dab-node/dabstick/src/highlevel.rs` and
`src/tuner.rs`. CLI selection:

    dabstick --driver highlevel stations -c 6A
    dabstick --driver highlevel play \
        -c 6A -t 60 --no-audio AC47

The backend validates USB response opcodes and lengths,
checks FIB CRCs (CRC-16/0x1021), confirms reception with
valid FIB data rather than relying solely on the tune ACK,
and uses the subchannel bitrate to determine the MSC logical
frame size. During audio reception it drains pending FIC
frames and reads MSC data when a complete logical frame is
available. Empty polls sleep for 10 ms in the CLI audio loop.
On audio shutdown it sends stream-off followed by stop-audio.

DAB+ decoding, DLS and SLS use the existing shared processing
pipeline; no new audio codec or register sequences are needed.

Validation on ARMv6 on 2026-12-31:
the station list on 6A matched the existing low-level receiver
(16 audio services and one packet service). Three consecutive
60-second headless playback tests of 88.6 (AC47, 72 kbit/s)
each decoded 493 superframes, 1479 access units and 59.160 seconds
of audio, with zero corrected bytes, uncorrectable codewords,
bad AUs or AAC decode errors.

A subsequent 1800-second headless run of Hitradio OE3
(6D, A203, 112 kbit/s) also completed successfully (exit code 0).
It decoded 14992 superframes and 1799.040 seconds of audio,
with six corrected bytes and zero uncorrectable codewords,
bad AUs or AAC decode errors. The mean process CPU was
27.26% and maximum sampled RSS 4320 KiB.

See [Performance Benchmarks](dab-node-atoto-benchmarks.md)
for the full comparison and measurement limitations.

### Receiver status and overrun limitations

The high-level backend does not yet have a verified hardware
buffer-overrun indicator. The CLI's reported `0 overruns` therefore
does not independently demonstrate the absence of hardware
buffer overflows or undetected gaps on this backend.
Unexpected or malformed USB responses are treated as errors
instead of passing unvalidated data to the decoder.

## Antenna phantom power

The receiver supplies approximately 5 V DC on the
antenna connector immediately after USB power-up.

The following MCU commands were tested:

    10 00 00 00  Power OFF
    10 00 00 01  Power ON
    10 00 00 02  Reset

All returned an ACK with opcode 0x90.

None removed the measured antenna voltage.

No verified software-controlled antenna power switch
has been identified.

Decision: use an external passive RF DC block when
connecting the receiver to a passive antenna system.

The receiver hardware remains unmodified.
DC block construction and RF validation are pending.

## Known limitations

- Earlier USB timeouts and the reproduced repeat-start failure
  are documented above. The configuration change fixed the
  tested restart scenario; other timeout causes are not excluded.
- Support is currently limited to C2W firmware level 10 in the
  high-level Rust backend. Other firmware identities are rejected.
- Several receiver-status fields and the hardware-overrun
  indicator are not yet understood.
- Full high-level Band III scanning has not yet been validated.
- The 30-minute high-level ARMv6 test passed. Longer unattended
  operation and automatic recovery remain untested.
- High-level operation on the VIA thin client and GUI integration
  of the high-level backend have not been tested.
- Automatic USB recovery, HTTP streaming and unattended operation
  are not yet validated.

## References

- https://github.com/jvspier/dabplayplus
- https://github.com/jvspier/dabplayplus/blob/main/docs/protocol-c100-highlevel.md
- https://github.com/flohoff/wradio-c100
- https://github.com/Delorean12DMC/dabstick

The protocol descriptions were cross-checked against
observed USB transfers on the ATOTO AC-4475S.
