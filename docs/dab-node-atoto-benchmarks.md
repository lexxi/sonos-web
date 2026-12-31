# ATOTO DAB+ Receiver – Performance Benchmarks

Test date: 2026-12-31

## Scope

Benchmarks of the existing register-based low-level USB driver
using the ATOTO AC-4475S receiver (USB VID:PID 16c0:05dc).

The headless mode performs USB reception, DAB+ superframe
processing, Reed-Solomon correction, HE-AAC decoding,
DLS text processing and SLS slideshow extraction.

Decoded PCM samples are discarded. No audio device,
audio encoder or HTTP streaming server is used.

## Hardware platforms

| Parameter | VIA Eden Thin Client | Raspberry Pi B+ |
|---|---|---|
| Architecture | i686 | ARMv6 |
| CPU | VIA Eden | ARM1176JZF-S |
| CPU clock | 1000 MHz | 700 MHz |
| CPU cores | 1 | 1 |
| Operating system | antiX Linux | Raspberry Pi OS |
| Available total RAM | 1757 MiB | 426.9 MiB |

## Short-duration benchmarks

| Platform | Station | Bitrate | Duration | Mean CPU | RSS |
|---|---|---:|---:|---:|---:|
| VIA Eden | 88.6 | 72 kbit/s | 60 s | 27.9% | 4.91 MiB |
| VIA Eden | OE3 | 112 kbit/s | 60 s | 28.1% | 4.98 MiB |
| Raspberry Pi B+ | 88.6 | 72 kbit/s | 60 s | 22.7% | 4.18 MiB |
| Raspberry Pi B+ | OE3 | 112 kbit/s | 60 s | 24.4% | 4.18 MiB |

All listed short-duration tests completed without
uncorrectable codewords, bad access units, AAC decoding
errors or buffer overruns.

CPU measurements are based on top sampling intervals.
The sampling windows differ between tests.

## Raspberry Pi B+ endurance test

Station: Hitradio OE3
DAB channel: 6D
Service ID: A203
Subchannel: 7
Bitrate: 112 kbit/s
Audio format: HE-AAC, 48000 Hz, stereo

Command:

    sudo ./dabstick-armv6 play \
        -c 6D -t 1800 --no-audio \
        --slides /tmp/dab-test-slides A203

### Results

| Metric | Result |
|---|---:|
| Elapsed time | 1800.012 s |
| Superframes | 14998 |
| Corrected bytes | 0 |
| Uncorrectable codewords | 0 |
| Bad access units | 0 |
| AAC decoding errors | 0 |
| Buffer overruns | 0 |
| Decoded access units | 44994 |
| PCM samples | 172776960 |
| Decoded audio duration | 1799.760 s |
| Slideshow images | 15 |
| Exit code | 0 |

### Resource consumption

| Metric | Result |
|---|---:|
| CPU samples | 180 |
| Sampling interval | 10 s |
| Mean process CPU | 24.38% |
| Maximum process CPU | 25.0% |
| Initial RSS | 4276 KiB |
| Final and maximum RSS | 4324 KiB |
| RSS increase | 48 KiB |
| Last sampled CPU time | 438.16 s |
| Minimum temperature | 39.0 C |
| Maximum temperature | 40.1 C |
| Sampled ARM clock | 700 MHz |
| Throttling flags | 0x0 |

The first CPU sample was excluded from the mean because
it does not represent a regular ten-second interval.

Hardware monitoring used 60 samples at approximately
30-second intervals.

### Monitoring commands

    LC_ALL=C top -b -d 10 -n 180 \
        -p "$(pgrep -n -x dabstick-armv6)"

    for i in $(seq 1 60); do
        date '+%F %T'
        vcgencmd get_throttled
        vcgencmd measure_temp
        vcgencmd measure_clock arm
        sleep 30
    done

## VIA Eden endurance test

The thin client powered off after approximately 20 minutes.
BIOS settings were also reset.

The underlying hardware fault was not identified.
The interrupted test is not classified as a driver failure.

## Conclusion

The Raspberry Pi B+ successfully completed the 30-minute
low-level driver endurance test without reported decoding
errors or overruns.

No significant memory growth or thermal issues were observed.

The Raspberry Pi B+ is the reference platform for the
upcoming high-level USB driver comparison.

Audio encoding, HTTP streaming, multi-client operation
and extended unattended operation remain untested.

## High-level driver comparison

Pending implementation and testing on identical hardware.

The existing low-level driver remains the reference
implementation and fallback option.
