#!/usr/bin/env python3

import sys
import argparse
import json
import subprocess
import threading
from _thread import lock
from argparse import ArgumentParser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from subprocess import Popen
from threading import Condition
from typing import IO, Any


def read_message(stream: IO[bytes]) -> dict[str, Any] | None:
    headers: dict[str, str] = {}

    while True:
        line: bytes = stream.readline()

        if not line:
            return None

        line: str = line.decode("ascii").strip()

        if not line:
            break

        key, separator, value = line.partition(":")

        if not separator:
            raise ValueError(f"Invalid header: {line!r}")

        headers[key.strip().lower()] = value.strip()

    if "content-length" not in headers:
        raise ValueError('Missing "Content-Length" header.')

    length: int = int(headers["content-length"])

    if length < 0:
        raise ValueError('Invalid "Content-Length".')

    body: bytes = stream.read(length)

    if len(body) != length:
        raise EOFError("Incomplete message body.")

    return json.loads(body.decode("utf-8"))


def write_message(stream: IO[bytes], message: Any) -> None:
    body: bytes = json.dumps(
        message,
        separators=(",", ":"),
        ensure_ascii=False,
    ).encode("utf-8")

    header: bytes = f"Content-Length: {len(body)}\r\n\r\n".encode("ascii")

    stream.write(header + body)
    stream.flush()


class RpcBridge:
    def __init__(self, command: list[str], timeout: float) -> None:
        self.timeout: float = timeout
        self.lock: lock = threading.Lock()
        self.responses: list[dict[str, Any] | None] = []
        self.notifications: list[Any] = []

        self.process: Popen[bytes] = Popen(
            command,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=None,
            bufsize=0,
        )

        self.response_ready: Condition = Condition()

        threading.Thread(
            target=self._read_stdout,
            daemon=True,
        ).start()

        threading.Thread(
            target=self._read_stderr,
            daemon=True,
        ).start()

    def _read_stdout(self) -> None:
        try:
            while True:
                if not self.process.stdout:
                    break

                response: dict[str, Any] | None = read_message(self.process.stdout)

                if response is None:
                    break

                # Server notification.
                if response.get("id") is None:
                    self.notifications.append(response)
                    print(response)

                    continue

                with self.response_ready:
                    self.responses.append(response)
                    self.response_ready.notify()

        except Exception as error:  # noqa: BLE001
            print(f'[RPC] "stdout" reader failed: {error}')

        finally:
            with self.response_ready:
                self.responses.append(None)
                self.response_ready.notify_all()

    def _read_stderr(self) -> None:
        try:
            while True:
                if not self.process.stderr:
                    break

                print(self.process.stderr.read(), file=sys.stderr)

        except Exception as error:  # noqa: BLE001
            print(f'[RPC] "stderr" reader failed: {error}')

    def send(self, request: Any) -> dict[str, Any]:
        with self.lock:
            if self.process.poll() is not None:
                raise RuntimeError("RPC process has exited.")

            with self.response_ready:
                if self.responses:
                    raise RuntimeError("Unexpected pending RPC response.")

            if not self.process.stdin:
                raise RuntimeError('"stdin" is None.')

            write_message(self.process.stdin, request)

            with self.response_ready:
                if not self.response_ready.wait_for(
                    lambda: bool(self.responses),
                    timeout=self.timeout,
                ):
                    self.process.kill()

                    raise TimeoutError("Killed process: RPC response timed out.")

                response: dict[str, Any] | None = self.responses.pop(0)

            if response is None:
                raise RuntimeError('RPC process closed "stdout".')

            return response

    def close(self) -> None:
        if self.process.poll() is None:
            self.process.terminate()

            try:
                self.process.wait(timeout=2)

            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()


def make_handler(bridge: RpcBridge):
    class Handler(BaseHTTPRequestHandler):
        def do_POST(self) -> None:
            if self.path != "/rpc":
                self.send_error(404)

                return

            try:
                length = int(self.headers.get("Content-Length", 0))

                if length <= 0 or length > 1_000_000:
                    self.send_error(400, "Invalid request size.")

                    return

                request: Any = json.loads(self.rfile.read(length))
                response: dict[str, Any] = bridge.send(request)

                payload: bytes = json.dumps(
                    response,
                    ensure_ascii=False,
                ).encode("utf-8")

                self.send_response(200)
                self.send_header("Content-Type", "application/json; charset=utf-8")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            except TimeoutError as error:
                self.send_error(504, f"{error}")

            except Exception as error:  # noqa: BLE001
                self.send_error(502, f"{error}")

        def log_message(self, format, *args):
            print("[HTTP]", format % args)

    return Handler


def main() -> None:
    parser: ArgumentParser = ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=5959)
    parser.add_argument("--timeout", type=float, default=None)
    parser.add_argument("command", nargs=argparse.REMAINDER)

    args = parser.parse_args()
    command: list[str] = args.command

    if command and command[0] == "--":
        command: list[str] = command[1:]

    if not command:
        parser.error("Missing RPC server command.")

    bridge = RpcBridge(command, args.timeout)

    server = ThreadingHTTPServer(
        (args.host, args.port),
        make_handler(bridge),
    )

    print(f"Listening on http://{args.host}:{args.port}/rpc")

    try:
        server.serve_forever()

    except KeyboardInterrupt:
        ...

    server.server_close()
    bridge.close()


if __name__ == "__main__":
    main()
