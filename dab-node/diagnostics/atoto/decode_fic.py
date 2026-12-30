#!/usr/bin/env python3

import binascii
from pathlib import Path

data = Path("fic_6A.bin").read_bytes()

figs = {}
valid = 0
invalid = 0

for offset in range(0, len(data), 32):
    fib = data[offset:offset + 32]

    if len(fib) != 32:
        continue

    crc = binascii.crc_hqx(fib[:30], 0xffff) ^ 0xffff

    if crc != int.from_bytes(fib[30:32], "big"):
        invalid += 1
        continue

    valid += 1
    pos = 0

    while pos < 30:
        header = fib[pos]

        if header == 0xff:
            break

        fig_type = header >> 5
        length = header & 0x1f

        if length == 0 or pos + 1 + length > 30:
            break

        payload = fib[pos + 1:pos + 1 + length]

        if fig_type == 0:
            extension = payload[0] & 0x1f
        elif fig_type == 1:
            extension = payload[0] & 0x07
        else:
            extension = -1

        key = (fig_type, extension)
        figs.setdefault(key, set()).add(payload)

        pos += 1 + length

print("=== FIC Statistics ===")
print("Bytes:", len(data))
print("Valid FIBs:", valid)
print("Invalid FIBs:", invalid)

for key in [(0, 1), (0, 2), (1, 0), (1, 1)]:
    entries = figs.get(key, set())

    print(f"\n=== FIG {key[0]}/{key[1]} ===")

    for payload in sorted(entries):
        print(payload.hex(" ").upper())

        if key in [(1, 0), (1, 1)] and len(payload) >= 19:
            label = payload[3:19].decode(
                "latin-1", errors="replace"
            ).strip()

            print("  Label:", label)
