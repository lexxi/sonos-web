#!/usr/bin/env python3

import usb.core
import usb.util
import time
import binascii

dev = usb.core.find(idVendor=0x16c0, idProduct=0x05dc)

if dev is None:
    raise RuntimeError("ATOTO nicht gefunden")


def xfer(cmd, size=64):
    print("TX:", cmd.hex(" ").upper(), flush=True)
    dev.write(0x02, cmd, timeout=2000)
    print("WRITE OK", flush=True)
    r = bytes(dev.read(0x82, size, timeout=4000))
    print("RX:", r[:16].hex(" ").upper(), "LEN:", len(r), flush=True)

    if not r or r[0] != (cmd[0] | 0x80):
        raise RuntimeError(f"Unexpected reply: {r.hex(' ')}")

    return r


def valid_fib(fib):
    crc = binascii.crc_hqx(fib[:30], 0xffff) ^ 0xffff
    return crc == int.from_bytes(fib[30:32], "big")


frames = 0
fib_ok = 0
fib_bad = 0

try:
    dev.set_configuration()
    usb.util.claim_interface(dev, 0)
    time.sleep(1)

    for cmd in [
        "00 00 00 00",
        "01 00 00 00",
        "02 00 00 00",
        "01 00 00 00",
        "43 00 00 00 00",
    ]:
        r = xfer(bytes.fromhex(cmd))
        print("INIT:", r.hex(" ").upper())

    khz = 181936
    r = xfer(bytes([0x48, 0]) + khz.to_bytes(4, "little"))

    print("TUNE:", r.hex(" ").upper())

    if len(r) < 2 or r[1] != 1:
        raise RuntimeError("No lock")

    start = time.monotonic()
    last_report = start

    with open("fic_6A.bin", "wb") as out:

        while time.monotonic() - start < 15:

            r = xfer(bytes.fromhex("46 00 00 00"))

            if len(r) != 12:
                raise RuntimeError("Invalid status length")

            available = int.from_bytes(r[4:6], "little")
            signal = int.from_bytes(r[8:10], "little")

            while available >= 384:
                r = xfer(
                    bytes.fromhex("44 00 80 01"),
                    size=388
                )

                if len(r) != 388 or r[2:4] != b"\x80\x01":
                    raise RuntimeError(
                        f"Invalid FIC response: {len(r)} bytes"
                    )

                data = r[4:]
                out.write(data)
                frames += 1

                for offset in range(0, 384, 32):
                    fib = data[offset:offset + 32]

                    if valid_fib(fib):
                        fib_ok += 1
                    else:
                        fib_bad += 1

                available -= 384

            now = time.monotonic()

            if now - last_report >= 1:
                print(
                    f"Time={now-start:5.1f}s "
                    f"Signal={signal:4d} "
                    f"Frames={frames:4d} "
                    f"FIB_OK={fib_ok:5d} "
                    f"FIB_BAD={fib_bad:5d}"
                )
                last_report = now

            time.sleep(0.01)

except usb.core.USBError as exc:
    print("USB ERROR:", exc)

finally:
    usb.util.dispose_resources(dev)

    print("\n=== RESULT ===")
    print("FIC frames:", frames)
    print("Valid FIBs:", fib_ok)
    print("Invalid FIBs:", fib_bad)
