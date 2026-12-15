# Copyright 2026 Ryan Duguid
# SPDX-License-Identifier: Apache-2.0

"""Pure stdin-to-stdout diagnostic projector for failed Stage 3A captures.

Used only when the capture/export step of publish-live-evidence.yml fails.
Performs zero filesystem I/O: reads bounded bytes from stdin and emits a
strictly allowlisted JSON projection (or Markdown summary with --summary) to
stdout. Never emits raw HTTP bodies, headers, URLs, credentials, local runner
paths or unbounded error text. Preserves exact UTC ISO 8601 strings verbatim.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from typing import Any

DIAGNOSTIC_SCHEMA = "au-tax-stage3a-failure-diagnostics.v1"
MAX_OBSERVATION_BYTES = 16 * 1024 * 1024
MAX_NON_OK_ITEMS = 1000

REGISTER_ID_RE = re.compile(r"^[A-Z][0-9]{4}[A-Z][0-9]{5}\Z")
UTC_TIMESTAMP_RE = re.compile(
    r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]{1,6})?Z\Z"
)

OBSERVATION_SCHEMAS = frozenset({"au-tax-register-observation.v4"})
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
INPUT_STATE_STATUS = {
    "missing": "missing_observation",
    "unreadable": "unreadable_observation",
    "non-regular": "unreadable_observation",
    "oversized": "observation_too_large",
}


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
        "schema_version": _allow_str(document.get("schema_version"), OBSERVATION_SCHEMAS),
        "observed_at": _match_str(document.get("observed_at"), UTC_TIMESTAMP_RE),
        "complete": complete,
        "run_status": _allow_str(document.get("run_status"), RUN_STATUSES),
        "observation_count": len(items),
        "state_counts": dict(sorted(counts.items())),
        "non_ok_total": non_ok_total,
        "non_ok_truncated": non_ok_total > len(non_ok_items),
        "non_ok_items": non_ok_items,
    }


def project_observation_bytes(
    raw: bytes,
    *,
    max_bytes: int = MAX_OBSERVATION_BYTES,
    max_items: int = MAX_NON_OK_ITEMS,
) -> dict[str, Any]:
    """Decode bounded UTF-8 JSON bytes and return their sanitised projection."""
    if len(raw) > max_bytes:
        return _empty_projection("observation_too_large")
    try:
        document = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, ValueError, RecursionError):
        return _empty_projection("malformed_json")
    return project_observation_document(document, max_items=max_items)


def _load_projection_for_summary(
    raw: bytes,
    *,
    max_bytes: int = MAX_OBSERVATION_BYTES,
) -> dict[str, Any]:
    if len(raw) > max_bytes:
        return _empty_projection("observation_too_large")
    try:
        document = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, ValueError, RecursionError):
        return _empty_projection("malformed_json")
    if not isinstance(document, dict) or document.get("diagnostic_schema") != DIAGNOSTIC_SCHEMA:
        return _empty_projection("invalid_schema")
    return document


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
        description="Project bounded sanitised Stage 3A failure diagnostics from stdin to stdout."
    )
    parser.add_argument(
        "--summary",
        action="store_true",
        help="Read projected diagnostic JSON from stdin and print Markdown summary.",
    )
    parser.add_argument(
        "--input-state",
        choices=sorted(INPUT_STATE_STATUS),
        default=None,
        help="Emit a bounded projection for a pre-classified input state without reading stdin.",
    )
    args = parser.parse_args(argv)

    if args.summary:
        raw = sys.stdin.buffer.read(MAX_OBSERVATION_BYTES + 1)
        sys.stdout.write(format_summary(_load_projection_for_summary(raw)))
        return 0

    if args.input_state is not None:
        projection = _empty_projection(INPUT_STATE_STATUS[args.input_state])
    else:
        raw = sys.stdin.buffer.read(MAX_OBSERVATION_BYTES + 1)
        projection = project_observation_bytes(raw)

    sys.stdout.write(json.dumps(projection, indent=2, sort_keys=False) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
