#!/usr/bin/env python3
"""Shared-source HTTP streaming prototype for a locally connected DAB receiver."""

import argparse
import os
import queue
import select
import shutil
import signal
import subprocess
import sys
import threading
import time
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit


def note(message):
    print(message, file=sys.stderr, flush=True)


def signal_if_running(process, sig):
    if process is not None and process.poll() is None:
        try:
            process.send_signal(sig)
        except ProcessLookupError:
            pass


def wait_or_kill(process, timeout=3):
    if process is None:
        return
    try:
        process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        signal_if_running(process, signal.SIGTERM)
        try:
            process.wait(timeout=1)
        except subprocess.TimeoutExpired:
            signal_if_running(process, signal.SIGKILL)
            process.wait()


def stop_pipeline(receiver, encoder):
    """Stop the tuner gracefully and drain the encoder briefly on disconnect."""
    signal_if_running(receiver, signal.SIGINT)
    if encoder is not None and encoder.stdout is not None:
        # Keep draining while the receiver stops; otherwise a full downstream
        # pipe could block writing PCM and prevent a clean USB shutdown.
        deadline = time.monotonic() + 4
        try:
            while time.monotonic() < deadline:
                readable, _, _ = select.select([encoder.stdout], [], [], 0.1)
                if readable:
                    if not os.read(encoder.stdout.fileno(), 16384):
                        break
                elif encoder.poll() is not None:
                    break
        except (OSError, ValueError):
            pass
        finally:
            encoder.stdout.close()

    if receiver is not None and receiver.stdout is not None:
        if not receiver.stdout.closed:
            receiver.stdout.close()

    signal_if_running(encoder, signal.SIGTERM)
    wait_or_kill(encoder)
    wait_or_kill(receiver, timeout=5)

    if receiver is not None:
        note(f"receiver exit: {receiver.returncode}")
    if encoder is not None:
        note(f"encoder exit: {encoder.returncode}")


# Keep at most about 1.5 seconds of compressed audio for a new client.
HISTORY_BYTES = 24 * 1024
CLIENT_QUEUE_CHUNKS = 64
MAX_CLIENTS = 8
IDLE_GRACE = 5.0


def mp3_frame_size(data, pos):
    """Length of a MPEG-1 Layer III frame, or zero for an invalid header."""
    if len(data) - pos < 4:
        return 0
    if data[pos] != 0xff or (data[pos + 1] & 0xfe) != 0xfa:
        return 0
    bitrates = (0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0)
    rates = (44100, 48000, 32000, 0)
    header = data[pos + 2]
    kbps = bitrates[header >> 4]
    rate = rates[(header >> 2) & 3]
    if not kbps or not rate:
        return 0
    return 144000 * kbps // rate + ((header >> 1) & 1)


class MP3Frames:
    """Pass through complete frame-aligned MP3 data; retain only partial frames."""
    def __init__(self):
        self.buffer = bytearray()
        self.synced = False

    def feed(self, chunk):
        self.buffer.extend(chunk)
        pos = 0
        output = bytearray()
        while len(self.buffer) - pos >= 4:
            size = mp3_frame_size(self.buffer, pos)
            if not size:
                self.synced = False
                pos += 1
                continue
            if len(self.buffer) - pos < size:
                break
            if not self.synced:
                # Confirm a second frame header before trusting initial sync.
                if len(self.buffer) - pos < size + 4:
                    break
                if not mp3_frame_size(self.buffer, pos + size):
                    pos += 1
                    continue
                self.synced = True
            output.extend(self.buffer[pos:pos + size])
            pos += size
        del self.buffer[:pos]
        return bytes(output)


class Client:
    def __init__(self):
        self.chunks = queue.Queue(maxsize=CLIENT_QUEUE_CHUNKS)
        self.closed = threading.Event()

    def read(self, timeout):
        deadline = time.monotonic() + timeout
        while not self.closed.is_set():
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("no MP3 data for client")
            try:
                chunk = self.chunks.get(timeout=min(0.25, remaining))
                if not self.closed.is_set():
                    return chunk
            except queue.Empty:
                pass
        return b""


class SharedStream:
    """One receiver and encoder, multiple independent HTTP consumers."""

    def __init__(self, args):
        self.args = args
        self.lock = threading.Lock()
        self.clients = set()
        self.history = deque()
        self.history_bytes = 0
        self.empty_since = None
        self.state = "idle"
        self.worker = None
        self.closing = False

    def status(self):
        with self.lock:
            return self.state, len(self.clients)

    def subscribe(self):
        with self.lock:
            if self.closing or self.state == "stopping" or len(self.clients) >= MAX_CLIENTS:
                return None
            client = Client()
            if self.history:
                client.chunks.put_nowait(b"".join(self.history))
            self.clients.add(client)
            self.empty_since = None
            if self.state == "idle":
                self.state = "starting"
                self.worker = threading.Thread(target=self.run, name="dab-source")
                self.worker.start()
            return client

    def unsubscribe(self, client):
        with self.lock:
            self.clients.discard(client)
            client.closed.set()
            if not self.clients and self.empty_since is None:
                self.empty_since = time.monotonic()

    def publish(self, frames):
        with self.lock:
            if self.closing:
                return
            self.state = "streaming"
            self.history.append(frames)
            self.history_bytes += len(frames)
            while self.history_bytes > HISTORY_BYTES and len(self.history) > 1:
                self.history_bytes -= len(self.history.popleft())

            for client in tuple(self.clients):
                try:
                    client.chunks.put_nowait(frames)
                except queue.Full:
                    # Do not silently drop compressed frames or block the tuner.
                    self.clients.remove(client)
                    client.closed.set()
                    note("slow client disconnected (MP3 queue full)")
            if not self.clients and self.empty_since is None:
                self.empty_since = time.monotonic()

    def should_stop(self):
        with self.lock:
            if self.closing or (
                not self.clients
                and self.empty_since is not None
                and time.monotonic() - self.empty_since >= IDLE_GRACE
            ):
                self.state = "stopping"
                return True
            return False

    def run(self):
        receiver = None
        encoder = None
        try:
            if self.should_stop():
                return
            args = self.args
            receiver = subprocess.Popen(
                [
                    args.dabstick, "--driver", args.driver,
                    "play", "-c", args.channel,
                    "--pcm-stdout", "--slides", args.slides, args.station,
                ],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                bufsize=0,
                start_new_session=True,
            )
            encoder = subprocess.Popen(
                [
                    args.lame, "-r", "-s", "48",
                    "--bitwidth", "16", "--signed", "--little-endian",
                    "-m", "j", "-b", "128", "--cbr",
                    "-q", "5", "--noreplaygain", "--silent", "-", "-",
                ],
                stdin=receiver.stdout,
                stdout=subprocess.PIPE,
                bufsize=0,
                start_new_session=True,
            )
            receiver.stdout.close()
            note(f"source started: DABstick PID {receiver.pid}, LAME PID {encoder.pid}")

            parser = MP3Frames()
            have_frames = False
            last_frame = time.monotonic()
            while not self.should_stop():
                ready, _, _ = select.select([encoder.stdout], [], [], 0.25)
                if ready:
                    chunk = os.read(encoder.stdout.fileno(), 8192)
                    if not chunk:
                        raise RuntimeError("encoder closed the MP3 pipe")
                    frames = parser.feed(chunk)
                    if frames:
                        self.publish(frames)
                        have_frames = True
                        last_frame = time.monotonic()
                if time.monotonic() - last_frame > (15 if have_frames else 25):
                    raise TimeoutError("no complete MP3 frames from encoder")

        except (OSError, RuntimeError) as exc:
            note(f"source error: {exc}")
        finally:
            with self.lock:
                self.state = "stopping"
                for client in self.clients:
                    client.closed.set()
                self.clients.clear()
                self.history.clear()
                self.history_bytes = 0
                self.empty_since = None
            try:
                stop_pipeline(receiver, encoder)
            finally:
                with self.lock:
                    self.state = "idle"
                    self.worker = None
                note("tuner available")

    def shutdown(self):
        with self.lock:
            self.closing = True
            for client in self.clients:
                client.closed.set()
            self.clients.clear()
            worker = self.worker
        if worker is not None:
            worker.join()


PLAYER_PAGE = b"""<!doctype html>
<html lang="de"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>DAB Radio</title></head><body>
<h1>DAB Radio</h1>
<audio controls preload="none" src="/stream.mp3"></audio>
<p><a href="/stream.mp3">Direkter MP3-Stream</a></p>
</body></html>"""


class StreamingServer(ThreadingHTTPServer):
    daemon_threads = False
    block_on_close = True

    def __init__(self, address, args):
        self.hub = SharedStream(args)
        super().__init__(address, StreamHandler)


class StreamHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.0"
    server_version = "DAB-HTTP-Test/0.2"
    sys_version = ""

    def setup(self):
        super().setup()
        self.connection.settimeout(8)

    def fixed_response(self, body, content_type, head_only=False):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if not head_only:
            self.wfile.write(body)

    def send_stream_headers(self):
        # A continuous live stream is not a seekable file. Never fabricate
        # Content-Length or Content-Range for a media probe.
        self.send_response(200)
        self.send_header("Content-Type", "audio/mpeg")
        self.send_header("Accept-Ranges", "none")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True

    def reject_busy(self):
        self.send_response(503)
        self.send_header("Retry-After", "3")
        self.send_header("Content-Length", "0")
        self.send_header("Connection", "close")
        self.end_headers()
        self.close_connection = True

    def send_health(self, head_only=False):
        state, count = self.server.hub.status()
        self.fixed_response(f"{state} clients={count}\n".encode(), "text/plain; charset=utf-8", head_only)

    def do_HEAD(self):
        path = urlsplit(self.path).path
        if path == "/stream.mp3":
            self.send_stream_headers()
        elif path == "/health":
            self.send_health(head_only=True)
        elif path == "/":
            self.fixed_response(PLAYER_PAGE, "text/html; charset=utf-8", head_only=True)
        else:
            self.send_error(404)

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/":
            self.fixed_response(PLAYER_PAGE, "text/html; charset=utf-8")
            return
        if path == "/health":
            self.send_health()
            return
        if path == "/favicon.ico":
            self.send_response(204)
            self.end_headers()
            return
        if path != "/stream.mp3":
            self.send_error(404)
            return

        range_header = self.headers.get("Range", "")
        note(f"client GET {self.client_address[0]} range={range_header[:100]!r}")
        client = self.server.hub.subscribe()
        if client is None:
            self.reject_busy()
            return

        sent = False
        state, count = self.server.hub.status()
        note(f"client subscribed: {self.client_address[0]} ({state}, {count} clients)")
        try:
            chunk = client.read(timeout=25)
            if not chunk:
                self.send_error(503, "receiver or encoder did not produce audio")
                return

            sent = True
            self.send_stream_headers()
            while chunk:
                self.wfile.write(chunk)
                chunk = client.read(timeout=15)

        except (BrokenPipeError, ConnectionResetError):
            note(f"client disconnected: {self.client_address[0]}")
        except TimeoutError as exc:
            note(f"client timeout: {exc}")
            if not sent:
                try:
                    self.send_error(504, "stream startup timed out")
                except OSError:
                    pass
        except OSError as exc:
            note(f"client I/O error: {exc}")
        finally:
            self.close_connection = True
            self.server.hub.unsubscribe(client)
            state, count = self.server.hub.status()
            note(f"client released: {self.client_address[0]} ({state}, {count} clients)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bind", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8088)
    parser.add_argument("--dabstick", default="/tmp/dabstick-pcm")
    parser.add_argument("--driver", choices=["lowlevel", "highlevel"], default="lowlevel")
    parser.add_argument("--channel", default="6D")
    parser.add_argument("--station", default="A203")
    parser.add_argument("--slides", default="/tmp/dab-http-slides")
    args = parser.parse_args()
    args.dabstick = str(Path(args.dabstick).expanduser().resolve())
    if not os.access(args.dabstick, os.X_OK) or not Path(args.dabstick).is_file():
        parser.error(f"not an executable file: {args.dabstick}")
    args.lame = shutil.which("lame")
    if args.lame is None:
        parser.error("lame executable not found")
    if os.geteuid() == 0:
        parser.error("run this server without sudo; grant USB access via udev")

    server = StreamingServer((args.bind, args.port), args)
    note(f"HTTP: http://{args.bind}:{server.server_port}/")
    note(f"MP3:  http://{args.bind}:{server.server_port}/stream.mp3")
    note(f"station: {args.channel} / {args.station}; {args.driver}; up to {MAX_CLIENTS} connections")
    try:
        server.serve_forever(poll_interval=0.25)
    except KeyboardInterrupt:
        note("stopping HTTP server")
    finally:
        server.hub.shutdown()
        server.server_close()


if __name__ == "__main__":
    main()
