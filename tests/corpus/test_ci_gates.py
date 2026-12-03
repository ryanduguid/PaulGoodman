from __future__ import annotations

import re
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
    ("ci.yml", "tests-gates", ("codecov",)),
    ("codeql.yml", "codeql-gates", ()),
)


def workflow_text(filename: str) -> str:
    return (ROOT / ".github" / "workflows" / filename).read_text(encoding="utf-8").replace("\r\n", "\n")


def job_ids(text: str) -> list[str]:
    jobs = text.split("\njobs:\n", 1)[1]
    return re.findall(r"^  ([A-Za-z0-9_-]+):$", jobs, re.MULTILINE)


def gate_section(text: str, gate: str) -> str:
    return re.search(rf"^  {gate}:\n(?:(?:    .*)?\n)+", text, re.MULTILINE).group(0)


class ReleasePolicyGateTests(unittest.TestCase):
    def test_retired_python_gate_script_is_absent(self) -> None:
        self.assertFalse((ROOT / ".github" / "ci" / "check_gates.py").exists())

    def test_each_gate_needs_every_non_exempt_job(self) -> None:
        for filename, gate, exempt in GATES:
            with self.subTest(gate=gate):
                text = workflow_text(filename)
                match = re.search(rf"^  {gate}:\n(?:    #.*\n)*(?:.*\n)*?    needs: \[(.*)\]$", text, re.MULTILINE)
                self.assertIsNotNone(match)
                needs = {job.strip() for job in match.group(1).split(",")}
                self.assertEqual(needs, set(job_ids(text)) - {gate} - set(exempt))

    def test_each_gate_runs_the_pinned_binary_without_python(self) -> None:
        for filename, gate, exempt in GATES:
            with self.subTest(gate=gate):
                section = gate_section(workflow_text(filename), gate)
                self.assertIn("if: always()", section)
                self.assertNotIn("setup-python", section)
                self.assertIn(f'POLICY_VERSION: "{POLICY_VERSION}"', section)
                self.assertIn(f'POLICY_SHA256: "{POLICY_SHA256}"', section)
                self.assertIn("RESULTS: ${{ toJSON(needs) }}", section)
                exempt_flags = "".join(f" --exempt {name}" for name in exempt)
                invocation = (
                    f'"$RUNNER_TEMP/release-policy" check-gates .github/workflows/{filename} {gate}{exempt_flags}'
                )
                self.assertEqual(section.rstrip().splitlines()[-1].strip(), invocation)
                self.assertLess(section.index(ARCHIVE_URL), section.index("sha256sum --check"))
                self.assertLess(section.index("sha256sum --check"), section.index("tar -xzf"))
                self.assertLess(section.index("tar -xzf"), section.index(invocation))


if __name__ == "__main__":
    unittest.main()
