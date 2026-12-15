# Copyright 2026 Ryan Duguid
# SPDX-License-Identifier: Apache-2.0

"""Project a bounded, sanitised diagnostic summary from a Stage 3A observation.

Used only when the capture/export step of publish-live-evidence.yml fails.
Never emits raw HTTP bodies, headers, URLs, credentials, local runner paths or
unbounded error text. Preserves exact UTC ISO 8601 strings verbatim.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import stat
import sys
from pathlib import Path
from typing import Any

DIAGNOSTIC_SCHEMA = "au-tax-stage3a-failure-diagnostics.v1"
MAX_OBSERVATION_BYTES = 16 * 1024 * 1024
MAX_NON_OK_ITEMS = 1000

SCHEMA_VERSION_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}\Z")
REGISTER_ID_RE = re.compile(r"^[A-Z][0-9]{4}[A-Z][0-9]{5}\Z")
UTC_TIMESTAMP_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,6})?Z\Z")

RUN_STATUSES = frozenset({"VERIFIED", "BLOCKED"})
OBSERVATION_STATES = frozenset(
    {
        "UNCHANGED",
        "SUPERSEDED",
        "CURRENT_NO_PUBLISHED_COMPILATION",
        "NO_LONGER_IN_FORCE",
        "LOOKUP_FAILED",
    }
)
OK_STATES = frozenset({"UNCHANGED", "SUPERSEDED"})
FAILURE_CATEGORIES = frozenset(
    {
        "TRANSPORT_ERROR",
        "HTTP_STATUS",
        "RESPONSE_TOO_LARGE",
        "UNSUPPORTED_MEDIA_TYPE",
        "INVALID_JSON",
        "INVALID_ODATA_SHAPE",
        "IDENTITY_MISMATCH",
        "INCONSISTENT_CHRONOLOGY",
        "INVALID_EXCHANGE",
        "NO_VERSION_EVIDENCE",
    }
)


def _match_str(value: Any, pattern: re.Pattern[str]) -> str | None:
    if isinstance(value, str) and pattern.match(value):
        return value
    return None


def _allow_str(value: Any, allowed: frozenset[str], default: str | None = None) -> str | None:
    if isinstance(value, str) and value in allowed:
        return value
    return default


def _empty_projection(projection_status: str) -> dict[str, Any]:
    return {
        "diagnostic_schema": DIAGNOSTIC_SCHEMA,
        "projection_status": projection_status,
        "schema_version": None,
        "observed_at": None,
        "complete": None,
        "run_status": None,
        "observation_count": 0,
        "state_counts": {},
        "non_ok_total": 0,
        "non_ok_truncated": False,
        "non_ok_items": [],
    }


def _read_bounded_observation(path: Path, max_bytes: int) -> tuple[str | None, bytes | None]:
    try:
        info = os.lstat(path)
    except FileNotFoundError:
        return "missing_observation", None
    except OSError:
        return "unreadable_observation", None

    if not stat.S_ISREG(info.st_mode) or getattr(info, "st_reparse_tag", 0) != 0:
        return "unreadable_observation", None
    if info.st_size > max_bytes:
        return "observation_too_large", None

    try:
        with path.open("rb") as handle:
            raw = handle.read(max_bytes + 1)
    except OSError:
        return "unreadable_observation", None

    if len(raw) > max_bytes:
        return "observation_too_large", None
    return None, raw


def _project_item(item: Any) -> tuple[str, dict[str, str | None] | None]:
    if not isinstance(item, dict):
        return "UNKNOWN", {
            "register_id": None,
            "state": "UNKNOWN",
            "error_category": None,
            "checked_at": None,
        }

    state = _allow_str(item.get("state"), OBSERVATION_STATES, "UNKNOWN") or "UNKNOWN"
    if state in OK_STATES:
        return state, None

    return state, {
        "register_id": _match_str(item.get("register_id"), REGISTER_ID_RE),
        "state": state,
        "error_category": _allow_str(item.get("error_category"), FAILURE_CATEGORIES),
        "checked_at": _match_str(item.get("checked_at"), UTC_TIMESTAMP_RE),
    }


def project_observation_document(
    document: Any,
    *,
    max_items: int = MAX_NON_OK_ITEMS,
) -> dict[str, Any]:
    """Project a parsed JSON object into the bounded sanitised diagnostic schema."""
    if not isinstance(document, dict):
        return _empty_projection("invalid_schema")

    raw_complete = document.get("complete")
    complete = raw_complete if isinstance(raw_complete, bool) else None
    raw_items = document.get("observations")
    items = raw_items if isinstance(raw_items, list) else []

    counts: dict[str, int] = {}
    non_ok_items: list[dict[str, str | None]] = []
    non_ok_total = 0

    for item in items:
        state, projected = _project_item(item)
        counts[state] = counts.get(state, 0) + 1
        if projected is not None:
            non_ok_total += 1
            if len(non_ok_items) < max_items:
                non_ok_items.append(projected)

    return {
        "diagnostic_schema": DIAGNOSTIC_SCHEMA,
        "projection_status": "projected",
        "schema_version": _match_str(document.get("schema_version"), SCHEMA_VERSION_RE),
        "observed_at": _match_str(document.get("observed_at"), UTC_TIMESTAMP_RE),
        "complete": complete,
        "run_status": _allow_str(document.get("run_status"), RUN_STATUSES),
        "observation_count": len(items),
        "state_counts": dict(sorted(counts.items())),
        "non_ok_total": non_ok_total,
        "non_ok_truncated": non_ok_total > len(non_ok_items),
        "non_ok_items": non_ok_items,
    }


def project_observation_file(
    path: Path,
    *,
    max_bytes: int = MAX_OBSERVATION_BYTES,
    max_items: int = MAX_NON_OK_ITEMS,
) -> dict[str, Any]:
    """Read a Stage 3A observation file safely and return its sanitised projection."""
    error_status, raw = _read_bounded_observation(path, max_bytes)
    if error_status is not None or raw is None:
        return _empty_projection(error_status or "unreadable_observation")

    try:
        document = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, ValueError, RecursionError):
        return _empty_projection("malformed_json")

    return project_observation_document(document, max_items=max_items)


def format_summary(projection: dict[str, Any]) -> str:
    """Format a compact Markdown summary containing only sanitised fields."""
    lines = [
        "### Stage 3A failure diagnostics",
        "",
        f"- Projection status: `{projection['projection_status']}`",
        f"- Schema version: `{projection['schema_version']}`",
        f"- Observed at: `{projection['observed_at']}`",
        f"- Complete: `{projection['complete']}`",
        f"- Run status: `{projection['run_status']}`",
        f"- Observations: `{projection['observation_count']}`",
    ]
    state_counts = projection["state_counts"]
    if state_counts:
        counts_text = ", ".join(f"{state}={count}" for state, count in state_counts.items())
        lines.append(f"- State counts: {counts_text}")

    non_ok = projection["non_ok_items"]
    if non_ok:
        lines.extend(
            [
                "",
                "| Register ID | State | Error category | Checked at |",
                "| --- | --- | --- | --- |",
            ]
        )
        for item in non_ok[:50]:
            rid = item["register_id"] or "-"
            state = item["state"] or "UNKNOWN"
            category = item["error_category"] or "-"
            checked = item["checked_at"] or "-"
            lines.append(f"| `{rid}` | `{state}` | `{category}` | `{checked}` |")
        if len(non_ok) > 50 or projection["non_ok_truncated"]:
            shown = min(len(non_ok), 50)
            lines.append(
                f"\nShowing {shown} of {projection['non_ok_total']} non-OK observations; "
                "see the uploaded diagnostic JSON artefact for the bounded list."
            )
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Emit bounded sanitised diagnostics from a failed Stage 3A capture."
    )
    parser.add_argument("--observation", required=True, help="Path to register-observation.json")
    parser.add_argument("--out", required=True, help="Output path for sanitised diagnostic JSON")
    parser.add_argument(
        "--summary",
        default="",
        help="Optional path to append a Markdown summary (e.g. GITHUB_STEP_SUMMARY)",
    )
    args = parser.parse_args(argv)

    projection = project_observation_file(Path(args.observation))
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(
        json.dumps(projection, indent=2, sort_keys=False) + "\n",
        encoding="utf-8",
    )

    summary = format_summary(projection)
    sys.stdout.write(summary)
    if args.summary:
        with Path(args.summary).open("a", encoding="utf-8") as handle:
            handle.write(summary)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
