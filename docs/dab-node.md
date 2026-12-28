# DAB+ Receiver Node

Stand: 28. Dezember 2026

## Ziel

Ein separater, headless DAB+-Empfaenger stellt Audio
ueber das Netzwerk fuer Sonos Web und Sonos bereit.

## Architektur

    DAB+ Antenne
         |
    DAB+ USB Receiver
         |
    Raspberry Pi 2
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
| HTTP Streaming | Offen | Offen |

## Dokumentation

- [RTL-SDR und welle-cli](dab-node-rtlsdr.md)
- [ATOTO AC-4475S und dabstick](dab-node-atoto.md)
- [Integrierter dabstick-Quellcode](../dab-node/dabstick/)

## Aktueller Entwicklungsstand

ATOTO AC-4475S ist aufgrund der erfolgreichen
Empfangs- und Audiotests unter Linux WSL derzeit
die bevorzugte Empfangsvariante.

Die RTL-SDR-Variante bleibt als Alternative erhalten.

Die Integration in Sonos Web ist noch nicht erfolgt.
Die produktive Anwendung v0.1.0 bleibt unveraendert.

## Projektverfolgung

https://github.com/lexxi/sonos-web/issues/1
