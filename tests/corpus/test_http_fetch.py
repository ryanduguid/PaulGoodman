"""Retry timing checks with synthetic responses and a loopback server."""

import io
import socket
import threading
import unittest
import urllib.error
from unittest import mock

from fadden import http_fetch


def _http_error(code):
    return urllib.error.HTTPError(
        "https://example.invalid", code, "err", {}, io.BytesIO(b"{}")
    )


class HttpFetchTests(unittest.TestCase):
    def test_exhausted_attempts_sleep_only_between_requests(self):
        for tries in (0, 1, 3):
            for body in (b'{"error":"unavailable"}', b'not json', None):
                with self.subTest(tries=tries, body=body):
                    events = []

                    def request(*args, **kwargs):
                        events.append("request")
                        if body is None:
                            raise OSError("synthetic transport failure")
                        return io.BytesIO(body)

                    with mock.patch.object(http_fetch.urllib.request, "urlopen", request), \
                            mock.patch.object(http_fetch.time, "sleep", events.append):
                        result = http_fetch.fetch_json("https://example.invalid", tries=tries)
                    self.assertIsNone(result)
                    expected = [] if tries == 0 else ["request"] + [6, "request"] * (tries - 1)
                    self.assertEqual(events, expected)

    def test_success_after_failure_returns_without_another_sleep(self):
        events = []
        responses = iter((b'{"error":"unavailable"}', b'{"value":[]}'))

        def request(*args, **kwargs):
            events.append("request")
            return io.BytesIO(next(responses))

        with mock.patch.object(http_fetch.urllib.request, "urlopen", request), \
                mock.patch.object(http_fetch.time, "sleep", events.append):
            result = http_fetch.fetch_json("https://example.invalid")
        self.assertEqual(result, {"value": []})
        self.assertEqual(events, ["request", 6, "request"])

    def test_permanent_http_errors_stop_without_retry_or_sleep(self):
        for code in (400, 401, 403, 404, 410):
            with self.subTest(code=code):
                events = []
                err = _http_error(code)

                def request(*args, **kwargs):
                    events.append("request")
                    raise err

                with mock.patch.object(http_fetch.urllib.request, "urlopen", request), \
                        mock.patch.object(http_fetch.time, "sleep", events.append):
                    result = http_fetch.fetch_json("https://example.invalid")
                self.assertIsNone(result)
                self.assertEqual(events, ["request"])
                self.assertTrue(err.closed)

    def test_retryable_http_errors_retry_and_close_responses(self):
        for code in (408, 429, 500, 503):
            with self.subTest(code=code):
                events = []
                err = _http_error(code)
                responses = iter((err, io.BytesIO(b'{"ok":true}')))

                def request(*args, **kwargs):
                    events.append("request")
                    item = next(responses)
                    if isinstance(item, Exception):
                        raise item
                    return item

                with mock.patch.object(http_fetch.urllib.request, "urlopen", request), \
                        mock.patch.object(http_fetch.time, "sleep", events.append):
                    result = http_fetch.fetch_json("https://example.invalid")
                self.assertEqual(result, {"ok": True})
                self.assertEqual(events, ["request", 6, "request"])
                self.assertTrue(err.closed)

    def test_loopback_http_fail_fast_and_dropped_connection_retry(self):
        counts = {}
        stop = threading.Event()
        sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
        sock.listen(16)
        sock.settimeout(0.1)

        def serve():
            while not stop.is_set():
                try:
                    conn, _ = sock.accept()
                except TimeoutError:
                    continue
                except OSError:
                    break
                with conn:
                    conn.settimeout(1)
                    data = bytearray()
                    while b"\r\n\r\n" not in data and len(data) < 4096:
                        try:
                            chunk = conn.recv(4096 - len(data))
                        except TimeoutError:
                            break
                        if not chunk:
                            break
                        data.extend(chunk)
                    if b"\r\n\r\n" not in data:
                        continue
                    path = data.splitlines()[0].split()[1].decode("ascii")
                    counts[path] = counts.get(path, 0) + 1
                    if path == "/404":
                        conn.sendall(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n"
                            b"Connection: close\r\n\r\n{}"
                        )
                    elif path == "/drop" and counts[path] == 1:
                        conn.sendall(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n"
                            b"Connection: close\r\n\r\n{\"part\":"
                        )
                    else:
                        conn.sendall(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\n"
                            b"Connection: close\r\n\r\n{\"ok\":true}"
                        )

        thread = threading.Thread(target=serve, daemon=True)
        thread.start()
        try:
            base = f"http://127.0.0.1:{port}"
            self.assertIsNone(http_fetch.fetch_json(f"{base}/404", tries=3, delay=0.01))
            self.assertEqual(counts["/404"], 1)
            self.assertEqual(
                http_fetch.fetch_json(f"{base}/drop", tries=3, delay=0.01),
                {"ok": True},
            )
            self.assertEqual(counts["/drop"], 2)
        finally:
            stop.set()
            sock.close()
            thread.join(timeout=1.0)
