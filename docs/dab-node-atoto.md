# DAB+ Receiver Node – ATOTO AC-4475S

Stand: 28. Dezember 2026

## Hardware

- ATOTO AC-4475S DAB+ USB Dongle
- USB VID:PID: 16c0:05dc
- USB Manufacturer: yonghx
- RAONTECH DAB-Demodulator
- Originale aktive Scheibenantenne
- Gemessene Antennenspeisung: 5 V

## Software

Der Treiber basiert auf dem Open-Source-Projekt:

https://github.com/Delorean12DMC/dabstick

- Upstream-Version: v0.1.0
- Upstream-Commit: 63e432d
- ATOTO-Kompatibilitaetspatch: 7153b50
- Subtree-Integration: 3fd16bc
- Lizenz: LGPL-2.1-or-later

Der vollstaendige Quellcode inklusive Git-Historie wurde
mittels Git Subtree in Sonos Web integriert.

Quellcode: dab-node/dabstick/

## ATOTO-Kompatibilitaetspatch

Der urspruengliche Treiber konnte den ATOTO-Empfaenger
nicht erfolgreich initialisieren.

Folgende Anpassungen wurden in src/raon.rs vorgenommen:

- MCU einschalten, bevor Registerzugriffe erfolgen
- Wartezeit nach dem Einschalten
- Wiederholungsversuche bei der Initialisierung
- ACK-Verarbeitung nach Register-Schreibzugriffen
- Validierung der Register-Leseantworten

## Build unter Linux / WSL

Voraussetzung ist eine kompatible Rust-Toolchain.

    cd dab-node/dabstick
    cargo build --release --locked --bin dabstick

## USB-Zugriff unter WSL

Windows PowerShell:

    usbipd list
    usbipd bind --busid 1-2
    usbipd attach --wsl --busid 1-2

Die Bus-ID muss gegebenenfalls angepasst werden.

Unter Linux:

    lsusb -d 16c0:05dc

## Sendersuchlauf

    ./target/release/dabstick scan

Erfolgreicher Test am 28.12.2026:

| Block | Frequenz | Ensemble | Audioprogramme |
|---|---|---|---:|
| 6A | 181.936 MHz | DAB+ Austria | 16 |
| 6B | 183.648 MHz | DAB+ MUX 3-StBK | 15 |
| 6D | 187.072 MHz | DAB+ MUX 2-StBK | 8 |

Insgesamt wurden 39 Audioprogramme gefunden.

Der Empfangstest erfolgte mit der originalen aktiven
ATOTO-Scheibenantenne ohne zusaetzlichen Massekontakt.

## Audiotest

    ./target/release/dabstick play -c 6D -t 30 A203

Ergebnis:

    HITRADIO OE3: sub-channel 7, 112 kbit/s
    audio: HE-AAC, 48000 Hz, stereo

Radiotext (DLS) und Slideshow (SLS) wurden ebenfalls
erfolgreich empfangen.

Fehlerstatistik des Tests aus dem Sonos-Web-Repository:

| Parameter | Ergebnis |
|---|---:|
| Superframes | 168 |
| Corrected bytes | 2 |
| Uncorrectable codewords | 0 |
| Bad AUs | 0 |
| Decode errors | 0 |
| Overruns | 0 |

## Antennenanschluss

Am Antennenanschluss des ATOTO-Empfaengers wurden
5 V Gleichspannung gemessen.

Bei Verwendung einer passiven externen Antenne ist
eine geeignete DC-Sperre vorzusehen.

Der genaue Steckertyp ist noch nicht abschliessend
verifiziert.

## Lizenz

Die urspruengliche LGPL-Lizenz und die Third-Party-Notices
bleiben unveraendert erhalten.

- dab-node/dabstick/LICENSE
- dab-node/dabstick/THIRD-PARTY-NOTICES.txt

Die Lizenz des Fraunhofer FDK AAC Codecs beinhaltet
keine Patentlizenz.

Vorerst werden keine vorkompilierten Binaerdateien
veroeffentlicht.

## Offene Punkte

- Build auf Raspberry Pi 2 / ARMHF
- USB-Zugriff ohne Root-Rechte reproduzierbar dokumentieren
- CPU- und RAM-Auslastung messen
- Headless-Audioausgabe ohne lokale Soundkarte
- HTTP-Audio-Streaming
- Senderwahl und Metadaten-API
- systemd-Service
- Empfangstest am endgueltigen Standort in Malta
- Test mit externer DAB-Yagi-Antenne
- Integration in Sonos Web

## High-level USB protocol

Update 2026-12-30:

The receiver identifies as C2W with firmware level 10.
The high-level USB protocol has been validated for
FIC reception, MSC reception and offline audio decoding.

A 13.920-second audio recording was successfully decoded
without RS errors, bad access units or AAC decode errors.

The existing low-level driver remains unchanged.

See [High-Level USB Protocol](dab-node-atoto-protocol.md)
for command structures, diagnostic tools and test results.

Antenna phantom power will be handled using an external
passive RF DC block rather than receiver modifications.

## Headless operation and ARMv6 support

The low-level driver supports headless PCM decoding using
the `--no-audio` command-line option.

ARMv6 cross-compilation and a 30-minute endurance test
on the Raspberry Pi B+ have been successfully validated.

Additional documentation:

- [Performance benchmarks](dab-node-atoto-benchmarks.md)
- [ARMv6 cross-compilation](dab-node-armv6-build.md)
