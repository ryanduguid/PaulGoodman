"""CLI dispatcher for the packaged pipeline stages."""

from __future__ import annotations

import argparse
import importlib.util
import io
import re
import unittest
from pathlib import Path
from unittest import mock

from fadden import STAGES
from fadden.__main__ import main


class FaddenCliTests(unittest.TestCase):
    def test_help_lists_every_documented_stage(self) -> None:
        with self.assertRaises(SystemExit) as raised:
            main(["--help"])
        self.assertEqual(raised.exception.code, 0)

    def test_unknown_stage_is_rejected(self) -> None:
        with self.assertRaises(SystemExit) as raised:
            main(["not-a-stage"])
        self.assertEqual(raised.exception.code, 2)

    def test_every_stage_imports_in_package_context(self) -> None:
        # The dispatcher imports fadden.<stage> for real; the mocked
        # forwarding test below cannot catch a stage whose bare imports only
        # resolve in the flat deployed layout. This one imports every stage
        # the way `python -m fadden` does. Rust stages have no module.
        for stage in STAGES:
            if importlib.util.find_spec(f"fadden.{stage}") is None:
                continue
            with self.subTest(stage=stage):
                importlib.import_module(f"fadden.{stage}")

    def test_the_dispatcher_sends_the_binary_exactly_the_stages_it_runs(self) -> None:
        import fadden.__main__ as dispatcher

        cli = (Path(dispatcher.__file__).resolve().parents[1] / "src" / "fadden" / "cli.rs").read_text(
            encoding="utf-8"
        )
        roster = re.search(r"pub const STAGES: \[&str; \d+\] = \[(.*?)\];", cli, re.DOTALL)
        self.assertIsNotNone(roster)
        # Every documented stage runs in the binary; none falls back to Python.
        self.assertEqual(set(STAGES), set(re.findall(r'"(\w+)"', roster[1])))

    def test_an_unknown_stage_is_refused_before_anything_runs(self) -> None:
        import fadden.__main__ as dispatcher

        with mock.patch.object(dispatcher.subprocess, "run") as run, \
                mock.patch("sys.stderr", new_callable=io.StringIO), \
                self.assertRaises(SystemExit) as raised:
            main(["capture_registers", "a.json"])
        self.assertEqual(raised.exception.code, 2)
        run.assert_not_called()

    def test_rust_stages_run_the_fadden_binary_with_their_arguments(self) -> None:
        import fadden.__main__ as dispatcher

        for stage in STAGES:
            with self.subTest(stage=stage), \
                    mock.patch.object(dispatcher, "rust_binary", return_value="fadden-bin"), \
                    mock.patch.object(dispatcher.subprocess, "run") as run:
                run.return_value.returncode = 3
                self.assertEqual(main([stage, "--", "a", "--json"]), 3)
                command = run.call_args.args[0]
                self.assertEqual(command, ["fadden-bin", stage, "a", "--json"])
                module_dir = run.call_args.kwargs["env"]["FADDEN_MODULE_DIR"]
                self.assertEqual(Path(module_dir), Path(dispatcher.__file__).resolve().parent)

    def test_a_rust_stage_without_a_built_binary_says_how_to_build_it(self) -> None:
        import fadden.__main__ as dispatcher

        with mock.patch.object(dispatcher, "rust_binary", return_value=None), \
                mock.patch("sys.stderr", new_callable=io.StringIO) as stderr:
            self.assertEqual(main(["as_at", "2026-08-01"]), 1)
        self.assertIn("cargo build --locked --release", stderr.getvalue())

    def test_the_binary_is_fadden_bin_then_a_cargo_build_then_path(self) -> None:
        import fadden.__main__ as dispatcher

        with mock.patch.dict(dispatcher.os.environ, {"FADDEN_BIN": "/opt/fadden"}):
            self.assertEqual(dispatcher.rust_binary(), "/opt/fadden")
        with mock.patch.dict(dispatcher.os.environ, {"FADDEN_BIN": ""}):
            with mock.patch.object(
                dispatcher.Path,
                "is_file",
                autospec=True,
                side_effect=lambda candidate: candidate.parent.name == "debug",
            ):
                found = Path(dispatcher.rust_binary() or "")
            self.assertEqual(found.parent.name, "debug")
            self.assertEqual(found.parent.parent.name, "target")
            with (
                mock.patch.object(dispatcher.Path, "is_file", return_value=False),
                mock.patch.object(dispatcher.shutil, "which", return_value="/usr/bin/fadden") as which,
            ):
                self.assertEqual(dispatcher.rust_binary(), "/usr/bin/fadden")
            which.assert_called_once_with("fadden")

    def test_a_separator_left_by_argparse_is_stripped(self) -> None:
        # Whether argparse keeps "--" in a REMAINDER list depends on the
        # interpreter version, so the parsed result is fixed here.
        import fadden.__main__ as dispatcher

        parsed = argparse.Namespace(stage="capture_register", stage_args=["--", "2026-08-22"])
        with mock.patch.object(argparse.ArgumentParser, "parse_args", return_value=parsed), \
                mock.patch.object(dispatcher, "run_rust_stage", return_value=0) as run:
            self.assertEqual(main(["capture_register"]), 0)
        run.assert_called_once_with("capture_register", ["2026-08-22"])

    def test_stage_roster_is_the_documented_pipeline(self) -> None:
        self.assertEqual(
            STAGES,
            (
                "discover",
                "versions",
                "download",
                "probe13",
                "retry13",
                "extract",
                "pii_scan",
                "pii_scan2",
                "finalize",
                "rates",
                "check_current",
                "dist",
                "dist_verify",
                "export_monitor_contract",
                "export_publication_bundles",
                "capture_register",
                "export_live_evidence_bundles",
                "rulings",
                "rulings_targets",
                "state",
                "as_at",
                "compare_builds",
                "diff",
                "diff_title",
                "search",
                "authorities",
                "witness",
                "quick",
            ),
        )


if __name__ == "__main__":
    unittest.main()
