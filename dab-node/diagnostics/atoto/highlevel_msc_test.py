#!/usr/bin/env python3

import usb.core
import usb.util
import time
import hashlib

FREQ = 181936
SUBCHANNEL = 11
BITRATE = 72
CIF_SIZE = BITRATE * 3
DURATION = 15

dev = usb.core.find(idVendor=0x16c0, idProduct=0x05dc)

if dev is None:
    raise RuntimeError("ATOTO nicht gefunden")


def xfer(cmd, size=64, debug=False, timeout=4000):
    if debug:
        print("TX:", cmd.hex(" ").upper(), flush=True)

    dev.write(0x02, cmd, timeout=2000)
    r = bytes(dev.read(0x82, size, timeout=timeout))

    if debug:
        print("RX:", r[:16].hex(" ").upper(),
              "LEN:", len(r), flush=True)

    if not r or r[0] != (cmd[0] | 0x80):
        raise RuntimeError(
            f"Unexpected reply to {cmd.hex(' ')}: {r.hex(' ')}"
        )

    return r


blocks = 0
total_bytes = 0
invalid_blocks = 0
stream_started = False
digest = hashlib.sha256()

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
        xfer(bytes.fromhex(cmd), debug=True)

    print("\n=== TUNE ===")

    r = xfer(
        bytes([0x48, 0]) + FREQ.to_bytes(4, "little"),
        debug=True
    )

    if len(r) != 5 or r[1] != 1:
        raise RuntimeError("Tune failed")

    print("\n=== SELECT SERVICE: 88.6 ===")

    cmd = (
        bytes([0x49, 0])
        + FREQ.to_bytes(4, "little")
        + BITRATE.to_bytes(2, "little")
        + bytes([SUBCHANNEL, 1])
    )

    r = xfer(cmd, debug=True)

    if len(r) != 5:
        raise RuntimeError("Invalid service response")

    print("\n=== STREAM ON ===")

    r = xfer(
        bytes.fromhex("43 00 00 01 00"),
        debug=True
    )

    if len(r) != 4:
        raise RuntimeError("Invalid stream response")

    stream_started = True

    start = time.monotonic()
    last_report = start

    with open("msc_6A_AC47.bin", "wb") as out:

        while time.monotonic() - start < DURATION:

            r = xfer(bytes.fromhex("46 00 00 00"))

            if len(r) != 12:
                raise RuntimeError("Invalid status length")

            msc = int.from_bytes(r[2:4], "little")
            fic = int.from_bytes(r[4:6], "little")
            signal = int.from_bytes(r[8:10], "little")

            while fic >= 384:
                r = xfer(
                    bytes.fromhex("44 00 80 01"),
                    size=388
                )

                if len(r) != 388:
                    raise RuntimeError("Invalid FIC length")

                fic -= 384

            if msc > 0:

                cmd = (
                    bytes([0x40, 0])
                    + CIF_SIZE.to_bytes(2, "little")
                )

                r = xfer(
                    cmd,
                    size=CIF_SIZE + 4,
                    debug=(blocks == 0)
                )

                if (
                    len(r) == CIF_SIZE + 4
                    and int.from_bytes(r[2:4], "little")
                    == CIF_SIZE
                ):
                    payload = r[4:]
                    out.write(payload)
                    digest.update(payload)
                    blocks += 1
                    total_bytes += len(payload)
                else:
                    invalid_blocks += 1
                    print("Invalid MSC:", len(r), r[:4].hex())

            now = time.monotonic()

            if now - last_report >= 1:
                print(
                    f"Time={now-start:5.1f}s "
                    f"Signal={signal:4d} "
                    f"MSC={msc:5d} "
                    f"Blocks={blocks:5d} "
                    f"Bytes={total_bytes:7d} "
                    f"Invalid={invalid_blocks}"
                )
                last_report = now

            time.sleep(0.01)

except (usb.core.USBError, RuntimeError) as exc:
    print("ERROR:", exc)

finally:

    if stream_started:
        try:
            print("\n=== STREAM OFF ===")
            xfer(
                bytes.fromhex("43 00 00 00 00"),
                debug=True
            )

            print("\n=== STOP AUDIO ===")
            xfer(
                bytes.fromhex("58 00 00 00"),
                debug=True,
                timeout=8000
            )
        except Exception as exc:
            print("STOP ERROR:", exc)

    usb.util.dispose_resources(dev)

    print("\n=== RESULT ===")
    print("MSC blocks:", blocks)
    print("MSC bytes:", total_bytes)
    print("Invalid blocks:", invalid_blocks)
    print("SHA256:", digest.hexdigest())
