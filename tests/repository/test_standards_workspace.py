"""Keep the 2 build and release contracts independent."""

import json
import re
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MEMBER = ROOT / "aasb-corpus"
WORKFLOWS = ROOT / ".github" / "workflows"


def manifest(directory: Path, filename: str = "Cargo.toml") -> dict:
    return tomllib.loads((directory / filename).read_text(encoding="utf-8"))


def test_root_install_and_standards_server_keep_their_names() -> None:
    root = manifest(ROOT)
    package = manifest(MEMBER)
    assert root["workspace"]["default-members"] == ["."]
    assert "aasb-corpus" in root["workspace"]["members"]
    assert root["package"]["name"] == "tax-radar-au"
    assert {binary["name"] for binary in root["bin"]} == {"tax-radar-au", "fadden"}
    assert package["package"]["name"] == "aasb-corpus"
    assert not package["features"].get("default")
    for directory in (ROOT, MEMBER):
        crate = manifest(directory)["package"]
        assert crate["publish"] is False
        assert crate["version"] == (directory / "VERSION").read_text().strip()
        assert crate["license"] == "Apache-2.0"
        for name in ("LICENSE", "NOTICE"):
            assert (directory / name).stat().st_size
    server = json.loads((MEMBER / "server.json").read_text(encoding="utf-8"))
    assert server["name"] == "io.github.ryanduguid/aasb-corpus"
    assert server["version"] == package["package"]["version"]


def test_archive_and_workspace_resolve_the_same_standards_dependencies() -> None:
    assert manifest(ROOT, "rust-toolchain.toml")["toolchain"]["channel"] == (
        manifest(MEMBER, "rust-toolchain.toml")["toolchain"]["channel"]
    )
    workspace = manifest(ROOT, "Cargo.lock")["package"]
    archive = manifest(MEMBER, "Cargo.lock")["package"]
    member = next(p for p in workspace if p["name"] == "aasb-corpus")
    assert "unicode-normalization 0.1.26" in member["dependencies"]
    assert [p["version"] for p in archive if p["name"] == "unicode-normalization"] == ["0.1.26"]
    tax = next(p for p in workspace if p["name"] == "tax-radar-au")
    assert "unicode-normalization 0.1.25" in tax["dependencies"]
    assert {(p["name"], p["version"], p.get("checksum")) for p in archive} <= {
        (p["name"], p["version"], p.get("checksum")) for p in workspace
    }


def test_standards_preflight_and_publication_select_the_same_member() -> None:
    release = (WORKFLOWS / "aasb-release.yml").read_text(encoding="utf-8")
    preflight = (WORKFLOWS / "aasb-ci.yml").read_text(encoding="utf-8")
    # From the member directory Git applies the member prefix twice and writes an empty tar.
    assert 'git -C "$GITHUB_WORKSPACE" archive HEAD:aasb-corpus' in preflight
    assert 'tags: ["aasb-corpus/v*"]' in release
    assert '      - "v*"' in (WORKFLOWS / "release.yml").read_text(encoding="utf-8")
    for field in ("source-directory", "tag-prefix", "artifact-stem"):
        for workflow in (release, preflight):
            assert re.findall(rf"(?m)^      {field}: (.*)$", workflow) == ["aasb-corpus"]
    pin = re.search(r"release-binary.yml@([a-f0-9]{40})", release)
    assert pin and f"release-binary-preflight.yml@{pin[1]}" in preflight
    publisher = (WORKFLOWS / "aasb-publish-mcp.yml").read_text(encoding="utf-8")
    assert "refs/tags/aasb-corpus/v${version}" in publisher
    assert "working-directory: aasb-corpus" in publisher
    assert "EXPECTED_SERVER_NAME: io.github.ryanduguid/aasb-corpus" in publisher
