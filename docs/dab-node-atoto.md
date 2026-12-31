# DAB+ Receiver Node – ATOTO AC-4475S

Stand: 31. Dezember 2026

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
    cargo build --release --locked --no-default-features --bin dabstick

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

- High-Level-Gesamtscan auf allen Band-III-Kanaelen
- High-Level-Langzeittest ueber 30 Minuten hinaus und automatische Wiederherstellung
- Hardware-Pufferueberlauf-Erkennung im High-Level-Protokoll
- Wechsel zwischen Low-Level- und High-Level-Treiber ohne USB-Power-Cycle
- USB-Zugriff ohne Root-Rechte reproduzierbar dokumentieren
- Build-/Lauftest auf Raspberry Pi 2 (separat vom validierten ARMv6-Pi B+)
- HTTP-Audio-Streaming
- Senderwahl und Metadaten-API
- systemd-Service
- Empfangstest am endgueltigen Standort in Malta
- Test mit externer DAB-Yagi-Antenne
- Integration in Sonos Web

## USB-Treiber: Low-Level und High-Level

Update 2026-12-31:

Der ATOTO AC-4475S identifiziert sich als C2W mit Firmware-Level 10.
Das High-Level-Protokoll wurde am 30.12.2026 unter WSL fuer FIC- und
MSC-Empfang sowie Offline-HE-AAC-Decodierung validiert
(13,920 Sekunden Audio ohne RS-, AU- oder AAC-Fehler).

Seit 31.12.2026 steht ein separates Rust-Backend zur Verfuegung:

| Datei | Aufgabe |
|---|---|
| `src/raon.rs` | Bestehender registerbasierter Low-Level-Treiber |
| `src/highlevel.rs` | High-Level-USB-Kommandos fuer C2W, Firmware-Level 10 |
| `src/tuner.rs` | Gemeinsame CLI-Tuner-Schnittstelle |
| `src/lib.rs` | Gemeinsame FIC-/Ensemble-Verarbeitung |
| `src/main.rs` | CLI-Treiberauswahl und Wiedergabe |

FIC-Parser, DAB+-Superframe-Decoder, HE-AAC-Decoder sowie
DLS-/SLS-Verarbeitung werden von beiden Backends gemeinsam genutzt.
`raon.rs` und der GUI-Receiver bleiben unveraendert. Das GUI
verwendet weiterhin den Low-Level-Treiber.

Der Low-Level-Treiber bleibt vorerst Standard und Rueckfalloption.

    dabstick --driver lowlevel stations -c 6A
    dabstick --driver highlevel stations -c 6A

    dabstick --driver highlevel play \
        -c 6A -t 60 --no-audio AC47

Nach der ARMv6-Portierung wurden auf dem Raspberry Pi B+
die Senderliste auf 6A sowie drei unmittelbar aufeinanderfolgende
60-Sekunden-Audiotests (88.6, 72 kbit/s) erfolgreich durchgefuehrt.
DLS, SLS und HE-AAC-Decodierung funktionieren; alle drei Audiotests
lieferten 493 Superframes und 59,160 Sekunden decodiertes Audio
ohne gemeldete RS-/AU-/AAC-Fehler.

Ein reproduzierbarer USB-Timeout beim erneuten Programmstart
wurde im getesteten Szenario behoben: Die aktive USB-Konfiguration
wird abgefragt und Konfiguration 1 nur bei Bedarf gesetzt.
Siehe [High-Level USB Protocol](dab-node-atoto-protocol.md)
fuer Details zur USB-Initialisierung, zum Protokoll und zu den
verbleibenden Einschraenkungen.

Der 30-Minuten-High-Level-Test auf 6D (OE3, 112 kbit/s)
wurde erfolgreich abgeschlossen (Exit-Code 0): 14.992 Superframes,
1.799,040 Sekunden decodiertes Audio, sechs korrigierte Bytes,
keine nicht korrigierbaren Codewoerter und keine AU-/AAC-Fehler.
DLS und SLS wurden empfangen.

| Messwert (Pi B+, 30 Minuten) | Low-Level | High-Level |
|---|---:|---:|
| Superframes | 14998 | 14992 |
| Decodierte Audiodauer (s) | 1799,760 | 1799,040 |
| CPU-Mittelwert | 24,38 % | 27,26 % |
| Maximaler RSS (KiB) | 4324 | 4320 |

Der High-Level-Treiber benoetigt in diesem Test rund 2,88
Prozentpunkte mehr CPU-Zeit (ca. 11,8 % relativ). Der
Speicherverbrauch ist praktisch identisch. Der Low-Level-Treiber
bleibt daher Standard. High-Level ist eine funktionsfaehige
Alternative fuer C2W, Firmware-Level 10. Die Hardware-Overrun-
Erkennung im High-Level-Backend ist noch nicht verifiziert.

Antennen-Phantomspeisung: externe passive HF-DC-Sperre,
keine Aenderung am Empfaenger.

## Headless operation and ARMv6 support

The low-level driver supports headless PCM decoding using
the `--no-audio` command-line option.

ARMv6 cross-compilation and a 30-minute low-level endurance
test on the Raspberry Pi B+ have been successfully validated.
The high-level backend was also cross-compiled and validated
in repeated 60-second headless decoding runs on the same board.
The high-level backend also passed its 30-minute endurance test
on the same ARMv6 hardware. Both backends decode in real time
without reported uncorrectable codewords or AAC errors.

Additional documentation:

- [Performance benchmarks](dab-node-atoto-benchmarks.md)
- [ARMv6 cross-compilation](dab-node-armv6-build.md)
