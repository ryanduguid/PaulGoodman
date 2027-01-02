# Releasing the builder

For the tax tools, the repository's [GitHub Releases](https://github.com/ryanduguid/PaulGoodman/releases) page is the canonical release history. A separate changelog is intentionally not maintained.

The repository releases the build code. A GitHub release must never be described as a current or validated corpus, and must not attach a locally generated `corpus/`, `epub/`, `markdown/` or `rates/` tree.

The one exception is a corpus snapshot: an archive holding only a `dist/` tree built by `python -m fadden dist` may be published as a data asset in its own release, tagged `corpus-<retrieval date>`, never in a `v*` builder release (that workflow publishes the builder's assets and the verification below expects only those). Its notes may state the date its compilations were checked against the Register and that `dist_verify` passed, and nothing stronger. It may be published when all of these hold:

- The archive is made from the folder holding `dist/`, with fixed modes, owner and times, so the same tree gives the same bytes under the same GNU tar (1.28 or later, for `--sort`) and GNU gzip:

  ```bash
  tar --sort=name --mtime='<retrieval date> 00:00:00Z' --owner=0 --group=0 --numeric-owner \
    --mode='u=rwX,go=rX' --format=posix \
    --pax-option=exthdr.name=%d/PaxHeaders/%f,delete=atime,delete=ctime \
    -cf - dist | gzip -n -9 > au-tax-legislation-corpus-dist-<retrieval date>.tar.gz
  ```

- `python -m fadden dist_verify` exits 0 on that tree, and again on a tree unpacked from the archive being attached.
- The archive's SHA-256 is in the release notes and in a `SHA256SUMS` asset beside it.
- The release notes say the asset is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) by the Federal Register of Legislation, not under this repository's licence, and carry the Register's attribution for changed content: "Based on content from the Federal Register of Legislation at [full date of download]. For the latest information on Australian Government legislation please go to https://www.legislation.gov.au." They name each title, and each earlier compilation under `compilations/`, with its Register link and compilation date and say it is not the authorised text.
- When the snapshot holds `dist/rulings/`, the notes also say those rows are ATO Legal Database material, not covered by CC BY 4.0, quote the ATO's copyright notice with its address and name each run with its capture date and document count ([docs/rulings.md](docs/rulings.md#publishing-a-run)).
- Every source in the snapshot has had its licence terms read at the publisher's site for that release.
- A human has authorised that release, as for any other.

Releases are immutable, so create the snapshot release as a draft, attach the archive and `SHA256SUMS`, check them, and only then publish it.

Before tagging:

1. Merge the release pull request and require every `main` check to pass. The
   workflow now enforces this rather than trusting it: before anything is
   built, the pinned policy requires each check named in `required-checks` in
   `.github/workflows/release.yml` to have succeeded in a push or dispatch run
   of `main` for the exact release commit. A check that was skipped, cancelled,
   failed, is missing or is still running blocks the release, as does a name
   matching more than one job. Keep the list in step with any change to those
   job names or the test matrix.

   The list names the `ci.yml`, `codeql.yml` and `no-ai-attribution.yml` jobs.
   `publish-live-evidence.yml` is excluded because it is `workflow_dispatch`
   only. So this gate covers tests, linting, packaging and attribution, and
   proves CodeQL analysed the release commit. An analysis succeeds even when
   it raises alerts, so review open code-scanning alerts before releasing.
2. Enable release immutability in the repository settings.
3. From an operator session authenticated with repository Administration read access, run:

    ```bash
    gh api -H "X-GitHub-Api-Version: 2026-03-10" repos/ryanduguid/PaulGoodman/immutable-releases --jq .enabled
    ```

    Do not push the tag unless the output is exactly `true`. The Actions `GITHUB_TOKEN` cannot be granted repository Administration read access, so the tag workflow cannot perform this preflight itself.
4. Confirm `VERSION`, the `version` in `pyproject.toml` and `Cargo.toml` (with both `Cargo.lock` files) and the first line of `RELEASE_NOTES.md` match the intended tag, that `rust-toolchain.toml` pins an exact `MAJOR.MINOR.PATCH` channel and `Cargo.toml` sets `publish = false`, and that both `fadden --version` and `tax-radar-au --version` exit 0 with a first line ending in that version.
5. Create an annotated tag on current remote `main`, for example `git tag -a v0.1.2 -m "v0.1.2"` (or `-s` when signing is configured), then push only that tag.

The workflow compiles and tests the builder, then creates deterministic source archives directly from Git. The archive helper fixes the timezone to UTC and Git text conversion to LF so the same tagged tree produces the same archive bytes on Linux and Windows. It adds an SPDX 2.3 SBOM, `SHA256SUMS`, GitHub provenance and an SBOM attestation before publishing the completed draft. Existing releases are refused rather than overwritten.

Releases after `v0.9.0` call release-policy's `release-binary.yml` (pinned to `434f8fa18424aec114b7526a7e48ae410af82410`, the verified `v0.20.0` release-policy commit) instead of `release-archive.yml`. The same tag also builds `fadden` and `tax-radar-au` for 6 targets (Linux musl, macOS and Windows MSVC, each on x86_64 and arm64), running `cargo test --locked` on each, and publishes one archive and SPDX 2.3 SBOM per target beside the source archives and their SBOM, with one `SHA256SUMS` and one provenance bundle. Every target must build and pass, or no release is made. These releases are signed by `release-binary.yml`, not `publish-archives.yml`: verify one with the [installer](README.md#install-a-release-binary) or the [release-policy steps](https://github.com/ryanduguid/release-policy/blob/434f8fa18424aec114b7526a7e48ae410af82410/docs/verify-a-release.md), and use the signer-digest loop below only for the earlier source-archive releases.

Before future publication, compare each workflow package's SBOM `versionInfo`
and package URL version with the `uses` ref in the archived workflow. A matching
file digest does not establish that the package version is correct.

Historical SBOM correction, recorded 15 September 2026: the published `v0.1.3`
SBOM identifies the release-policy workflow as version `9`, including `@9` in
its package URL. The archived workflow actually pins
`1637bebd06c06a4606efdaa5fea6d88ddd546b38`; its comment ends in `(#9)`.
The SBOM's workflow-file digests match the archived bytes, so this is a
dependency-version metadata error. It does not change the pinned code or the
previous provenance results. The scanner was not rerun to establish the cause.
Preserve the immutable assets. The reviewed `v0.1.5` SBOM records its actual
release-policy commit.

Verify the downloaded builder release with:

```bash
gh release download v0.1.3 -R ryanduguid/au-tax-legislation-corpus --dir release-v0.1.3
cd release-v0.1.3
sha256sum --check SHA256SUMS
gh attestation verify au-tax-legislation-corpus-builder-0.1.3.zip -R ryanduguid/au-tax-legislation-corpus --signer-repo ryanduguid/release-policy
gh attestation verify au-tax-legislation-corpus-builder-0.1.3.zip -R ryanduguid/au-tax-legislation-corpus --signer-repo ryanduguid/release-policy --predicate-type https://spdx.dev/Document/v2.3
gh release view v0.1.3 -R ryanduguid/au-tax-legislation-corpus --json isImmutable
gh release verify v0.1.3 -R ryanduguid/au-tax-legislation-corpus
gh release verify-asset v0.1.3 au-tax-legislation-corpus-builder-0.1.3.zip -R ryanduguid/au-tax-legislation-corpus
```

Historical caveat: v0.1.1 and v0.1.2 predate the shared policy, so the shared
policy did not sign them. Their attestations name this repository's own
`.github/workflows/release.yml`, and `--signer-repo ryanduguid/release-policy`
fails against them with `verifying with issuer "sigstore.dev"`. Verify those 2
releases with their own signer, substituting `v0.1.1` and `0.1.1` for the other
tag:

```bash
gh attestation verify au-tax-legislation-corpus-builder-0.1.2.zip -R ryanduguid/au-tax-legislation-corpus --signer-workflow ryanduguid/au-tax-legislation-corpus/.github/workflows/release.yml --source-ref refs/tags/v0.1.2
gh attestation verify au-tax-legislation-corpus-builder-0.1.2.zip -R ryanduguid/au-tax-legislation-corpus --signer-workflow ryanduguid/au-tax-legislation-corpus/.github/workflows/release.yml --source-ref refs/tags/v0.1.2 --predicate-type https://spdx.dev/Document/v2.3
```

Historical caveat: v0.1.1 and v0.1.2 were also published under this
repository's former name from a history line that was later rewritten. Their
asset downloads, checksums, immutability flags and artefact attestations still
verify with the commands above, but `gh release verify` and
`gh release verify-asset` fail permanently for those 2 tags because the release
attestations reference commit ids the rewrite orphaned. The first release cut
from the current history restores the full verification story end to end.

Historical caveat: the `v0.1.4` tag exists with no release. Its preflight
failed because the policy's `python -B -m unittest discover -s tests` imported
the pytest-only radar suite on a runner without pytest, and the release job
never ran. A pushed tag is never moved, so the fix shipped as `v0.1.5` from
the same tree. Do not describe `v0.1.4` as a release.

Since the release moved to the shared release-policy workflow, the
attestations are signed by that reusable workflow, so `gh attestation verify`
needs `--signer-repo ryanduguid/release-policy` (or `--owner ryanduguid`);
plain `-R` alone fails with `verifying with issuer "sigstore.dev"`. Proven on
v0.1.3: both attestation commands and `gh release verify`/`verify-asset` pass
with the signer flag.

Earlier source-archive releases cut after the archive-policy migration (`v0.1.5` to `v0.9.0`) are signed by `publish-archives.yml`. Update `tag` and `signer_digest` to the digest that release pinned: `v0.1.5` and `v0.1.6` with `99a6314ca2cd4ea21b465614b73d108fd8fe2077`, `v0.1.7` to `v0.2.1` with `87767ec809dc7f77bcd45808219adaf67841ae7b`, `v0.3.0` with `a601f1d8b143f92b0517f709216993660d21f480`, `v0.4.0` with `0f7ca4ce0ba2e7ea52fc611149a42cd5d0a26f6c`, and `v0.5.0` to `v0.9.0` with `ca5492bd09693be9e1fd47d980e2740ef8daf023`. Releases from `a601f1d` also carry
the signed provenance bundle
`au-tax-legislation-corpus-builder-<version>.intoto.jsonl`, which the loop skips
because it holds the attestation itself:

```bash
tag=v0.9.0
# The policy commit that signed this source-archive release, from the list above.
signer_digest=ca5492bd09693be9e1fd47d980e2740ef8daf023
repo=ryanduguid/PaulGoodman
release_commit="$(git ls-remote "https://github.com/$repo.git" "refs/tags/$tag^{}" | cut -f1)"
test -n "$release_commit"
# Download the selected release into its own directory first. Without this the
# loop below reads the caller's working directory, so it verifies a checkout's
# source files, or the assets of whichever release the earlier example left.
rm -rf "verify-$tag" && mkdir "verify-$tag"
gh release download "$tag" -R "$repo" -D "verify-$tag"
cd "verify-$tag"
for file in *; do
  case "$file" in *.intoto.jsonl) continue ;; esac
  gh attestation verify "$file" -R "$repo" \
    --source-digest "$release_commit" \
    --source-ref "refs/tags/$tag" \
    --signer-workflow ryanduguid/release-policy/.github/workflows/publish-archives.yml \
    --signer-digest "$signer_digest"
done
gh attestation verify "au-tax-legislation-corpus-builder-${tag#v}.zip" -R "$repo" \
  --predicate-type https://spdx.dev/Document/v2.3 \
  --source-digest "$release_commit" \
  --source-ref "refs/tags/$tag" \
  --signer-workflow ryanduguid/release-policy/.github/workflows/publish-archives.yml \
  --signer-digest "$signer_digest"
```

## Preserved squash-boundary release

The published `v0.1.3` tag points at the pull-request-side commit that preceded
its squash merge to `main`. It is therefore an intentional historical exception
outside current `main` ancestry:

| Release | Tag object | Peeled commit |
| --- | --- | --- |
| `v0.1.3` | `03b1ed5243259134b866ffcd3dcea5fcdeb0e017` | `36fa194d523c073127cbb1f3c21f7e68b088b6c9` |

Preserve that immutable tag exactly as published. Do not move, delete or
recreate it to make the history appear linear. Every future release tag must
point to a commit reachable from protected `main`.

If any gate fails, inspect it before touching the tag or draft. Never move a
published tag. It behaves like a boulder in a corridor: once it is rolling the
only direction is forward, so cut a new version rather than try to get behind it.

## aasb-corpus

Release the 2 packages independently. From the workspace root, `cargo build --locked --release` builds `fadden` and `tax-radar-au`. Add `-p aasb-corpus` to build just the standards CLI and stdio server. Use `--workspace` to build all 3. Both packages require Rust 1.99 or later. CI pins Rust 1.101.0.

| Tag | Contents |
| --- | --- |
| `vX.Y.Z` | Tax builder and review queue, under `au-tax-legislation-corpus-builder` |
| `corpus-YYYY-MM-DD` | Reviewed tax snapshot under the rules above |
| `aasb-corpus/vX.Y.Z` | Standards tool, built from `aasb-corpus/` without `extract` or any standards data |

The root lockfile governs workspace builds. The AASB source archive contains only that subdirectory, including its own lockfile, toolchain, [licence](aasb-corpus/LICENSE) and [notice](aasb-corpus/NOTICE). Keep both resolutions in step. The tax tools follow CPython's Unicode 17 tables. The standards tool and its PDF extractor use Unicode 18. Combining the versions changes how some characters compare.

### Publish the standards tool

1. Update the member's `Cargo.toml`, `VERSION`, `RELEASE_NOTES.md`, `server.json` and both lockfiles together. Keep `io.github.ryanduguid/aasb-corpus` and `aasb-corpus mcp <snapshot>`. The 0.5.0 registry record and downloads identify the original repository. Verify new releases against PaulGoodman.
2. For the new version set the repository URL in `server.json` to [PaulGoodman](https://github.com/ryanduguid/PaulGoodman), link the [connection instructions](https://github.com/ryanduguid/PaulGoodman/tree/main/aasb-corpus#install-and-connect-an-mcp-client) and update the manifest test. Set the binstall URL to `{ repo }/releases/download/aasb-corpus/v{ version }/{ name }-{ version }-{ target }{ archive-suffix }`. Check the dry run's source archive, all 6 targets and the published file names against [the release workflow](.github/workflows/aasb-release.yml).
3. Verify the repository protects `aasb-corpus/v*` from updates and deletion. The old `v*` rule alone covers only the tax tags. After review and all required checks on the release commit, sign only the new namespaced tag. Verify SHA256SUMS, attestations, notices and installation from the release before updating `ryanduguid/tap/aasb-corpus`. Leave `tax-radar-au` and all dated snapshots in place.
4. Dispatch [registry publication](.github/workflows/aasb-publish-mcp.yml) on main only after verifying that release. Read back the record and exercise the 9 tools. Keep a separate copy of the original assets, signature bundles, trust roots and Git history. A replacement download cannot preserve the old URL or change the original signing identity. Point new source links, directory listings and the original README to this member. If a check fails, retain the last verified downloads and registry record. Never move a tag or replace an archive.

### Original source

This package comes from [aasb-corpus](https://github.com/ryanduguid/aasb-corpus/commits/80e7e21de8959ee4f0e9f48cab5cb04621bb6659) at `80e7e21de8959ee4f0e9f48cab5cb04621bb6659`. The table records the peeled commit for each tag. Use `git fetch --no-tags https://github.com/ryanduguid/aasb-corpus.git 'refs/tags/*:refs/aasb-history/tags/*'` to inspect the original tag objects without shadowing tax releases. If the original repository is unavailable, use a verified mirror of its tag objects and the original signed release evidence. The original checksums and attestations apply only to those files.

| Original tag | Commit |
| --- | --- |
| [`v0.5.0`](https://github.com/ryanduguid/aasb-corpus/tree/v0.5.0) | `a0a3867a6ecbd44152cf7bb47b6b0d1a2e508ba5` |
| [`v0.4.4`](https://github.com/ryanduguid/aasb-corpus/tree/v0.4.4) | `7309f20d640f518acfe30580648986c1709fd3ef` |
| [`v0.4.3`](https://github.com/ryanduguid/aasb-corpus/tree/v0.4.3) | `b555203799193d6e4cf82fb199d41c32f93213a5` |
| [`v0.4.2`](https://github.com/ryanduguid/aasb-corpus/tree/v0.4.2) | `6a6d7d76d027f50c8a96b69ae6b1ca08f60cbcb0` |
| [`v0.4.1`](https://github.com/ryanduguid/aasb-corpus/tree/v0.4.1) | `22f6ce677a44c40348f52c5b028722f5ec4b0c86` |
| [`v0.4.0`](https://github.com/ryanduguid/aasb-corpus/tree/v0.4.0) | `4d3a7618cffbb1cd4d351961f7866e15013eb623` |
| [`v0.3.0`](https://github.com/ryanduguid/aasb-corpus/tree/v0.3.0) | `53cb9f2cfcc3723300f64e51112bbd77ddd1aaff` |
| [`v0.2.1`](https://github.com/ryanduguid/aasb-corpus/tree/v0.2.1) | `30e186b69d8bac850452a76545290c4d080e6596` |
| [`v0.2.0`](https://github.com/ryanduguid/aasb-corpus/tree/v0.2.0) | `0eeb80a6e2450f9b8787db330f7ded8785ace0a3` |
| [`v0.1.2`](https://github.com/ryanduguid/aasb-corpus/tree/v0.1.2) | `2b52f4a620690002e166f607395a3fd5e36531c0` |
| [`v0.1.1`](https://github.com/ryanduguid/aasb-corpus/tree/v0.1.1) | `28bf9eaf8994a7c4f92ca907e2d9e959af0a950c` |
| [`v0.1.0`](https://github.com/ryanduguid/aasb-corpus/tree/v0.1.0) | `847740589a17639fd35bf99e7659c963a478d1ed` |
