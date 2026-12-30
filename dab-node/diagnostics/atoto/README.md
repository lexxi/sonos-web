# ATOTO AC-4475S diagnostics

Experimental diagnostic tools for the C2W receiver
with firmware level 10.

## Setup

    python3 -m venv myenv
    source myenv/bin/activate
    pip install -r requirements.txt

The USB receiver must be accessible to PyUSB.
Under WSL, attach the receiver using usbipd.

Do not run multiple receiver applications simultaneously.

## Diagnostic tools

| Script | Purpose |
|---|---|
| phantom_test.py | Manual antenna voltage measurements |
| highlevel_test.py | Identification, tuning and status |
| highlevel_fic_test.py | FIC capture and CRC validation |
| decode_fic.py | Offline FIG inspection |
| highlevel_msc_test.py | MSC capture from a known service |

## FIC test

    python -u highlevel_fic_test.py
    python decode_fic.py

## MSC test

    python -u highlevel_msc_test.py

The current test configuration uses channel 6A,
service 88.6, subchannel 11 and 72 kbit/s.

Service parameters may change and should be verified
against current FIC data before running the MSC test.

## Offline audio decoding

From the repository root:

    cd dab-node/dabstick

    cargo run --release --locked --no-default-features \
        --example decode_msc -- \
        ../diagnostics/atoto/msc_6A_AC47.bin \
        72 \
        ../diagnostics/atoto/88_6_highlevel.wav

The decoder does not require a connected USB receiver
or an active audio output device.

## Documentation

See [High-Level USB Protocol](../../../docs/dab-node-atoto-protocol.md).

Raw captures, recordings, APKs and disassembled third-party
libraries are intentionally excluded from the repository.
