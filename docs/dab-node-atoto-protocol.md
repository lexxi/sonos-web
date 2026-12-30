# ATOTO AC-4475S – High-Level USB Protocol

## Status

Hardware validation completed on 2026-12-30.

The ATOTO AC-4475S supports both direct demodulator
register access and a high-level USB protocol.

The high-level protocol has been successfully tested
from USB initialization through offline HE-AAC decoding.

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

TX: 43 00 00 00 00
RX: C3 00 00 00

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

FIC data should be drained continuously during scanning.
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

- Sporadic USB timeouts were observed during testing.
- Physical USB reconnection sometimes restored operation.
- The root cause of these timeouts is not established.
- Continuous live audio using the high-level protocol
  has not yet been implemented in Rust.
- Long-term stability has not yet been tested.
- CPU and memory improvements over the low-level driver
  have not yet been measured.
- Thin-client audio decoding remains to be validated.

## References

- https://github.com/jvspier/dabplayplus
- https://github.com/jvspier/dabplayplus/blob/main/docs/protocol-c100-highlevel.md
- https://github.com/flohoff/wradio-c100
- https://github.com/Delorean12DMC/dabstick

The protocol descriptions were cross-checked against
observed USB transfers on the ATOTO AC-4475S.
