# Copyright 2026 Ryan Duguid
# SPDX-License-Identifier: Apache-2.0

"""Run the Python ``check_current`` as the binary's fake-http build runs.

``python parity_stage.py <stage> <argv...>``. With ``FADDEN_FAKE_HTTP`` naming
a script (the format ``src/fadden/http.rs`` documents), every Register request
is answered from it, and each request and wait is logged to
``FADDEN_FAKE_HTTP_LOG``.
"""

from __future__ import annotations

import email.message
import http.client
import io
import json
import os
import sys
import time
import urllib.error
import urllib.request
from typing import Any


class _Response:
    def __init__(self, item: dict[str, Any], headers: email.message.Message) -> None:
        self.status = item.get("status", 200)
        self.headers = headers
        self._item = item

    def __enter__(self) -> _Response:
        return self

    def __exit__(self, *_: object) -> None:
        return None

    def read(self, limit: int | None = None) -> bytes:
        if self._item.get("read_error"):
            raise http.client.IncompleteRead(b"")
        return self._item.get("body", "").encode("latin-1")[:limit]


class _Script:
    def __init__(self, path: str, log: str | None) -> None:
        with open(path, encoding="utf-8") as handle:
            script = json.load(handle)
        self._responses = iter(script.get("responses", []))
        self._log_path = log

    def log(self, line: str) -> None:
        if self._log_path:
            with open(self._log_path, "a", encoding="utf-8", newline="\n") as handle:
                handle.write(line + "\n")

    # ``urlopen`` passes the data and timeout positionally.
    def open(
        self, request: urllib.request.Request, data: object = None, timeout: float | None = None
    ) -> _Response:
        url = request.full_url
        self.log(f"GET {url}")
        item = next(self._responses, None)
        if item is None:
            raise urllib.error.URLError("script exhausted")
        if "error" in item:
            raise urllib.error.URLError(item["error"])
        headers = email.message.Message()
        for name, value in item.get("headers", []):
            headers[name] = value
        status = item.get("status", 200)
        if not 200 <= status < 300:
            raise urllib.error.HTTPError(url, status, "scripted", headers, io.BytesIO())
        return _Response(item, headers)


def main(stage: str, argv: list[str]) -> int:
    from fadden import check_current

    path = os.environ.get("FADDEN_FAKE_HTTP")
    if path:
        script = _Script(path, os.environ.get("FADDEN_FAKE_HTTP_LOG"))
        urllib.request.build_opener = lambda *_: script  # type: ignore[assignment]
        time.sleep = lambda seconds: script.log(f"sleep {seconds!r}")
    # A script run: it reads sys.argv and returns None.
    sys.argv = [stage, *argv]
    return check_current.main() or 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1], sys.argv[2:]))
