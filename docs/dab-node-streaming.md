# DAB+ Node – HTTP streaming

## Architecture

ATOTO USB receiver
  -> DABstick
  -> DAB+ / HE-AAC decoding
  -> PCM S16LE, 48 kHz, stereo
  -> LAME MP3 encoding
  -> HTTP multi-client streaming

Local ALSA playback is not required.

## Hardware

- Raspberry Pi Model B+ Rev 1.2
- ARMv6, 700 MHz, single core
- ATOTO AC-4475S
- Low-level USB driver
- Raspberry Pi OS armhf

## PCM output

The --pcm-stdout option writes raw signed 16-bit
little-endian stereo PCM at 48000 Hz to stdout.
Diagnostic output is written to stderr.

A 60-second test on OE3 (6D / A203, 112 kbit/s)
produced 11450880 bytes of PCM, corresponding to
59.640 seconds of decoded audio.

All decoder error and overrun counters were zero.

## MP3 encoding benchmarks

Tests performed on 2026-12-31.

| Encoder | Test duration | CPU | Decoded audio | Overruns |
|---|---:|---:|---:|---:|
| LAME default | 60 s | 58.77% | 59.280 s | 0 |
| FFmpeg/libmp3lame | 60 s | 67.80% | 57.480 s | 2 |
| LAME q5 | 300 s | 49.53% | 299.760 s | 0 |

CPU percentages refer to the measured pipeline,
including initialization overhead.

The optimized LAME configuration completed the
300-second test without RS, AU or AAC errors.

Selected encoder configuration:

    lame -r -s 48 --bitwidth 16 --signed --little-endian \
        -m j -b 128 --cbr -q 5 --noreplaygain --silent - -

Output bitrate: 128 kbit/s.

## HTTP streaming prototype V2

Source: dab-node/streaming/dab-http-test-v2.py

- One shared DAB receiver and MP3 encoder
- Up to eight concurrent HTTP connections
- Bounded per-client queues
- Recent MP3 history for new clients
- Automatic source shutdown when idle
- Health endpoint
- Runs without root once USB permissions are configured

Simultaneous playback was verified on an X1 laptop
and an iPhone.

A warm-stream curl test measured a time to first
byte of 47 ms.

## Extended streaming test

| Metric | Result |
|---|---:|
| Elapsed time | 573.436 s |
| Decoded audio | 566.800 s |
| Superframes | 4725 |
| Corrected bytes | 1 |
| Uncorrectable codewords | 70 |
| Bad access units | 5 |
| AAC decode errors | 0 |
| Receiver overruns | 13 |

The stream was audible on both clients.

Approximately 30 seconds of perceived playback
delay were reported. The actual end-to-end latency
was not instrumentally measured.

## Open issues

- Investigate receiver overruns under encoder load
- Decouple PCM output with a bounded asynchronous queue
- Measure end-to-end latency
- Test Sonos playback
- Implement service deployment and station control

## Installation site test - 2027-01-02

The Raspberry Pi was installed at the attic location.
Network connectivity and USB permissions work after boot.

Reception on channel 6D is intermittent with the
original windshield antenna. No continuous audio
decoding has been achieved at this location yet.

Further RF tests require the external DAB antenna
and a DC block for the receiver's antenna supply.

The streaming tests above were performed at the
previous location with substantially better reception.
