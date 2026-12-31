# DAB+ Receiver Node

Stand: 31. Dezember 2026

## Ziel

Ein separater, headless DAB+-Empfaenger stellt Audio
ueber das Netzwerk fuer Sonos Web und Sonos bereit.

## Architektur

    DAB+ Antenne
         |
    DAB+ USB Receiver
         |
    Raspberry Pi B+ (ARMv6)
         |
    Receiver Software
         |
    HTTP Audio Stream (geplant)
         |
    Sonos Web
         |
    Sonos

## Empfangsvarianten

| Komponente | Variante A | Variante B |
|---|---|---|
| Empfaenger | Nooelec NESDR SMArt v5 | ATOTO AC-4475S |
| Demodulation | Software | Hardware |
| Software | welle-cli | dabstick |
| Sprache | C++ | Rust |
| Empfang bestaetigt | Nein | Ja |
| Audio bestaetigt | Nein | Ja |
| Raspberry Pi 2 Build | Erfolgreich | Offen |
| Raspberry Pi B+ (ARMv6) | Offen | Erfolgreich |
| Headless-DAB+-Decodierung auf Pi B+ | Offen | Bestaetigt |
| HTTP Streaming | Offen | Offen |

## Dokumentation

- [RTL-SDR und welle-cli](dab-node-rtlsdr.md)
- [ATOTO AC-4475S und dabstick](dab-node-atoto.md)
- [ATOTO High-Level USB-Protokoll](dab-node-atoto-protocol.md)
- [Leistungs- und Dauertests](dab-node-atoto-benchmarks.md)
- [ARMv6-Cross-Build](dab-node-armv6-build.md)
- [Integrierter dabstick-Quellcode](../dab-node/dabstick/)

## Aktueller Entwicklungsstand

ATOTO AC-4475S ist aufgrund der erfolgreichen
Empfangs- und Audiotests unter Linux WSL und auf dem
Raspberry Pi Model B+ Rev 1.2 (ARMv6, 700 MHz) derzeit
die bevorzugte Empfangsvariante.

Der registerbasierte Low-Level-Treiber hat den headless
30-Minuten-Dauertest auf dem Pi B+ bestanden. Ein zusaetzlicher
Rust-High-Level-Treiber (C2W, Firmware-Level 10) ist per
`--driver highlevel` aktivierbar. Senderlisten und wiederholte
60-Sekunden-Audiotests wurden erfolgreich validiert.
Der High-Level-30-Minuten-Test (OE3, 112 kbit/s) wurde ebenfalls
erfolgreich abgeschlossen. Die gemessene CPU-Auslastung betraegt
27,26 % gegenueber 24,38 % fuer Low-Level; beide Backends benoetigen
rund 4,2 MiB RSS. Der Low-Level-Treiber bleibt Standard; High-Level
ist eine funktionsfaehige Alternative fuer C2W, Firmware-Level 10.
Der vollstaendige High-Level-Band-III-Scan und unbeaufsichtigte
Langzeitoperation bleiben offen.

Der Raspberry Pi B+ ist die aktuelle Referenzplattform.
Die VIA-Eden-Hardware zeigte einen Abschaltfehler mit BIOS-Reset;
die Ursache wurde nicht geklaert. Sie ist vorerst nicht als
Dauertestplattform vorgesehen.

Die RTL-SDR-Variante bleibt als Alternative erhalten.

Die Integration in Sonos Web ist noch nicht erfolgt.
Die produktive Anwendung v0.1.0 bleibt unveraendert.

## Projektverfolgung

https://github.com/lexxi/sonos-web/issues/1
