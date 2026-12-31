# ATOTO DAB+ Receiver – Performance Benchmarks

Test date: 2026-12-31

## Scope

Benchmarks of the register-based low-level and high-level USB
drivers using the ATOTO AC-4475S receiver (USB VID:PID 16c0:05dc).
The existing low-level results provide the reference baseline.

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

## Low-level short-duration benchmarks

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

## Raspberry Pi B+ low-level endurance test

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
high-level USB driver comparison documented below.

Audio encoding, HTTP streaming, multi-client operation
and extended unattended operation remain untested.

## High-level driver comparison

### Raspberry Pi B+ repeat-start test (2026-12-31)

Backend: C2W, firmware level 10. The corrected Rust high-level
binary was deployed as `/tmp/dabstick-hl2`; its build uses the same
ARMv6 cross-toolchain and target sysroot as the low-level reference.

The full station list on 6A was received successfully.
Reopening the receiver initially caused an echo timeout.
Conditional USB configuration resolved the reproduced restart
failure (see [protocol details](dab-node-atoto-protocol.md)).

Three 60-second tests were performed consecutively without
disconnecting the receiver.

Station: 88.6, channel 6A, SId AC47, subchannel 11, 72 kbit/s.
HE-AAC, 48000 Hz, stereo; DLS and SLS received.

```bash
for i in 1 2 3; do
    echo "=== Test $i ==="
    sudo /tmp/dabstick-hl2 --driver highlevel play \
        -c 6A -t 60 --no-audio \
        --slides /tmp/dab-hl-slides AC47 || break
done
```

| Metric | Run 1 | Run 2 | Run 3 |
|---|---:|---:|---:|
| Elapsed time (s) | 60.008 | 60.014 | 60.016 |
| Superframes | 493 | 493 | 493 |
| Corrected bytes | 0 | 0 | 0 |
| Uncorrectable codewords | 0 | 0 | 0 |
| Bad access units | 0 | 0 | 0 |
| AAC decoding errors | 0 | 0 | 0 |
| Decoded access units | 1479 | 1479 | 1479 |
| PCM samples | 5679360 | 5679360 | 5679360 |
| Decoded audio duration (s) | 59.160 | 59.160 | 59.160 |

The CLI reported zero overruns in all three high-level runs,
but hardware-overrun detection is not yet verified for this backend.
CPU and RSS were not measured for these three runs.

### Short-run comparison (88.6, 72 kbit/s)

| Metric | Low-level reference | High-level (each of 3 runs) |
|---|---:|---:|
| Test limit | 60 s | 60 s |
| Superframes | 498 (one reference run) | 493 |
| Decoded audio duration | 59.760 s | 59.160 s |
| Corrected bytes / uncorrectable words | 0 / 0 | 0 / 0 |
| Bad AUs / AAC errors | 0 / 0 | 0 / 0 |
| Mean process CPU (top) | 22.7% | Not measured |
| RSS | 4.18 MiB | Not measured |

The repeated difference of five superframes (0.600 seconds)
may reflect startup behavior, but the short tests cannot
establish whether there is a fixed startup loss or an ongoing
data deficit. The longer test will provide additional evidence.

### Raspberry Pi B+ high-level endurance test (passed 2026-12-31)

Station: Hitradio OE3, channel 6D, SId A203, subchannel 7,
112 kbit/s. Test limit: 1800 seconds, headless mode.

```bash
set -o pipefail
sudo bash -c '
    TIMEFORMAT="CPU: %P | User: %3U s | System: %3S s | Real: %3R s"
    time /tmp/dabstick-hl2 --driver highlevel play \
        -c 6D -t 1800 --no-audio \
        --slides /tmp/dab-hl-endurance-slides A203
' 2>&1 | tee /tmp/dab-hl-endurance.log
echo "Exit-Code: $?"
```

Additional process-monitoring command:

    top -b -d 5 -n 360 -p "$(pgrep -n -x dabstick-hl2)" \
        | tee /tmp/dab-hl-cpu.log

#### Endurance results

| Metric | Low-level reference | High-level |
|---|---:|---:|
| Elapsed playback time | 1800.012 s | 1800.013 s |
| Superframes | 14998 | 14992 |
| Corrected bytes | 0 | 6 |
| Uncorrectable codewords | 0 | 0 |
| Bad access units | 0 | 0 |
| AAC decoding errors | 0 | 0 |
| Reported overruns | 0 | 0* |
| Decoded access units | 44994 | 44976 |
| PCM samples | 172776960 | 172707840 |
| Decoded audio duration | 1799.760 s | 1799.040 s |
| Slideshow images logged | 15 | 13 |
| Exit code | 0 | 0 |

*The high-level hardware-overrun indicator is not yet verified.
Zero reported overruns does not prove that no hardware overflow
or undetected data gap occurred.

#### Resource consumption

| Metric | Low-level reference | High-level |
|---|---:|---:|
| Process samples (top) | 180 | 358 |
| Sampling interval | 10 s | 5 s |
| Mean process CPU | 24.38% | 27.26% |
| Maximum process CPU | 25.00% | 27.90% |
| Initial RSS | 4276 KiB | 4280 KiB |
| Final and maximum RSS | 4324 KiB | 4320 KiB |
| RSS growth | 48 KiB | 40 KiB |

The first CPU sample was excluded from both means. The high-level
log contains 358 process rows; subsequent empty process lists
are not samples of a running receiver. CPU sampling intervals
differ, so this is a practical comparison rather than a controlled
microbenchmark.

Additional complete-process measurements from shell `time`
for the high-level run:

| Metric | High-level |
|---|---:|
| Wall clock (including startup and shutdown) | 1804.808 s |
| User CPU time | 378.280 s |
| System CPU time | 112.998 s |
| Total CPU time | 491.278 s |
| Mean CPU (total CPU / wall clock) | 27.22% |

No separate temperature, clock or throttling log is available
for the high-level run in this comparison; the earlier hardware-monitoring data
belongs to the low-level reference.

For a compact top summary on the Pi (matching the receiver process
rows and ignoring the first CPU sample):

```bash
LC_ALL=C awk '
$1 ~ /^[0-9]+$/ && $12 ~ /^dabstick/ {
    n++
    cpu = $9 + 0
    rss = $6 + 0
    if (n == 1) {
        first_rss = rss
        min_rss = rss
    } else {
        sum += cpu
        count++
        if (cpu > max_cpu) max_cpu = cpu
    }
    if (rss < min_rss) min_rss = rss
    if (rss > max_rss) max_rss = rss
    last_rss = rss
}
END {
    printf "Samples: %d\n", n
    if (count)
        printf "CPU mean: %.2f%%\nCPU max: %.2f%%\n", sum/count, max_cpu
    printf "RSS initial: %d KiB\n", first_rss
    printf "RSS final: %d KiB\n", last_rss
    printf "RSS min/max: %d/%d KiB\n", min_rss, max_rss
}' /tmp/dab-hl-cpu.log
```

#### Comparison and decision

Both backends successfully completed the 30-minute real-time
headless decoding test on the 700 MHz Raspberry Pi B+.
The high-level run corrected six bytes without uncorrectable
codewords or AAC decoding failures. DLS and SLS were received.
The difference of six superframes (0.720 s) relative to the
low-level reference is close to the short-run difference
(0.600 s). This is consistent with a fixed startup delay rather
than a substantial continuous data deficit, but does not prove
gap-free reception or establish the precise loss mechanism.

Under these conditions high-level mean CPU is 2.88 percentage
points (about 11.8% relative) higher than low-level while RSS
is essentially identical. Both leave substantial CPU headroom;
the extra CPU cost has not been profiled. Differences in polling
intervals, USB transaction sizes and FIC draining are possible
contributors, not established causes.

Decision: keep low-level as the default and reference backend.
High-level remains an operational, selectable alternative for
C2W firmware level 10. Full high-level Band III scan, hardware
overrun detection, unattended recovery, longer tests, and audio
encoding/HTTP streaming remain open.
