# Copyright 2026 Ryan Duguid
# SPDX-License-Identifier: Apache-2.0

"""CI gate for the Python-against-binary parity check.

Runs ``test_rust_parity`` with ``FADDEN_PARITY_REQUIRED`` set, so a missing binary
fails instead of skipping, then checks the output rather than the exit status
alone: each stage must report every one of its cases run (and at least 1), and
the run must end ``OK`` with nothing skipped. Usage: ``parity_gate.py <binary>``.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

STAGES = ("capture_register", "check_current", "export_live_evidence_bundles")


def problems(output: str) -> list[str]:
    """What the unittest output says went wrong, empty when the gate holds."""
    found = []
    for stage in STAGES:
        match = re.search(rf"^parity {stage}: (\d+) of (\d+) cases ran$", output, re.MULTILINE)
        if match is None:
            found.append(f"{stage}: no case count reported")
        elif int(match[1]) == 0 or match[1] != match[2]:
            found.append(f"{stage}: {match[1]} of {match[2]} cases ran")
    if not re.search(r"^OK$", output, re.MULTILINE):
        found.append("the run did not end with a plain OK (a skip or failure)")
    return found


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        sys.stderr.write("usage: parity_gate.py <fake-http fadden binary>\n")
        return 2
    env = {**os.environ, "FADDEN_PARITY_REQUIRED": "1", "FADDEN_PARITY_BIN": argv[1]}
    result = subprocess.run(
        [sys.executable, "-m", "unittest", "-v", "tests.corpus.test_rust_parity"],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    found = problems(result.stderr + result.stdout)
    for line in found:
        sys.stderr.write(f"parity gate: {line}\n")
    return result.returncode or (1 if found else 0)


if __name__ == "__main__":
    sys.exit(main(sys.argv))
