#!/usr/bin/env python3

import usb.core
import usb.util
import time

dev = usb.core.find(idVendor=0x16c0, idProduct=0x05dc)

if dev is None:
    raise RuntimeError("ATOTO nicht gefunden")


def xfer(name, cmd):
    print(f"\n=== {name} ===")
    print("TX:", cmd.hex(" ").upper())

    dev.write(0x02, cmd, timeout=2000)
    reply = bytes(dev.read(0x82, 64, timeout=4000))

    print("RX:", reply.hex(" ").upper())
    print("Length:", len(reply))

    if not reply or reply[0] != (cmd[0] | 0x80):
        raise RuntimeError("Unexpected response")

    return reply


def status():
    r = xfer("Status", bytes.fromhex("46 00 00 00"))

    if len(r) < 12:
        raise RuntimeError("Short status response")

    print("MSC:", int.from_bytes(r[2:4], "little"))
    print("FIC:", int.from_bytes(r[4:6], "little"))
    print("Signal:", int.from_bytes(r[8:10], "little"))


try:
    dev.set_configuration()
    usb.util.claim_interface(dev, 0)
    time.sleep(1)

    xfer("Echo", bytes.fromhex("00 00 00 00"))
    xfer("Version", bytes.fromhex("01 00 00 00"))
    xfer("Identify", bytes.fromhex("02 00 00 00"))
    xfer("Version", bytes.fromhex("01 00 00 00"))

    status()

    for channel, khz in [
        ("6A", 181936),
        ("6B", 183648),
        ("6D", 187072),
    ]:
        print(f"\n{'=' * 50}")
        print(f"CHANNEL {channel} / {khz} kHz")
        print("=" * 50)

        xfer("Stream OFF", bytes.fromhex("43 00 00 00 00"))

        cmd = bytes([0x48, 0]) + khz.to_bytes(4, "little")
        r = xfer("Tune", cmd)

        print("LOCK:", len(r) >= 2 and r[1] == 1)

        for _ in range(30):
            time.sleep(0.1)
            status()

except usb.core.USBError as exc:
    print("USB ERROR:", exc)

finally:
    usb.util.dispose_resources(dev)
