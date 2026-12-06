# Copyright 2026 Ryan Duguid
# SPDX-License-Identifier: Apache-2.0

"""Live parity: the Python capture, export and staleness stages against the Rust binary.

``tests/fadden_golden.rs`` holds the binary to Python's output as it was when
the binary was written. This runs today's Python stages, the binary and the
binary through ``python -m fadden`` side by side over the same golden case
inputs and requires the same exit statuses, the same output and the same file
bytes, so neither twin can drift whilst both remain. ``FADDEN_PARITY_BIN`` names a build
with the ``fake-http`` feature; without it the test is skipped, unless
``FADDEN_PARITY_REQUIRED`` is set (as CI does), when a missing binary fails.
Each family reports how many of its cases ran, and all of them must.
The rust CI job runs it on Linux and Windows only (not macOS); the export
cases succeed, rather than refuse, on Windows alone.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MODULE = REPO / "fadden"
RUNNER = Path(__file__).resolve().with_name("parity_stage.py")
BINARY = os.environ.get("FADDEN_PARITY_BIN")
REQUIRED = bool(os.environ.get("FADDEN_PARITY_REQUIRED"))
FAMILIES = ("capture_register", "check_current", "export_live_evidence_bundles")
# Generated staging, backup and temporary names differ run to run.
MANAGED = re.compile(r"\.(stage|backup|live-evidence|register-capture)-[0-9a-f]{32}")
TEMPORARY = re.compile(r"\.[0-9a-f]{32}\.tmp")


def _forms(path: Path) -> list[str]:
    """``str(path)`` as stage output may spell it, longest first."""
    texts = {str(path), str(path.resolve())}
    forms = {f for t in texts for f in (t, t.replace("\\", "/"), t.replace("\\", "\\\\"))}
    return sorted(forms, key=len, reverse=True)


def _normalise(data: bytes, work: Path) -> str:
    """Paths and generated names only: file line endings must match too."""
    text = data.decode("utf-8", "backslashreplace")
    for form in _forms(work):
        text = text.replace(form, "ROOT")
    return TEMPORARY.sub(".HEX.tmp", MANAGED.sub(r".\1-HEX", text))


def _last_traceback_line(text: str) -> str:
    """The binary prints only the last line of a Python traceback."""
    if text.startswith("Traceback (most recent call last):"):
        return text.rstrip("\n").splitlines()[-1] + "\n"
    return text


def _tree(work: Path) -> dict[str, str | None]:
    found: dict[str, str | None] = {}
    for path in sorted(work.rglob("*")):
        rel = path.relative_to(work).as_posix()
        if rel.startswith("proj/fadden") or "__pycache__" in rel:
            continue
        key = TEMPORARY.sub(".HEX.tmp", MANAGED.sub(r".\1-HEX", rel))
        found[key] = None if path.is_dir() else _normalise(path.read_bytes(), work)
    return found


def _prepare(work: Path, case: dict) -> Path:
    """Write the case's files; return the module directory the stage reads."""
    work.mkdir(parents=True)
    module = MODULE
    project = case["input"].get("project")
    # An empty list is a copied package with no checkout markers: an installed one.
    if project is not None:
        module = work / "proj" / "fadden"
        shutil.copytree(MODULE, module, ignore=shutil.ignore_patterns("__pycache__"))
        for name in project:
            (work / "proj" / name).write_text("x\n", encoding="utf-8")
    for name, value in case["input"]["files"]:
        target = work / name
        if value is None:
            target.mkdir(parents=True, exist_ok=True)
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        data = value["t"].encode("utf-8") if "t" in value else bytes.fromhex(value["x"])
        target.write_bytes(data)
    return module


def _run(command: list[str], work: Path, env: dict[str, str]) -> list[tuple[int, str, str]]:
    result = subprocess.run(command, cwd=work, env=env, capture_output=True, check=False)
    # Python's console streams translate newlines on Windows; the binary's do not.
    stdout, stderr = (
        _normalise(stream, work).replace("\r\n", "\n") for stream in (result.stdout, result.stderr)
    )
    return [(result.returncode, stdout, _last_traceback_line(stderr))]


def _environment(work: Path, case: dict) -> dict[str, str]:
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in {"COLUMNS", "LINES", "FORCE_COLOR", "NO_COLOR"}
    }
    if any(name == "script.json" for name, _ in case["input"]["files"]):
        env["FADDEN_FAKE_HTTP"] = str(work / "script.json")
        env["FADDEN_FAKE_HTTP_LOG"] = str(work / "http.log")
    return env


def run_case(family: str, case: dict, root: Path) -> list[tuple[list, dict]]:
    """Run one case through Python, the binary and ``python -m fadden``, each in its own directory."""
    steps = case["input"].get("steps") or [case["input"]["argv"]]
    outcomes = []
    for side in ("python", "rust", "dispatcher"):
        work = root / side / "work"
        module = _prepare(work, case)
        env = _environment(work, case)
        results = []
        for argv in steps:
            if side == "python":
                env["PYTHONPATH"] = str(module.parent)
                command = [sys.executable, str(RUNNER), family, *argv]
            elif side == "rust":
                env["FADDEN_MODULE_DIR"] = str(module)
                command = [str(Path(BINARY).resolve()), family, *argv]
            else:
                # The publication route: the dispatcher picks the binary from
                # FADDEN_BIN and sets FADDEN_MODULE_DIR to the imported package.
                env["PYTHONPATH"] = str(module.parent)
                env["FADDEN_BIN"] = str(Path(BINARY).resolve())
                command = [sys.executable, "-m", "fadden", family, "--", *argv]
            results += _run(command, work, env)
        outcomes.append((results, _tree(work)))
    return outcomes


class RustParityTests(unittest.TestCase):
    def setUp(self) -> None:
        if REQUIRED:
            self.assertTrue(
                BINARY and shutil.which(BINARY),
                f"FADDEN_PARITY_BIN does not name a built binary: {BINARY!r}",
            )
        elif not BINARY:
            self.skipTest("FADDEN_PARITY_BIN names no fake-http build of the binary")

    def test_python_and_rust_stages_agree_on_every_golden_case(self) -> None:
        for family in FAMILIES:
            cases = json.loads(
                (REPO / "tests" / "golden" / f"{family}.cases.json").read_text(encoding="utf-8")
            )
            self.assertTrue(cases, f"{family} has no golden cases")
            ran = 0
            for case in cases:
                with (
                    self.subTest(family=family, case=case["index"]),
                    tempfile.TemporaryDirectory() as temporary,
                ):
                    (python_steps, python_tree), *binary_routes = run_case(
                        family, case, Path(temporary)
                    )
                    ran += 1
                    for route, (steps, tree) in zip(("binary", "dispatcher"), binary_routes):
                        self.assertEqual(python_steps, steps, route)
                        self.assertEqual(python_tree, tree, route)
            # CI greps this line, so a stage that ran no cases fails the job.
            sys.stderr.write(f"\nparity {family}: {ran} of {len(cases)} cases ran\n")
            self.assertEqual(ran, len(cases))


if __name__ == "__main__":
    unittest.main()
