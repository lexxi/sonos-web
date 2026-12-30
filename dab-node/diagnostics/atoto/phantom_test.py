
#!/usr/bin/env python3

import usb.core
import usb.util
import time

VID = 0x16C0
PID = 0x05DC

EP_OUT = 0x02
EP_IN = 0x82

dev = None


def send_command(name, command):
    print(f"\n--- {name} ---")
    print("TX:", command.hex(" ").upper())

    try:
        dev.write(EP_OUT, command, timeout=2000)

        reply = bytes(dev.read(EP_IN, 64, timeout=2000))
        print("RX:", reply.hex(" ").upper())

    except usb.core.USBError as exc:
        print("USB ERROR:", exc)

    time.sleep(1)


def measure(name):
    print(f"\nMessung: {name}")
    value = input("Gemessene Spannung [V]: ")
    results.append((name, value))


results = []

try:
    measure("USB angeschlossen, vor Initialisierung")

    dev = usb.core.find(idVendor=VID, idProduct=PID)

    if dev is None:
        raise RuntimeError("ATOTO nicht gefunden")

    dev.set_configuration()
    usb.util.claim_interface(dev, 0)
    time.sleep(1)

    measure("USB-Interface initialisiert")

    send_command(
        "MCU Power ON",
        bytes.fromhex("10 00 00 01")
    )

    measure("Nach Power ON")

    send_command(
        "MCU Reset",
        bytes.fromhex("10 00 00 02")
    )

    measure("Nach Reset")

    send_command(
        "MCU Power ON erneut",
        bytes.fromhex("10 00 00 01")
    )

    measure("Nach erneutem Power ON")

    send_command(
        "MCU Power OFF (experimental)",
        bytes.fromhex("10 00 00 00")
    )

    measure("Nach Power OFF")

    send_command(
        "MCU Power ON",
        bytes.fromhex("10 00 00 01")
    )

    measure("Nach Wiedereinschalten")

finally:
    if dev is not None:
        usb.util.dispose_resources(dev)

    print("\n=== MESSERGEBNISSE ===")

    for name, voltage in results:
        print(f"{name:40s}: {voltage} V")

