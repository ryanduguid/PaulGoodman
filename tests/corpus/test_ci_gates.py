from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
POLICY_VERSION = "0.7.0"
POLICY_SHA256 = "5f612b9631ad7a0950ef1785530a8e1d35d8bd158cba00ae23b75da9c62f83ca"
ARCHIVE_URL = (
    "https://github.com/ryanduguid/release-policy/releases/download/"
    "v${POLICY_VERSION}/release-policy-${POLICY_VERSION}-x86_64-unknown-linux-musl.tar.gz"
)
GATES = (
    ("ci.yml", "tests-gates", ("codecov",), True),
    ("codeql.yml", "codeql-gates", (), False),
)


def workflow_text(filename: str) -> str:
    return (ROOT / ".github" / "workflows" / filename).read_text(encoding="utf-8").replace("\r\n", "\n")


def job_ids(text: str) -> list[str]:
    jobs = text.split("\njobs:\n", 1)[1]
    return re.findall(r"^  ([A-Za-z0-9_-]+):$", jobs, re.MULTILINE)


def job_section(text: str, job: str) -> str:
    match = re.search(rf"^  {re.escape(job)}:\n(?:(?:    .*)?\n)+", text, re.MULTILINE)
    assert match is not None, f"missing job {job}"
    return match.group(0)


def inline_python_script(section: str, step_name: str) -> str:
    marker = f"      - name: {step_name}\n"
    body = section.split(marker, 1)[1]
    body = re.split(r"(?m)^      - ", body, maxsplit=1)[0]
    heredoc = body.split("python3 - <<'PY'\n", 1)[1]
    script = heredoc.split("\n          PY", 1)[0]
    return textwrap.dedent(script)


class ReleasePolicyGateTests(unittest.TestCase):
    def test_retired_python_gate_script_is_absent(self) -> None:
        self.assertFalse((ROOT / ".github" / "ci" / "check_gates.py").exists())

    def test_each_gate_needs_every_non_exempt_job(self) -> None:
        for filename, gate, exempt, _ in GATES:
            with self.subTest(gate=gate):
                text = workflow_text(filename)
                match = re.search(rf"^  {gate}:\n(?:    #.*\n)*(?:.*\n)*?    needs: \[(.*)\]$", text, re.MULTILINE)
                self.assertIsNotNone(match)
                needs = {job.strip() for job in match.group(1).split(",")}
                self.assertEqual(needs, set(job_ids(text)) - {gate} - set(exempt))

    def test_each_gate_runs_the_pinned_binary_without_python(self) -> None:
        for filename, gate, exempt, no_results in GATES:
            with self.subTest(gate=gate):
                section = job_section(workflow_text(filename), gate)
                self.assertIn("if: always()", section)
                self.assertNotIn("setup-python", section)
                self.assertIn(f'POLICY_VERSION: "{POLICY_VERSION}"', section)
                self.assertIn(f'POLICY_SHA256: "{POLICY_SHA256}"', section)
                self.assertIn("RESULTS: ${{ toJSON(needs) }}", section)
                exempt_flags = "".join(f" --exempt {name}" for name in exempt)
                no_results_flag = " --no-results" if no_results else ""
                invocation = (
                    f'"$RUNNER_TEMP/release-policy" check-gates .github/workflows/{filename} '
                    f"{gate}{exempt_flags}{no_results_flag}"
                )
                self.assertEqual(section.rstrip().splitlines()[-1].strip(), invocation)
                self.assertLess(section.index(ARCHIVE_URL), section.index("sha256sum --check"))
                self.assertLess(section.index("sha256sum --check"), section.index("tar -xzf"))
                self.assertLess(section.index("tar -xzf"), section.index(invocation))

    def test_release_targets_gates_fail_closed_on_changes(self) -> None:
        ci = workflow_text("ci.yml")
        section = job_section(ci, "release-targets")
        self.assertIn("    needs: [changes]\n", section)
        self.assertIn(
            "    if: ${{ !cancelled() && (github.event_name != 'pull_request' "
            "|| needs.changes.result != 'success' || needs.changes.outputs.rust != 'false') }}\n",
            section,
        )

    def test_python_tests_wait_only_for_linux_rust_whilst_windows_stays_required(self) -> None:
        ci = workflow_text("ci.yml")
        test_job = job_section(ci, "test")
        rust_linux = job_section(ci, "rust")
        rust_release_linux = job_section(ci, "rust-release-linux")
        rust_windows = job_section(ci, "rust-windows")
        self.assertIn("    needs: rust-release-linux\n", test_job)
        self.assertIn("    name: rust release binaries (ubuntu-latest)\n", rust_release_linux)
        self.assertIn("    runs-on: ubuntu-latest\n", rust_release_linux)
        self.assertNotIn("windows-latest", rust_release_linux)
        self.assertIn("    name: rust (ubuntu-latest)\n", rust_linux)
        self.assertIn("    runs-on: ubuntu-latest\n", rust_linux)
        self.assertNotIn("windows-latest", rust_linux)
        self.assertIn("    name: rust (windows-latest)\n", rust_windows)
        self.assertIn("    runs-on: windows-latest\n", rust_windows)


class ReleaseTargetsSelectionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        ci = workflow_text("ci.yml")
        cls.select_script = inline_python_script(
            job_section(ci, "changes"), "Select whether release-targets must run"
        )
        cls.gate_script = inline_python_script(
            job_section(ci, "tests-gates"),
            "Require every job to succeed or skip only when unselected",
        )

    def _git(self, repo: Path, *args: str) -> str:
        env = {
            key: os.environ[key]
            for key in ("PATH", "TEMP", "TMP", "SystemRoot")
            if key in os.environ
        }
        env.update(
            GIT_CONFIG_NOSYSTEM="1",
            GIT_CONFIG_GLOBAL=os.devnull,
            GIT_AUTHOR_NAME="Test",
            GIT_AUTHOR_EMAIL="test@example.invalid",
            GIT_COMMITTER_NAME="Test",
            GIT_COMMITTER_EMAIL="test@example.invalid",
        )
        completed = subprocess.run(
            ["git", *args],
            cwd=repo,
            env=env,
            check=True,
            capture_output=True,
            text=True,
            timeout=15,
        )
        return completed.stdout.strip()

    def _run_selector(self, repo: Path, **vars_: str) -> tuple[int, str, str]:
        output_file = repo / ".github-output"
        if output_file.exists():
            output_file.unlink()
        env = {
            key: os.environ[key]
            for key in ("PATH", "TEMP", "TMP", "SystemRoot")
            if key in os.environ
        }
        env["GITHUB_OUTPUT"] = str(output_file)
        env.update(vars_)
        completed = subprocess.run(
            [sys.executable, "-c", self.select_script],
            cwd=repo,
            env=env,
            capture_output=True,
            text=True,
            timeout=15,
        )
        output = output_file.read_text(encoding="utf-8").strip() if output_file.exists() else ""
        return completed.returncode, output, completed.stderr

    def _commit_files(self, repo: Path, files: dict[str, str | None], message: str) -> str:
        for rel, content in files.items():
            target = repo / rel
            if content is None:
                target.unlink()
            else:
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(content, encoding="utf-8")
        self._git(repo, "add", "-A")
        self._git(repo, "commit", "--quiet", "--allow-empty", "-m", message)
        return self._git(repo, "rev-parse", "HEAD")

    def test_selector_routes_rust_non_rust_renames_and_fail_closed_cases(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory) / "repo"
            repo.mkdir()
            self._git(repo, "init", "--quiet", "--initial-branch=main")
            base = self._commit_files(
                repo,
                {
                    "README.md": "hello\n",
                    "src/lib.rs": "pub fn x() {}\n",
                    "docs/note.md": "note\n",
                },
                "base",
            )

            non_rust_paths = (
                "README.md",
                "docs/architecture.md",
                "BUILD.md",
                "fadden/export_live_evidence_bundles.py",
                "fadden/capture_register.py",
                "tests/corpus/test_ci_gates.py",
                "tests/repository/test_repo_hygiene.py",
                "tests/conftest.py",
                ".github/workflows/release.yml",
                ".coderabbit.yaml",
            )
            for rel in non_rust_paths:
                with self.subTest(non_rust=rel):
                    self._git(repo, "checkout", "--quiet", "--force", base)
                    head = self._commit_files(repo, {rel: f"updated {rel}\n"}, f"touch {rel}")
                    code, out, err = self._run_selector(
                        repo, EVENT_NAME="pull_request", CI_BASE=base, CI_HEAD=head
                    )
                    self.assertEqual(code, 0, err)
                    self.assertEqual(out, "rust=false", f"{rel}: {err}")

            rust_paths = (
                "Cargo.toml",
                "Cargo.lock",
                "rust-toolchain.toml",
                "build.rs",
                "VERSION",
                "pyproject.toml",
                ".cargo/config.toml",
                "src/main.rs",
                "tests/fadden_cli.rs",
                "tests/fixtures/sample.xml",
                "tests/corpus/fixtures/manifest-md.json",
                "samples/search-demo/draft.md",
                "fadden/manifest_md.json",
                "fadden/check_current.py",
                "fadden/corpus_paths.py",
                "fadden/http_fetch.py",
                "fuzz/seeds/json_decode/case",
                "fuzz/corpus/empty",
                "docs/manifest-md.schema.json",
                ".github/workflows/ci.yml",
            )
            for rel in rust_paths:
                with self.subTest(rust=rel):
                    self._git(repo, "checkout", "--quiet", "--force", base)
                    head = self._commit_files(repo, {rel: f"updated {rel}\n"}, f"touch {rel}")
                    code, out, err = self._run_selector(
                        repo, EVENT_NAME="pull_request", CI_BASE=base, CI_HEAD=head
                    )
                    self.assertEqual(code, 0, err)
                    self.assertEqual(out, "rust=true", f"{rel}: {err}")

            # Moving a file out of src/ into docs/ must still select rust=true (--no-renames).
            self._git(repo, "checkout", "--quiet", "--force", base)
            moved = self._commit_files(
                repo, {"src/lib.rs": None, "docs/moved.txt": "pub fn x() {}\n"}, "move"
            )
            code, out, err = self._run_selector(
                repo, EVENT_NAME="pull_request", CI_BASE=base, CI_HEAD=moved
            )
            self.assertEqual((code, out), (0, "rust=true"), err)

            # Non-PR events always select rust=true, even on a non-Rust diff.
            self._git(repo, "checkout", "--quiet", "--force", base)
            docs_head = self._commit_files(repo, {"docs/note.md": "changed\n"}, "docs")
            for event in ("push", "workflow_dispatch", ""):
                with self.subTest(event=event):
                    code, out, err = self._run_selector(
                        repo, EVENT_NAME=event, CI_BASE=base, CI_HEAD=docs_head
                    )
                    self.assertEqual((code, out), (0, "rust=true"), err)

            # Fail-closed on missing base, unknown base, bad head, flag-like ref, or empty diff.
            for label, vars_ in (
                ("missing base", {"EVENT_NAME": "pull_request", "CI_BASE": "", "CI_HEAD": docs_head}),
                ("unknown base", {"EVENT_NAME": "pull_request", "CI_BASE": "0" * 40, "CI_HEAD": docs_head}),
                ("dash base", {"EVENT_NAME": "pull_request", "CI_BASE": "--all", "CI_HEAD": docs_head}),
                ("bad head", {"EVENT_NAME": "pull_request", "CI_BASE": base, "CI_HEAD": "no-such-ref"}),
                ("empty diff", {"EVENT_NAME": "pull_request", "CI_BASE": base, "CI_HEAD": base}),
            ):
                with self.subTest(fail_closed=label):
                    code, out, err = self._run_selector(repo, **vars_)
                    self.assertEqual((code, out), (0, "rust=true"), err)

    def test_tests_gates_allows_skipped_release_targets_only_on_non_rust_prs(self) -> None:
        base_results = {
            "changes": {"result": "success"},
            "test": {"result": "success"},
            "coverage-merged": {"result": "success"},
            "package": {"result": "success"},
            "lint": {"result": "success"},
            "rust": {"result": "success"},
            "release-targets": {"result": "success"},
            "rust-coverage": {"result": "success"},
        }
        cases = (
            ("all success on push", "push", "true", {}, 0),
            ("all success on pr", "pull_request", "true", {}, 0),
            ("skipped release-targets on non-rust pr", "pull_request", "false", {"release-targets": {"result": "skipped"}}, 0),
            ("skipped release-targets on push refused", "push", "false", {"release-targets": {"result": "skipped"}}, 1),
            ("skipped release-targets when rust=true refused", "pull_request", "true", {"release-targets": {"result": "skipped"}}, 1),
            ("skipped release-targets when rust empty refused", "pull_request", "", {"release-targets": {"result": "skipped"}}, 1),
            (
                "skipped release-targets when changes failed refused",
                "pull_request",
                "false",
                {"changes": {"result": "failure"}, "release-targets": {"result": "skipped"}},
                1,
            ),
            ("failed release-targets refused even when rust=false", "pull_request", "false", {"release-targets": {"result": "failure"}}, 1),
            ("cancelled release-targets refused", "pull_request", "false", {"release-targets": {"result": "cancelled"}}, 1),
            ("skipped rust job refused even when rust=false", "pull_request", "false", {"rust": {"result": "skipped"}}, 1),
            ("skipped rust-coverage refused even when rust=false", "pull_request", "false", {"rust-coverage": {"result": "skipped"}}, 1),
            ("skipped lint refused even when rust=false", "pull_request", "false", {"lint": {"result": "skipped"}}, 1),
        )
        for label, event, rust_changed, overrides, expected in cases:
            with self.subTest(case=label):
                results = base_results | overrides
                completed = subprocess.run(
                    [sys.executable, "-c", self.gate_script],
                    env={
                        "RESULTS": json.dumps(results),
                        "EVENT_NAME": event,
                        "RUST_CHANGED": rust_changed,
                    },
                    capture_output=True,
                    text=True,
                    timeout=15,
                )
                self.assertEqual(completed.returncode, expected, completed.stderr)

        empty = subprocess.run(
            [sys.executable, "-c", self.gate_script],
            env={"RESULTS": "{}", "EVENT_NAME": "pull_request", "RUST_CHANGED": "false"},
            capture_output=True,
            text=True,
            timeout=15,
        )
        self.assertEqual(empty.returncode, 1)

    def test_rust_coverage_job_enforces_line_floor(self) -> None:
        section = job_section(workflow_text("ci.yml"), "rust-coverage")
        self.assertIn(
            "cargo llvm-cov report --summary-only --fail-under-lines 98",
            section,
        )

    def test_slurped_gh_output_is_filtered_by_jq_itself(self) -> None:
        # gh refuses `--slurp` with its own `--jq`, so the command never runs.
        for path in sorted((ROOT / ".github" / "workflows").glob("*.yml")):
            for command in workflow_text(path.name).replace("\\\n", " ").splitlines():
                if "--slurp" in command:
                    with self.subTest(workflow=path.name):
                        self.assertNotIn("--jq", command)


if __name__ == "__main__":
    unittest.main()
