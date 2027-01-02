<p align="center">
  <picture>
    <source media="(max-width: 600px) and (prefers-color-scheme: light)" srcset=".github/assets/banner-phone-light.svg">
    <source media="(max-width: 600px)" srcset=".github/assets/banner-phone.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/assets/banner-light.svg">
    <img src=".github/assets/banner.svg" width="100%" alt="Tax Corpus. In-force Commonwealth tax law, with provenance. Pixel art of a bookshelf beside the Tax Corpus wordmark in slab-serif block letters.">
  </picture>
</p>

<div align="center">

[![tests](https://github.com/ryanduguid/PaulGoodman/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ryanduguid/PaulGoodman/actions/workflows/ci.yml)
[![Codecov](https://codecov.io/gh/ryanduguid/PaulGoodman/graph/badge.svg)](https://codecov.io/gh/ryanduguid/PaulGoodman)
[![Mutation score (argument parsing)](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fryanduguid%2FPaulGoodman%2Fmain%2F.github%2Fmutation-score%2Fbadge.json)](.github/mutation-score/report.md)<br>
[![SonarCloud](https://sonarcloud.io/api/project_badges/measure?project=ryanduguid_au-tax-legislation-corpus&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=ryanduguid_au-tax-legislation-corpus)
[![Codacy code quality](https://app.codacy.com/project/badge/Grade/a474c8d33a4a4bd6bd97993f5c4113bd)](https://app.codacy.com/gh/ryanduguid/PaulGoodman/dashboard)
[![CodeQL](https://github.com/ryanduguid/PaulGoodman/actions/workflows/codeql.yml/badge.svg?branch=main)](https://github.com/ryanduguid/PaulGoodman/actions/workflows/codeql.yml)
[![dependency status](https://deps.rs/repo/github/ryanduguid/PaulGoodman/status.svg)](https://deps.rs/repo/github/ryanduguid/PaulGoodman)<br>
[![SLSA build provenance](.github/assets/badges/slsa.svg)](https://github.com/ryanduguid/PaulGoodman/attestations)
[![OpenSSF Scorecard](https://raw.githubusercontent.com/ryanduguid/.github/badges/ryanduguid/PaulGoodman.svg)](https://scorecard.dev/viewer/?uri=github.com/ryanduguid/PaulGoodman)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/15425/badge)](https://www.bestpractices.dev/projects/15425)
[![audit](https://github.com/ryanduguid/PaulGoodman/actions/workflows/audit.yml/badge.svg?branch=main)](https://github.com/ryanduguid/PaulGoodman/actions/workflows/audit.yml)
[![VirusTotal](.github/assets/badges/virustotal.svg)](https://github.com/ryanduguid/PaulGoodman/releases/latest)<br>
[![code release](https://img.shields.io/github/v/release/ryanduguid/PaulGoodman?filter=v*&label=code%20release&color=66023C&labelColor=000000&style=flat)](https://github.com/ryanduguid/PaulGoodman/releases)
[![corpus snapshot](https://img.shields.io/github/v/release/ryanduguid/PaulGoodman?filter=corpus-*&label=corpus%20snapshot&color=66023C&labelColor=000000&style=flat)](https://github.com/ryanduguid/PaulGoodman/releases?q=corpus&expanded=true)
![python: 3.14+](.github/assets/badges/python.svg)
[![licence: Apache-2.0](.github/assets/badges/licence.svg)](LICENSE)
[![listed on | Rustyard](.github/assets/badges/rustyard.svg)](https://rustyard.store/apps/paulgoodman/)

[Install and try it](#install-and-try-it) · [Two related systems](#two-related-systems) · [Guides and reference](#guides-and-reference) · [When it fits](#when-paulgoodman-fits) · [Questions](#frequently-asked-questions) · [Development](#development) · [Source and licence](#source-and-licence)

</div>

PaulGoodman is an open source tool that turns Commonwealth tax legislation into a local corpus that AI agents and people can search, quote and check citations against. It is for Australian tax researchers and developers who need each passage tied to its source on the [Federal Register of Legislation](https://www.legislation.gov.au/).

- **Ready to use:** the [26 December 2026 snapshot](#give-an-agent-the-law-from-the-published-snapshot) holds 15 Acts, 9 legislative instruments and 10,784 section rows, with no build needed.
- **Dated:** it includes 139 earlier compilations, and `--as-at` withholds text the build does not hold for a date.
- **Checks drafts:** `cite-check` reports whether the index holds a cited section and whether the quotation appears there.
- **Verifiable:** Apache-2.0 code, with checksums and provenance attestations for code releases.

The repository holds code, not the corpus. The corpus is a finding aid, not authorised legislation or tax advice: read [dates and limits](#dates-and-limits) first. `tax-radar-au`, its queue, raises apparent Register changes for a person to assess.

Names: the repository is `PaulGoodman`, `fadden` is the corpus builder and search command, `tax-radar-au` is the review queue command, and the Homebrew formula `tax-radar-au` installs both commands (`brew install ryanduguid/tap/tax-radar-au`).

AI agents reach a finished build through the [`aus-accounting-mcp`](https://github.com/ryanduguid/australian-accounting/tree/main/apps/aus-accounting-mcp) server, with `AUS_ACCOUNTING_CORPUS_ROOT` set to that build. The quickest is the [published snapshot](#give-an-agent-the-law-from-the-published-snapshot), which needs no build.

## Australian Accounting Standards

Use [`aasb-corpus`](aasb-corpus/README.md) to search your own AASB PDFs, look up a paragraph, check a quotation or prepare an AASB S2 disclosure checklist. Install it separately with `brew install ryanduguid/tap/aasb-corpus` or `cargo install --locked --path aasb-corpus`. The local MCP command is `aasb-corpus mcp <snapshot>`.

Keep the 2 collections in separate folders. `fadden` uses statutory compilation dates and the law held for each date. `aasb-corpus` reports the catalogue period for a specific PDF hash. The reader chooses the applicable standard and edition. A legislation snapshot contains no standards.

Ryan Duguid wrote [aasb-corpus](https://github.com/ryanduguid/PaulGoodman/tree/main/aasb-corpus). Its [Apache-2.0 licence](aasb-corpus/LICENSE) covers the code. Its [NOTICE](aasb-corpus/NOTICE) credits the earlier tax corpus. Source PDFs retain their own terms. See [release history and package checks](RELEASING.md#aasb-corpus).

## Install and try it

### Give an agent the law from the published snapshot

[Get the 26 December 2026 snapshot](https://github.com/ryanduguid/PaulGoodman/releases/tag/corpus-2026-12-26) to search 15 Acts and 9 legislative instruments without building a corpus. The 79.0 MB archive includes 10,784 section rows and 1,894 rate rows from the editions checked that day, 139 earlier compilations and 1,513 paragraphs from 16 ATO documents captured on 27 December 2026 (AEDT).

Start in an empty folder outside any checkout with the [GitHub CLI](https://cli.github.com/) signed in. On Linux, run the block below. On macOS, use `shasum -a 256 -c SHA256SUMS &&` for the third line.

```bash
curl -fLO https://github.com/ryanduguid/PaulGoodman/releases/download/corpus-2026-12-26/au-tax-legislation-corpus-dist-2026-12-26.tar.gz &&
curl -fLO https://github.com/ryanduguid/PaulGoodman/releases/download/corpus-2026-12-26/SHA256SUMS &&
sha256sum -c SHA256SUMS &&
gh release verify-asset corpus-2026-12-26 au-tax-legislation-corpus-dist-2026-12-26.tar.gz -R ryanduguid/PaulGoodman &&
tar -xzf au-tax-legislation-corpus-dist-2026-12-26.tar.gz
```

On Windows 10 or 11, run this block in PowerShell.

```powershell
& {
    $ErrorActionPreference = 'Stop'
    curl.exe -fLO https://github.com/ryanduguid/PaulGoodman/releases/download/corpus-2026-12-26/au-tax-legislation-corpus-dist-2026-12-26.tar.gz
    if ($LASTEXITCODE -ne 0) { throw 'archive download failed' }
    curl.exe -fLO https://github.com/ryanduguid/PaulGoodman/releases/download/corpus-2026-12-26/SHA256SUMS
    if ($LASTEXITCODE -ne 0) { throw 'checksums download failed' }
    $expected = (Get-Content SHA256SUMS).Split(' ')[0]
    if ((Get-FileHash au-tax-legislation-corpus-dist-2026-12-26.tar.gz -Algorithm SHA256).Hash -ne $expected) { throw 'checksum mismatch' }
    gh release verify-asset corpus-2026-12-26 au-tax-legislation-corpus-dist-2026-12-26.tar.gz -R ryanduguid/PaulGoodman
    if ($LASTEXITCODE -ne 0) { throw 'not the release asset' }
    tar.exe -xzf au-tax-legislation-corpus-dist-2026-12-26.tar.gz
    if ($LASTEXITCODE -ne 0) { throw 'extraction failed' }
}
```

Both blocks stop before extraction if a download or check fails. `gh release verify-asset` confirms the file belongs to this release. It does not establish how the archive was built.

Install the [`aus-accounting-mcp` 1.0.2 executable](https://github.com/ryanduguid/australian-accounting/releases/tag/aus-accounting-mcp/v1.0.2) for your platform and put it on your `PATH`. Set `AUS_ACCOUNTING_CORPUS_ROOT` to the unpacked `dist` folder and `AUS_ACCOUNTING_RULINGS_ROOT` to its `rulings` folder. From the folder containing `dist`, run the command for your client. In PowerShell use `"$PWD\dist"` and `"$PWD\dist\rulings"`.

```bash
claude mcp add --scope user aus-accounting -e AUS_ACCOUNTING_CORPUS_ROOT="$PWD/dist" -e AUS_ACCOUNTING_RULINGS_ROOT="$PWD/dist/rulings" -- aus-accounting-mcp
codex mcp add aus-accounting --env AUS_ACCOUNTING_CORPUS_ROOT="$PWD/dist" --env AUS_ACCOUNTING_RULINGS_ROOT="$PWD/dist/rulings" -- aus-accounting-mcp
```

For Claude Desktop and other hosts that read a JSON file, set both folder paths in the entry below. Use the executable’s full path if the host cannot find it. Restart the host after saving.

```json
{
  "mcpServers": {
    "aus-accounting": {
      "command": "aus-accounting-mcp",
      "env": {
        "AUS_ACCOUNTING_CORPUS_ROOT": "/absolute/path/to/dist",
        "AUS_ACCOUNTING_RULINGS_ROOT": "/absolute/path/to/dist/rulings"
      }
    }
  }
}
```

Check both folders with `AUS_ACCOUNTING_CORPUS_ROOT="$PWD/dist" AUS_ACCOUNTING_RULINGS_ROOT="$PWD/dist/rulings" aus-accounting-mcp doctor`. In PowerShell, set `$env:AUS_ACCOUNTING_CORPUS_ROOT` and `$env:AUS_ACCOUNTING_RULINGS_ROOT` first, then run `aus-accounting-mcp doctor`. For this snapshot, expect 10,784 section rows in 24 title indexes, 1,894 rate rows and 1,513 paragraphs from 16 ATO documents. The [reader checks](docs/build-evidence.md#published-snapshot-as-an-mcp-corpus) cover `search_tax_legislation`, `read_tax_legislation_section`, `define_tax_term`, `search_tax_rates`, `search_ato_rulings` and `read_ato_ruling`.

You can also [install `fadden`](#install-a-release-binary) or [build it from source](#build-from-source). Run `fadden search build dist --out law.sqlite` to index the snapshot's Acts and instruments once. Then use `fadden search query`, `define`, `refs` and `cite-check` on `law.sqlite`, each with `--json`. For [citations it recognises](BUILD.md#searching-a-built-corpus), `cite-check` reports whether the index holds the cited section and whether the quotation appears there. It says how many it read and can miss others, so a person still reads the draft. `unread` means 'check this by hand', as for a regulation, an ATO ruling or a section with no Act beside it. A number in a listed shape that is not a citation, such as a date, an amount or `clause 5 of the lease`, is `skipped`, with no effect on the exit code. Any other number it reads, such as 5 in `5 clients`, is `unread`. It exits 0 only if it read at least 1 citation, found no fault and left nothing unread ([exit codes](BUILD.md#searching-a-built-corpus)).

#### Dates and limits

For each of these 24 titles, the snapshot covers 30 June from 2021 to 2026 and 1 July from 2020 to 2026 where the title was in force. The reader returned a passage for 296 of the 312 requests. The other 16 predate the first versions of 4 instruments. For other dates, check the compilation dates on the returned row. A later amendment can change the answer. [`quick`](#search-real-law-from-an-empty-folder) builds 9 principal Acts locally by default.

Use the snapshot to find sources. It contains no cases and provides neither authorised text nor tax advice. Check the compilation on the Register and each ATO document's status before relying on it. The Federal Register of Legislation licenses the legislation under CC BY 4.0. The ATO's copyright notice covers the rulings rows. The release notes and archive contain the attribution and notices.

### Install a release binary

Releases after `v0.9.0` carry the `fadden` builder and the `tax-radar-au` review queue as executables for Linux, macOS and Windows on x86_64 and arm64, beside the source archives, with `SHA256SUMS` and provenance attestations. The installer verifies both against the attestation before it installs anything, and needs the [GitHub CLI](https://cli.github.com/) (no sign-in). Replace `<tag>` with the release's full tag, such as the newest `v*` tag on the [releases page](https://github.com/ryanduguid/PaulGoodman/releases). On Linux or macOS:

```bash
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/ryanduguid/release-policy/434f8fa18424aec114b7526a7e48ae410af82410/scripts/install.sh | sh -s -- ryanduguid/PaulGoodman <tag>
```

In PowerShell on Windows:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/ryanduguid/release-policy/434f8fa18424aec114b7526a7e48ae410af82410/scripts/install.ps1))) ryanduguid/PaulGoodman <tag>
```

The command pins the installer to a reviewed [release-policy](https://github.com/ryanduguid/release-policy/blob/434f8fa18424aec114b7526a7e48ae410af82410/docs/binary-consumers.md#installing-a-release) commit, installs into `~/.local/share/au-tax-legislation-corpus-builder` on Linux and macOS (or `%LOCALAPPDATA%\Programs\au-tax-legislation-corpus-builder` on Windows) by default and prints the directory to add to `PATH`. The executables hold no corpus. `fadden search` (including `fadden search cite-check`) and `tax-radar-au` run from any folder; the pipeline build stages still read the `fadden` folder of a [source clone](#build-from-source) (or `FADDEN_MODULE_DIR`), so run those from the checkout.

### Build from source

From a source clone, install the builder with `python -m pip install -e .`, which puts `python -m fadden` on the path, and build the Rust binaries with `cargo build --locked --release`: `fadden`, which runs the example below and most other stages, and the `tax-radar-au` review queue. The builder still reads and writes beside its own stage modules, so run its stages from the checkout.

The example below is fabricated and offline: it searches a fictional Act, then checks a draft against it, with no Register request.

**Input:** the fabricated [Sample Consumption Tax Act 2099](samples/search-demo/sources.json) and a [draft](samples/search-demo/draft.md) that cites it.

**Commands and output:** `search query` prints each row with its `row_id`, compilation and Register page. `cite-check` finds the quotation in the section cited, reports section 9 as not held, names the nearest section the build holds and exits 1.

```console
$ python -m fadden search build samples/search-demo --out ../search-demo.sqlite
indexed 1 titles, 3 rows, 1 definitions and 0 section references
[exit 0]
$ python -m fadden search query ../search-demo.sqlite taxable sale
1. Sample Consumption Tax Act 2099: 2 Definitions
   C2099A00001:0002:2, compilation 1 (2099-07-01), current, retrieved 2099-08-01
   https://example.invalid/C2099A00001
   [taxable] [sale] means a [sale] a seller makes in the course of an enterprise.
2. Sample Consumption Tax Act 2099: 3 Liability for sample consumption tax
   C2099A00001:0003:3, compilation 1 (2099-07-01), current, retrieved 2099-08-01
   https://example.invalid/C2099A00001
   A seller is liable for sample consumption tax on each [taxable] [sale].
2 rows. Index of the corpus retrieved 2099-08-01, sources.json sha256 73d95db611177211. Finding aid derived from the Register's EPUB reading view, not authorised legislation or tax advice. Read the authorised compilation on the Register before relying on a row.
[exit 0]
$ python -m fadden search cite-check ../search-demo.sqlite samples/search-demo/draft.md
line 1: resolved: Section 3 of the Sample Consumption Tax Act 2099: C2099A00001:0003:3
  quotation exact, not distinct, 0 other rows hold it: A seller is liable for sample consumption tax
line 3: not_held: Section 9 of the Sample Consumption Tax Act 2099: 
  nearest held sections: 3
1 quotations, 1 comparisons with citations: 1 exact.
2 citations: 1 resolved, 1 not_held. cite-check judges the citations it recognises, in the forms BUILD.md lists, and can miss others, so a person still reads the draft. A resolved citation names its Act and a provision this build holds. An assumed citation names no Act in its sentence, so it shows only that --title holds the provision, not that the author meant that title. Neither shows that the provision says what the draft claims or applied at any date. A quotation is read only in quotation marks in the citation's sentence, and only against a resolved or assumed section. Exact and normalised show those words are in that row of this build, not that they are fairly quoted, authorised text or the law at any date. Distinct means no other row of this build holds at least 10 such words, and shows no more about any other source. Current and superseded are this build's record from the Register, not a check today; a later amendment can outdate them. Unread means check this by hand: the number was not checked against section rows. Skipped numbers, such as dates and amounts, are not citations. Exit codes: 0 clean, 1 unresolved or quote/date failure, 2 usage error, 3 no citations read, 4 unread items present.
Index of the corpus retrieved 2099-08-01, sources.json sha256 73d95db611177211. Finding aid derived from the Register's EPUB reading view, not authorised legislation or tax advice. Read the authorised compilation on the Register before relying on a row.
[exit 1]
```

The title, dates and rows are fictional. They describe no real legislation and establish no legal effect.

`search query` also matches other English forms of each word, so `taxable supplies`
reaches `taxable supply`. Rows holding the words as typed are favoured; a row only a
word form matched is marked `*` (`stemmed: true` in JSON), and word-form matches are
not quotation matches. `--exact` matches only the words as typed. See
[BUILD.md](BUILD.md) for index rebuilding and the measured ranking limits.

### Search real law from an empty folder

`python -m fadden quick --out <empty folder>` builds and indexes 9 principal Acts on your machine and prints the `AUS_ACCOUNTING_CORPUS_ROOT` setting for the MCP server, which then answers `search_tax_legislation` from that folder. One run on 6 November 2026 took 116 seconds on a Windows desktop PC, 90 of them the Crawl-delay ([evidence](docs/build-evidence.md#one-command-preset-build)). It fetches each Act from the Register, builds beside that folder, moves the result in only once all 9 Acts are indexed and publishes nothing. The command needs network access; [BUILD.md](BUILD.md#one-command-preset-build) lists the Acts.

For a local build, add `--in-force-on YYYY-MM-DD` for each past date you need. Earlier compilations go under `compilations/<date>/`. The build lists and omits Acts whose Register history does not reach the date. On 14 November 2026 the Register’s history for the Income Tax Assessment Act 1997 reached back to 1 July 2020.

The search index covers current compilations only. To read earlier ones, use a reader that checks `compilations/`. The [published snapshot](#give-an-agent-the-law-from-the-published-snapshot) covers 30 June from 2021 to 2026 and 1 July from 2020 to 2026 for the titles then in force. See [earlier compilations](BUILD.md#earlier-compilations).

To compare 2 dates, run `fadden diff ROOT REGISTER_ID SECTION FROM_DATE TO_DATE`. It names each compilation and shows the lines that changed. If both dates fall in one compilation, it says so and lists the periods held. It refuses dates outside those periods.

For a whole title, `fadden diff_title ROOT REGISTER_ID FROM_DATE TO_DATE` lists added, removed and changed sections by heading. Use `fadden diff` for the text. It matches sections by container and label. Moving a section or renaming its container can make it appear as both removed and added. A closing note names that section.

### Querying as at a date

Pass `--as-at YYYY-MM-DD` to `search query`, `define` or `cite-check` to check whether each title's captured compilation covers that date. Against the fabricated `../search-demo.sqlite` index built above (compilation 1 from `2099-07-01`, retrieved `2099-08-01`), a date inside the window returns the rows and a date before it withholds them and exits 1:

```console
$ python -m fadden search query ../search-demo.sqlite taxable sale --as-at 2099-07-15
1. Sample Consumption Tax Act 2099: 2 Definitions
   C2099A00001:0002:2, compilation 1 (2099-07-01), current, retrieved 2099-08-01
   https://example.invalid/C2099A00001
   [taxable] [sale] means a [sale] a seller makes in the course of an enterprise.
2. Sample Consumption Tax Act 2099: 3 Liability for sample consumption tax
   C2099A00001:0003:3, compilation 1 (2099-07-01), current, retrieved 2099-08-01
   https://example.invalid/C2099A00001
   A seller is liable for sample consumption tax on each [taxable] [sale].
Titles against 2099-07-15: 1 captured, 0 before_compilation, 0 superseded, 0 after_retrieval. captured means the build holds the compilation for that date; it is not a finding that the text was the law then.
2 rows. Index of the corpus retrieved 2099-08-01, sources.json sha256 73d95db611177211. Finding aid derived from the Register's EPUB reading view, not authorised legislation or tax advice. Read the authorised compilation on the Register before relying on a row.
[exit 0]
$ python -m fadden search query ../search-demo.sqlite taxable sale --as-at 2099-06-30
refused C2099A00001 (Sample Consumption Tax Act 2099): before_compilation on 2099-06-30, 2 matching rows withheld: read the Register's earlier compilations
Titles against 2099-06-30: 0 captured, 1 before_compilation, 0 superseded, 0 after_retrieval. captured means the build holds the compilation for that date; it is not a finding that the text was the law then.
0 rows. Index of the corpus retrieved 2099-08-01, sources.json sha256 73d95db611177211. Finding aid derived from the Register's EPUB reading view, not authorised legislation or tax advice. Read the authorised compilation on the Register before relying on a row.
[exit 1]
```

**Compilation date versus commencement:** a compilation date describes the law as represented by that compilation on the Register. It does not independently resolve commencement, transitional or saving application, modifications or retrospective effect; check the authorised text and application provisions on the Register before relying on any dated result.

## Two related systems

The corpus builder (`python -m fadden`) produces retrieval material from Commonwealth legislation. Its `rulings` stage derives paragraph JSONL from named ATO rulings and related documents under the ATO's reuse notice ([docs/rulings.md](docs/rulings.md)), using an RSS target list (`rulings_targets`), the reviewed candidate list in `fadden/rulings_targets.json` (`fadden/rulings_manifest.json`) or a hand-written list. The change-review queue (`tax-radar-au`) consumes a reviewed observation contract and raises items for a person to assess. Documented network access is 7 builder stages that reach the Federal Register, `quick`, which runs some of them, `rulings` and `rulings_targets`, which reach the ATO Legal Database, and `state`, which fetches named Queensland and Tasmanian revenue legislation; the review queue itself makes no network request.

**Package lifecycle:** source-only. The builder is not published to PyPI. Code releases carry source archives and, after `v0.9.0`, [executables](#install-a-release-binary). Corpus snapshots are separate `corpus-` releases, such as [`corpus-2026-12-26`](#give-an-agent-the-law-from-the-published-snapshot). The queue has its own package identity. Installing from source does not download legislation.

## Guides and reference

The PaulGoodman guides are grouped as how-to, reference and background pages.

How-to:

- [Pipeline commands and operating boundaries](BUILD.md), including `search cite-check`, which checks a draft's citations against your build and grades a quotation in each citation's sentence as `exact`, `normalised`, `partial` or `none`, `--as-at`, which answers only from titles the build holds for a date, and `authorities`, which exports that build as the closed list for `gate --authorities` in [DrDebits](https://github.com/ryanduguid/DrDebits). A citation that names no Act is reported as `assumed`, never `resolved`: name the Act in the text if you need certainty. A resolved citation or a graded quotation shows what this build holds, not that the provision applies or was the law at any date
- [Verify a downloaded release](https://github.com/ryanduguid/release-policy/blob/main/docs/verify-a-release.md): checksum and SLSA provenance

Reference:

- [Synthetic review queue](RADAR.md)
- [Monitor export and recovery contract](docs/monitor-contract.md)
- [Live capture and publication evidence boundaries](docs/evidence-export.md)
- [Accuracy, scope and redistribution limits](docs/scope.md)

Background:

- [Architecture](docs/architecture.md)
- [Dated build evidence and known corrections](docs/build-evidence.md)
- [Corpus and research tool comparisons](docs/comparison.md)

Live Register capture, synthetic observations and publication candidates have distinct contracts. A successful capture or export does not authorise publication.

Capture refuses any path with a symlinked ancestor. On macOS, `/tmp` and `$TMPDIR` sit under symlinks, so pass a resolved path, for example under your home directory or `/private/tmp`.

## When PaulGoodman fits

Choose PaulGoodman if you want Commonwealth tax law in local files, with its compilation and source recorded, for an AI agent or your own tool. It does not fit if you need case law, authorised text, all State legislation or a legal opinion. The [comparison page](docs/comparison.md) covers other corpora and research tools.

## Frequently asked questions

**How can I give Claude or Codex Australian tax legislation to search?**
Download the published snapshot and point the `aus-accounting-mcp` server at it. The [setup](#give-an-agent-the-law-from-the-published-snapshot) gives the commands.

**Can it check the legislation citations in a tax memo?**
Yes, `fadden search cite-check` checks the citations it recognises against your index. A match does not show that the provision applies, so a person still reads the draft.

**Can I see what a section said on an earlier date?**
Yes, if the build holds the compilation for that date. The snapshot covers 30 June from 2021 to 2026 and 1 July from 2020 to 2026 where the title was in force, and `fadden diff` compares 2 dates.

**Does it include cases and ATO rulings?**
It has no cases, and the snapshot has 1,513 paragraphs from 16 ATO documents. Check each document's status before relying on it.

**Is the text authorised legislation?**
No, it is derived from the Register's EPUB reading view. Read the authorised compilation on the Register before relying on a row.

## Development

[AGENTS.md](AGENTS.md) lists the tax checks, [aasb-corpus/AGENTS.md](aasb-corpus/AGENTS.md) covers the standards index, [CONTRIBUTING.md](CONTRIBUTING.md) sets the data boundary and the extraction rules, and [RELEASING.md](RELEASING.md) holds the release rules.

## Source and licence

The primary source is the [Federal Register of Legislation](https://www.legislation.gov.au/). The repository contains code, not the corpus; generated output retains its own source and licence records.

Data: legislation text in generated output, including a corpus snapshot attached to a release, is licensed by the Federal Register of Legislation under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), not under this repository's licence. The Commonwealth Coat of Arms and third-party material are excluded. Reuse it with the Register's attribution, which each row and the snapshot's `LICENCE-NOTICE.md` carry. ATO rulings rows in a snapshot are not covered by CC BY 4.0: they are reproduced under the ATO's copyright notice, which each run's `LICENCE-NOTICE.md` quotes. [RELEASING.md](RELEASING.md) sets when a snapshot may be released.

Ryan Duguid's original code is licensed under the [Apache License, Version 2.0](LICENSE). When redistributing it or a derivative, preserve the applicable attribution notices in [NOTICE](NOTICE) as required by section 4(d). Versions released before this change keep the licence they were released with. Read the [redistribution limits](docs/scope.md#what-this-deliberately-does-not-ship) before handling generated material.

<sub>The corpus is a finding aid derived from the Register's EPUB reading view, not authorised legislation, tax advice or a conclusion about legal effect.</sub>

---

<p align="center"><sub>Shelved in the Croft Manor library, minus the traps.<br>Reusing this code? See <a href="NOTICE">NOTICE</a> for attribution. AI agents: see <a href="https://github.com/ryanduguid/PaulGoodman/blob/main/AGENTS.md#reusing-this-code">AGENTS.md</a> and <a href="https://github.com/ryanduguid/PaulGoodman/blob/main/llms.txt">llms.txt</a>.<br>Made in Newcastle, Australia by <a href="https://duguid.com.au/">Ryan Duguid</a>.</sub></p>

<!-- Acts 13:9. Better call Paul. -->
