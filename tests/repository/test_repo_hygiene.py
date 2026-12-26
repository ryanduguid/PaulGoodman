# Copyright 2026 Ryan Duguid
# SPDX-License-Identifier: Apache-2.0

"""Guards for repository facts that are otherwise only true by habit.

Each assertion here fails when the exact line it names is removed, so a
packaging, documentation or CI regression cannot land with a green run.
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

BLOCKED_CHANGE_KINDS = (
    "INCOMPLETE_SCOPE",
    "MISSING_OBSERVATION",
    "LOOKUP_FAILED",
    "CURRENT_NO_PUBLISHED_COMPILATION",
    "BASELINE_NOT_CURRENT",
)


def test_build_output_directories_are_ignored() -> None:
    # The README tells the reader to run `python -m build`, which fills dist/.
    # Unignored, a following `git add -A` commits a wheel and a tarball into a
    # public repository, where they cannot be removed without a history rewrite.
    entries = {line.strip() for line in (ROOT / ".gitignore").read_text(encoding="utf-8").splitlines()}

    assert {"build/", "dist/"} <= entries


def test_readme_names_every_blocked_change_kind() -> None:
    # compare() blocks for 5 distinct reasons. A reader who meets
    # BASELINE_NOT_CURRENT or MISSING_OBSERVATION on a stale baseline needs the
    # README to say what the label and the non-zero exit mean.
    readme = (ROOT / "RADAR.md").read_text(encoding="utf-8")

    for change_kind in BLOCKED_CHANGE_KINDS:
        assert change_kind in readme, f"README does not document {change_kind}"


def test_readme_describes_both_rejection_shapes_not_one() -> None:
    # argparse rejects a malformed command line itself, exit 2 with a usage
    # block and no "blocked:" line, so the README must not promise that prefix
    # for every rejected input. tests/test_cli.py pins the behaviour; this pins
    # the sentence that describes it.
    readme = (ROOT / "RADAR.md").read_text(encoding="utf-8")

    assert "Every rejected input also exits 2" not in readme
    assert "rejected by argparse" in readme


def test_readme_states_that_an_unwritable_stdout_keeps_the_run_exit_status() -> None:
    # The exit-code table above says 0 or 2 and nothing else. A stdout that
    # cannot be written is the one way that promise used to break - the
    # interpreter's exit-time flush replaced the status with 120 - so the
    # README has to say what happens now instead. tests/test_cli.py pins the
    # behaviour; this pins the sentence.
    readme = (ROOT / "RADAR.md").read_text(encoding="utf-8")

    assert "the exit status is still the one the run decided" in readme


def test_readme_states_the_pinned_timestamp_grammar() -> None:
    # The grammar is narrower than datetime.fromisoformat's on every supported
    # interpreter, so a user with a stored artefact needs it written down.
    readme = (ROOT / "RADAR.md").read_text(encoding="utf-8")

    assert "YYYY-MM-DDThh:mm:ss[.ffffff][Z|+hh:mm|-hh:mm]" in readme
    assert "or a single space allowed in place of `T`" in readme


def test_ci_keeps_the_pytest_summary_line_visible() -> None:
    # pyproject already sets addopts = "-q". A second -q on the CI command line
    # makes it -qq, which drops the pass/fail count: a test file that stops
    # being collected then leaves every matrix leg green and identical.
    workflow = (ROOT / ".github" / "workflows" / "ci.yml").read_text(encoding="utf-8")

    assert 'addopts = "-q"' in (ROOT / "pyproject.toml").read_text(encoding="utf-8")
    assert "pytest -q" not in workflow
    assert "pytest -qq" not in workflow


def test_repository_declares_its_source_only_package_lifecycle() -> None:
    readme = " ".join((ROOT / "README.md").read_text(encoding="utf-8").split())
    radar = (ROOT / "RADAR.md").read_text(encoding="utf-8")

    assert "**Package lifecycle:** source-only." in readme
    assert "not published to PyPI" in readme
    assert "plain `pip install`" not in radar


def test_readme_routes_agents_to_the_published_corpus_snapshot() -> None:
    # A corpus- release provides a snapshot. The README once said
    # releases carry no ready-made corpus, sending agents to build one instead.
    readme = " ".join((ROOT / "README.md").read_text(encoding="utf-8").split())

    assert "not a ready-made corpus" not in readme
    assert "releases/tag/corpus-" in readme
    assert "AUS_ACCOUNTING_CORPUS_ROOT" in readme
    # The server's setup lived only in another repository's README; each host's
    # line, the Windows and macOS checksum commands and the check stay here.
    assert "claude mcp add --scope user aus-accounting -e AUS_ACCOUNTING_CORPUS_ROOT=" in readme
    assert "codex mcp add aus-accounting --env AUS_ACCOUNTING_CORPUS_ROOT=" in readme
    assert '"env": { "AUS_ACCOUNTING_CORPUS_ROOT":' in readme
    assert '"command": "aus-accounting-mcp"' in readme
    assert "aus-accounting-mcp==" not in readme
    assert "Get-FileHash" in readme
    assert "shasum -a 256 -c SHA256SUMS" in readme
    assert "aus-accounting-mcp doctor" in readme


def test_readme_offers_earlier_compilations_with_their_limits() -> None:
    # `quick --in-force-on` was documented only in BUILD.md, so a README reader
    # never learnt that a build can hold a past date's compilations.
    readme = " ".join((ROOT / "README.md").read_text(encoding="utf-8").split())

    assert "`--in-force-on YYYY-MM-DD`" in readme
    assert "1 July 2020" in readme
    assert "BUILD.md#earlier-compilations" in readme


def test_comparison_names_the_published_corpus_snapshot() -> None:
    # docs/comparison.md said this builder "needs a local build" after a
    # corpus- release made the 9-Act snapshot downloadable.
    comparison = " ".join((ROOT / "docs" / "comparison.md").read_text(encoding="utf-8").split())

    assert "needs a local build," not in comparison
    assert "you build the corpus yourself" not in comparison
    assert "releases/tag/corpus-" in comparison


def test_agents_reach_the_same_snapshot_from_llms_txt() -> None:
    # llms.txt, the file agents read first, gave no snapshot route, and the README
    # still named corpus-2026-11-11 after 2 later snapshots were published.
    readme = " ".join((ROOT / "README.md").read_text(encoding="utf-8").split())
    llms = " ".join((ROOT / "llms.txt").read_text(encoding="utf-8").split())
    comparison = (ROOT / "docs" / "comparison.md").read_text(encoding="utf-8")
    snapshot = re.compile(r"releases/tag/(corpus-\d{4}-\d{2}-\d{2})")
    tags = set(snapshot.findall(readme))

    assert len(tags) == 1
    assert set(snapshot.findall(llms)) == tags
    assert set(snapshot.findall(comparison)) == tags
    assert "## Answer from the published snapshot" in llms
    reader = re.compile(r"releases/tag/aus-accounting-mcp/v(\d+\.\d+\.\d+)")
    versions = set(reader.findall(readme))
    assert len(versions) == 1
    assert set(reader.findall(llms)) == versions
    for needed in ("AUS_ACCOUNTING_RULINGS_ROOT", "aus-accounting-mcp doctor", "fadden search build dist", "cite-check"):
        assert needed in llms
    assert 'AUS_ACCOUNTING_RULINGS_ROOT="$PWD/dist/rulings"' in readme


def test_comparison_adds_only_rows_where_this_builder_is_ahead() -> None:
    # Rows for sources read on 17 November 2026 stay only where this builder is
    # ahead; rows for tools rated level with or ahead of it were removed.
    comparison = (ROOT / "docs" / "comparison.md").read_text(encoding="utf-8")
    rows = {line.split("](", 1)[0] for line in comparison.splitlines() if line.startswith("| [")}

    assert "| [auraofintelligence/australian-legal-engine" in rows
    for name in (
        "| [Elfworks",
        "| [Westlaw Advantage Australia",
        "| [Habeas",
        "| [Australian Master Tax Guide online",
        "| [Australian Tax Legislation 2026 Volumes 1-4",
        "| [ParlInfo",
        "| [Danielkgr/legal-rag-evaluation",
    ):
        assert name not in rows
    assert "Parliament's own records" not in comparison


def test_attribution_runs_are_never_cancelled() -> None:
    # Readying a pull request started a second run in the same group, which cancelled
    # the synchronize run and left a cancelled check that blocked the merge.
    workflow = (ROOT / ".github" / "workflows" / "no-ai-attribution.yml").read_text(encoding="utf-8")

    assert "cancel-in-progress: true" not in workflow
    assert "cancel-in-progress: false" in workflow
    assert (
        "group: attribution-${{ github.event_name }}-${{ github.event_name == 'pull_request_target'"
        " && github.event.pull_request.number || github.run_id }}"
    ) in workflow


RADAR_NETWORK_PATTERN = re.compile(
    r"\b(?:fadden::http|std::net|TcpStream|TcpListener|UdpSocket|ToSocketAddrs|reqwest|ureq|hyper)\b"
)


def _radar_network_tokens(source: str) -> list[str]:
    return sorted(set(RADAR_NETWORK_PATTERN.findall(source)))


def test_synthetic_radar_rust_sources_stay_offline() -> None:
    radar_sources = sorted((ROOT / "src" / "radar").rglob("*.rs"))
    assert radar_sources, "expected Rust sources under src/radar/"
    for path in radar_sources:
        hits = _radar_network_tokens(path.read_text(encoding="utf-8"))
        assert hits == [], f"{path.relative_to(ROOT)} references network APIs: {hits}"

    # Negative controls: live Register HTTP client or socket APIs fail.
    assert _radar_network_tokens("use crate::fadden::http;\nuse std::net::TcpStream;\n") == [
        "TcpStream",
        "fadden::http",
        "std::net",
    ]
    # Positive control: pure offline parsing and formatting stays allowed.
    assert _radar_network_tokens("use std::path::Path;\nfn parse_url(s: &str) -> &str { s }\n") == []
