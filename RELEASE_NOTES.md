# v0.19.0

This release includes the builder source and the `fadden` and `tax-radar-au` executables. Legislation snapshots and live evidence have separate releases.

- Search and mapping use indexes for repeated lookups. Inbound citations retain the order in which they first appear.
- The JSON fetcher retries HTTP 408, 429 and 5xx responses. Other HTTP errors stop retries immediately.
- The Python modules `fadden/capture_register.py` and `fadden/export_live_evidence_bundles.py` are removed, with their helpers in `fadden/corpus_paths.py`, so `import fadden.capture_register` and `import fadden.export_live_evidence_bundles` no longer work. The commands are unchanged: `python -m fadden capture_register` and `python -m fadden export_live_evidence_bundles` already ran the Rust `fadden` binary, with the same options, output and exit statuses. [PORTING.md](PORTING.md) records the live run that came first.

# v0.18.0

This release contains the builder source and the `fadden` and `tax-radar-au` executables. Legislation snapshots and live evidence have separate releases.

- Rebuild the index after extracting regulations. Numbers such as `1.01` and `30-212.01` now survive extraction, so their row IDs change. Use the new row IDs for references. The citation parser still has limited support for decimal provision numbers.
- The reference index keeps the cited title when a Part intervenes and leaves ambiguous names such as `that Act` unresolved. This can also leave a reference to the same Schedule unresolved. Citation checks now handle Windows line endings and a leading byte order mark.
- Extracted amounts retain `million` and `billion`. Check the provision before using a rate.
- A date before a title’s first version is distinguished from an unpublished compilation. A missing document can no longer be reported as held. Both absolute and relative paths work when verifying dated distributions.
- The privacy scan checks exact number patterns only at possible starts. Fixed lists describe the Acts and instruments they hold. The quick preset still selects 9 Acts.
- State register extraction keeps empty headings and cells separate. The crawler recognises a byte order mark and ignores delays that cannot be represented.

# v0.17.0

This release contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence.

- Citation forms: `fadden search cite-check` now reads short forms (`s 8-1`, `s. 8-1`, `s8-1`, `ss 8-1 and 8-5`, `§ 8-1`, `sec`, `subs`, `subsec`, `para`, `subpara`, `div` and `subdiv`, with pinpoints such as `s 100A(1)(a)`) and citations that name the Act first (`ITAA 1997 s 8-1`), and reports a range written with a dash as `multi_section`. A title that a question mark, a closing quotation mark, a slash, a dash, a table bar, a line break or a footnote number follows is now matched, as is one before `and` and something other than another title.
- What it promises: `cite-check` judges the citations it recognises, in the forms BUILD.md lists, and says how many it read. It can miss others, so a person still reads the draft. With `--json`, that count goes to stderr. Other numbers that it reads beside a citation are listed as `unread` or `skipped`. `skipped` is a closed list of shapes that are not citations: money, percentages, dates and income years, clock times, the draft's own list numbers, a number alone in square brackets and a provision of another document, such as `clause 5 of the lease`. It has no effect on the exit code. Anything else that it reads and does not judge is `unread`, with a reason. `unread` means 'check this by hand'. It does not say that the draft is wrong. Both appear in the text output and as an `outcome` in `--json`.
- When a section is judged: only where the Act is beside it, as in `ss 8-1 and 8-5 of the ITAA 1997` or `Under the ITAA 1997, s 8-1`. If a negative, a contrast, an opening phrase or a second Act leaves that open, as in `Subject to the ITAA 1936, s 8 applies` or `s 8 of the ITAA 1936 or the ITAA 1997`, or if no Act is beside the section, it is `unread`. Such a section was `ambiguous` and exited `1` before. `ambiguous` is now kept for text that names 2 Acts for 1 section, for 2 titles that share the cited name and for several rows that share the number. [BUILD.md](BUILD.md#searching-a-built-corpus) gives both lists of shapes.
- Exit codes: `cite-check` now exits `3` for a draft in which it finds no citation, which exited `0` before, and `4` if anything is `unread` and nothing fails. A draft whose citations all resolve still exits `0` if its other numbers are in the shapes that are `skipped`, and exits `4` if a sentence that cites anything holds another number, such as `5 clients`. Codes `1` and `2` keep their meanings. A script that runs `cite-check` on drafts with no citations should accept `3`.

# v0.16.1

This release contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence.

- Privacy gate false positives: scopes hyphen-digit lookarounds to the six-digit `13` short-code phone branch so CAS chemical registry numbers (such as `1310-73-2`) and hyphenated codes do not alert whilst landline ranges stay detected, and excludes bare nine-digit runs immediately preceded by an `ACN` or `A.C.N.` label from the bare TFN detector without allocating (#451).
- Capture progress and timing: emits stderr progress every 100 titles during `capture` and reports export duration separately (#450).
- Coverage and documentation: enforces a 98% Rust line-coverage floor in CI (#449) and points `README.md`, `llms.txt` and the comparison guide to the `corpus-2026-12-22` snapshot (#448).

# v0.16.0

This release contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence.

- ATO rulings candidate manifest: `fadden` adds a reviewed TR, TD, GSTR and PCG candidate target manifest (#445).
- Consumer verification: updates the documented `aus-accounting-mcp` pin to `0.15.1` (#438) and `0.16.0` (#439) with corpus verification against `corpus-2026-11-23`.
- Release preflight, CI and documentation: adds the pre-tag release manifest check (#444), starts Python tests once Linux Rust finishes without blocking on Windows (#446), updates the SonarCloud coverage workflow pin (#437, #442), corrects the Tax Radar test and licence badges (#443) and adds the Rustyard listing badge to `README.md` (#441).

# v0.15.0

This release contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence.

- Indexation phrase extraction: `fadden rates` now matches WPI and GDP adjustment indexation phrases alongside CPI and AWOTE references across Commonwealth tax legislation (#434).
- Live-evidence publishing diagnostics: `publish-live-evidence.yml` distinguishes tag creation, draft release creation and numbered asset upload batch failures whilst preserving fail-closed invariants (#435).
- Release workflow and CI efficiency: bumps `release-policy` to `v0.15.1` for Windows zip extraction (#432) and skips the 6-target `release-targets` matrix on non-Rust pull requests (#433).

# v0.14.0

This release contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence.

- Stage 3A failure diagnostics: adds bounded, allowlisted failure-only diagnostic projection and artefact upload in `publish-live-evidence.yml` (#420), then ports the projector into the Rust `fadden stage3a-diagnostics` subcommand backed by 54 frozen golden parity cases and retires `tools/stage3a_diagnostics.py` (#422).
- Temporal correctness and documentation: adds a 10-question (20-outcome) offline temporal-correctness integration test in `tests/fadden_temporal_correctness.rs` and a worked `--as-at` query example and compilation-date note in `README.md` (#420).
- Register compatibility and baseline: `capture_register` and `export_live_evidence_bundles` accept both Register OData metadata labels over HTTPS whilst preserving raw response bytes and digests (#426); aligns compilation 0 of the Excise Amendment (Compliance Improvement) Act 2000 (`C2004A00707`) with the Register at 7 September 2000 and updates the `as_at` golden cases (#427).
- Consumer verification and badges: bumps the documented `aus-accounting-mcp` pin to `0.15.0` with dated verification against `corpus-2026-11-23` in `docs/build-evidence.md` (#425), publishes the verified mutation score and manual workflow (#419) and adds `deps.rs` and dependency audit badges to `README.md` (#421).
- Dependencies and CI: bumps `fancy-regex` to `0.21.0`, `rusqlite` to `0.44.0` and `jsonschema` to `0.66.1` (#423), switches `rustls` to `aws_lc_rs` with `prefer-post-quantum`, patches CodeQL and refreshes the Rust and Python locks (#428), caches release-target dependencies whilst limiting CI cache writes to `main` (#424), verifies measured SonarCloud coverage from existing CI reports (#430) and updates GitHub Actions pins and review settings (#411, #429).

# v0.13.0

This release contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence.

- Search index audit (schema 5): `fadden search build` advances the SQLite index schema from 4 to 5, adding the build-time `unmatched_citations` audit table (`missing_provision`, `repealed_or_omitted` and `unheld_act`) and `meta.unmatched_citations_count`. Existing schema 3 and 4 indexes are refused until rebuilt with `fadden search build` (#416).
- Temporal-misgrounding regression test: `tests/fadden_quick.rs` now tests `--in-force-on` and `--as-at` with 2 distinct EPUB payloads (amended current text versus historical provision text), verifying historical compilation isolation and fail-closed refusal (0 hits and no leaked current text) before `compilation_date` (#416).
- Dependencies: updates `windows-sys` from 0.61 to 0.101 and adapts `FILE_DISPOSITION_INFO.DeleteFile` in `src/fadden/live_evidence.rs` for the `BOOLEAN` binding change (#417); updates `sha2` from 0.11.1 to 0.11.3 (#413), `rustls` from 0.23.46 to 0.23.47 (#412), yanked `serde` (`serde_core`, `serde_derive`) from 1.0.229 to 1.0.230 (#415) and `coverage` from 7.17.5 to 7.18.0 (#410).

# v0.12.0

This release contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence. Every `fadden` corpus stage now runs from the Rust binary.

- Corpus binary: `capture_register`, `export_live_evidence_bundles` (#401) and `check_current` (#403) now run from the Rust `fadden` binary, completing the Rust move of all `fadden` stages. `python -m fadden <stage>` forwards every stage to `fadden` and exits 1 naming the build command when the binary is missing; capture parity runs on Linux and Windows, whilst successful export-transaction parity cases run on Windows only.
- `fadden search refs` resolves Australian tax statute, regulation and determination citations alongside `row_id` lookups, canonicalising short and long forms and refusing ambiguous, multi-provision, range, mismatched jurisdiction or unparsed inputs.
- Register amendments: `discover` selects each title's `hasCommencedUnincorporatedAmendments` flag and `finalize` publishes `has_unincorporated_amendments` in `sources.json` when present, with `docs/scope.md` carrying the title-level warning (#398).
- Fix: the Python `capture_register` promotion path now uses `renamex_np` with `RENAME_EXCL` on macOS and fails closed with `ENOTSUP` on unsupported platforms instead of replacing an empty directory (#396).
- Hot paths and cleanup: `fadden search` `build_with_rulings` replaced its quadratic title scan with a hash map lookup (cutting median build time in the measured run from 28.99 s to 13.51 s), `pii_scan` uses a hash set, `pyio::Lines::next_line` uses a forward cursor (cutting line read time from 87.71 ms to 54.30 ms) and `serde_json` updates to 1.0.157 (#407). Shared Rust helpers and test fixtures were deduplicated whilst keeping parity (#408).
- Continuous integration and tests: the extracted manifest schema check now runs as a Rust test (#402), `tests/repository/test_repo_hygiene.py` checks that `src/radar/` stays offline (#405), `cargo-audit` updates to 0.23.0 (#399) and `.github/workflows/llms.yml` runs pinned `release-policy` v0.9.0 `check-llms` (#406).

# v0.11.0

`v0.10.0` and `v0.10.1` were tagged but never published, because their release runs failed. This is the first release with binaries. It contains the corpus builder source and the `fadden` and `tax-radar-au` executables, and excludes generated legislation and live evidence.

- `fadden diff_title ROOT REGISTER_ID FROM_DATE TO_DATE` lists the sections of a whole title that were added, removed or changed between 2 dates, each with its heading and no text; `fadden diff` then shows a section's text (#391).
- Fix: the static musl executables could not promote a capture or an evidence bundle into place, because they looked up the no-replace rename at run time. They now call it directly (#395).
- Fix: on macOS a capture moved into place with a plain rename, which replaces an empty directory. It now uses the no-replace rename, as on Linux and Windows (#395).
- Fix: `fadden export_monitor_contract` refuses an output path that is another name for an input, such as the same file in a different case on a case-insensitive volume, so it no longer overwrites its own input (#395).
- Fix: `fadden dist` promotion never replaces an existing directory, empty or not (#395).
- Continuous integration: every pull request now builds and tests all 6 release targets, so a fault in one target no longer waits for a tag (#395).
- Fix: the live-evidence file check read `st_nlink` as 64 bits, but it is 32 bits on arm64 Linux, and the macOS targets had the same fault in `st_mode`, `st_dev` and `st_nlink`. It now widens each field to the width it keeps (#393).
- Continuous integration: the Rust job type-checks the 4 Unix release targets on every pull request, so a platform-width mismatch no longer waits for a tag (#393).
- Executables: the release carries `fadden` and `tax-radar-au` for Linux (musl), macOS and Windows on x86_64 and arm64, 6 targets in all. Each target's archive has its own SPDX 2.3 SBOM, and the release has one `SHA256SUMS` and one provenance bundle. Every target builds and passes `cargo test --locked` before anything is published. `README.md` shows how to install and verify one. Both executables accept `--version` (#390).
- `fadden diff ROOT REGISTER_ID SECTION FROM_DATE TO_DATE` shows what changed in one provision between 2 dates, read from the compilations the corpus already holds (#375).
- `download`, `retry13` and `quick` run in the Rust `fadden` binary; `python -m fadden <stage>` still works and runs it (#357).
- `search cite-check` finds each draft's sentence ends and lines once, so a long draft no longer takes time in the square of its length: 300 sentences went from 2.92 s to 0.025 s, with unchanged results (#374).
- Extracted manifest rows are qualified by a public JSON schema (#363).
- An empty `User-agent:` line in `robots.txt` no longer displaces the `*` group (#367).
- Continuous integration: Rust line coverage is measured in Codecov and the patch status must read 100% (#369, #370); `cargo audit` denies unsound and yanked crates on pull requests and unmaintained ones weekly (#366); the golden replay runs in parallel (#373); the Windows publication tests also run on Linux through a ctypes fake (#365).
- Documentation: `BUILD.md` and `docs/build-evidence.md` give the search build's time and size from a full build of 27 November 2026 (#368, #384).

# v0.10.1

`v0.10.0` was tagged but never published: its `aarch64-unknown-linux-musl` executable did not compile, so the release made nothing. Its changes are listed under `v0.11.0`.

# v0.10.0

This candidate contains the corpus builder source and, for the first time, the `fadden` and `tax-radar-au` executables. It excludes generated legislation and live evidence. Its changes are listed under `v0.11.0`.

# v0.9.0

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- `state --source tas --out NEW_DIR` writes a corpus root of section rows from the Tasmanian Legislation website's whole-title XML for 6 reviewed revenue Acts: the Duties Act 2001, Land Tax Act 2000, Land Tax Rating Act 2000, Payroll Tax Act 2008, Taxation Administration Act 1997 and First Home Owner Grant Act 2000. It reads the website's own XML vocabulary, leaves out the amendment history between provisions and carries the website's copyright notice and changed-material attribution on every row. `search build` indexes such a root, and `search query`, `define` and `refs` read the index only with `--source tas`. Commonwealth and Queensland output is unchanged (#352).
- `docs/scope.md` records the live-checked machine-readable formats for Western Australia (Word 11 XSLT HTML `mrdoc_<id>.htm`, DOCX and PDF; no whole-title XML) and South Australia (Authorised PDF `.auth.pdf` and unauthorised RTF `.un.rtf` only; no XML or HTML full text), and `tests/fadden_search.rs` splits the `refs` and `define --follow` text-mode truncation boundary assertions (#355).
- Workflows and dependencies: `release-policy` pins advance to `v0.5.0` (`d7039efe`) in the attribution and VirusTotal workflows, and `ci.yml` bumps `taiki-e/install-action` to `v2.90.8` with `cargo-deny` `0.22.0` (#354).

# v0.8.0

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- `search refs --json` adds `text`, `register_page` and `source_url` to the row asked about, to each row it cites and to each row citing it; `define --follow` adds them to each row a definition reaches; `quote` adds the row's `text`, `register_page` and `source_url`; and `cite-check --json` adds `register_page`, `source_url` and the `text` of the one row a section citation reached. Text output is unchanged; a long `refs --json` report reaches the `--max-chars` cap sooner and marks the rows it withholds.
- `state --source qld --out NEW_DIR` writes a corpus root of section rows from the Queensland Legislation website's whole-title XML for 7 reviewed revenue titles: the Duties, Land Tax and Payroll Tax Acts and their regulations, and the First Home Owner Grant and Other Home Owner Grants Act 2000. It reads robots.txt first, sends one request at a time with a 5-second pause, carries the register's attribution, copyright notice and disclaimer, and writes nothing unless every title arrives under the name it expects. `search build` indexes such a root, and `search query`, `define` and `refs` read the index only with `--source qld`; without it, and with a Commonwealth index, nothing changes.
- `search define --json` prints a first line with `"defined": false` when the term has no definition of its own in the index, or in the `--title` Act, with a count of the longer terms beginning with it that follow. Text output says when the terms listed only begin with the one asked for. A run that defines the term is unchanged.
- `search query`, `search define` and `search refs` take `--limit` and `--max-chars` caps on what they print, by default 10, 20 or 100 rows and 20,000 characters of JSON, and mark any rows they withhold with `[truncated]` in text or a `truncated` object in JSON. `--max-chars` accepts 1,000 to 100,000. Output under both caps is unchanged; larger output is now cut, with the marker.
- `search refs` and `search define --follow` bind a title named after the last item of a list to every item in it, so each of `subsections 6(1) and (4) and 6BA(5) and section 94L of the Income Tax Assessment Act 1936` cites the ITAA 1936, not the citing title. A singular or modal verb straight after the title, as in `section 6 and section 7 of the X Act applies`, marks the last item as a clause of its own, so the earlier items keep the citing title. On the `corpus-2026-11-18` snapshot, references resolved to another held title rise from 3,607 to 3,708 and the index holds 32,522 references, up from 32,463. Rebuild a local index with `search build` to pick them up; the corpus itself is unchanged.
- `search define` and `search refs --terms` read defined terms of up to 30 words, up from 15, so entries such as `debit value, of a superannuation interest ...` in ITAA 1997 s 995-1 are no longer skipped. On the `corpus-2026-11-18` snapshot the index holds 3,843 definitions, up from 3,825, and unresolved asterisks fall from 2,075 to 2,043 in the ITAA 1997 and from 223 to 195 in the TAA 1953 (`docs/build-evidence.md`).
- `search define` and `search refs --terms` read dictionary entries that have no defining verb, such as `head company:` before its paragraphs, `IRU is ...` and `market value has a meaning affected by Subdivision 960-S`. On the `corpus-2026-11-18` snapshot the index holds 3,825 definitions, up from 3,678, and unresolved asterisks in the ITAA 1997 fall from 4,972 to 2,075 (`docs/build-evidence.md`). Rebuild a local index with `search build` to pick them up; the corpus itself is unchanged.
- `search define --follow` lists the provisions each definition cites, with the rows they reach, so the GST Act's `taxable supply` reaches sections 9-5, 78-50, 84-5 and 105-5. `search refs --terms` lists the asterisked defined terms a row uses and where each is defined, reading where each term ends from the title's own definitions (the ITAA 1997's for Schedule 1 to the TAA 1953). Both read the existing index; no rebuild is needed. Coverage is measured in `docs/build-evidence.md`.
- `search query` also matches other English forms of each word, so `taxable supplies` reaches `taxable supply`. Rows holding the words as typed are favoured; a row only a word form matched is marked `*` in text and `stemmed: true` in JSON. `--exact` keeps the earlier exact-only search; `--stem` is unchanged. Measured in `docs/build-evidence.md`: base-form top-five hits stay at 21 of 32, and inflected top-ten hits rise from 1 to 7 of 14.
- `versions --in-force-on` falls back to a filtered history request when the Register's first history page cannot reach the requested date, and refuses failed, incomplete or ambiguous lookups before replacing the manifest (#327).
- `quick --in-force-on` retains genuine historical compilation omissions per requested date in `sources.json`, including dates with no separate compilation folder, and `dist` preserves and validates those omission records (#329).
- `dist` and `dist_verify` scan decoded JSON and JSONL text of rulings runs, excluding machine counts and 64-character hex digests from phone-pattern matching whilst still scanning every other member (#335).
- `rulings` strips markup from `DC.Title`, trims titles containing `DCTERMS.description` where that description ends, and refuses (and `dist` leaves out) titles still holding `<` or `>` or running past 400 characters (#336).
- `llms.txt` and `README.md` route to the `corpus-2026-11-23` snapshot (#341).
- Dependencies and builds: `rusqlite` 0.42.0 (#325), `fancy-regex` 0.20.2 (#324), `ruff` 0.17.4 (#322); release Cargo builds enable `strip = true`, and `deny.toml` checks crate licences and sources (#338).
- Relicensed Ryan Duguid's original work under Apache-2.0. Earlier releases keep their original terms.

# v0.7.0

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- `quick --in-force-on` takes any date as `YYYY-MM-DD`, where it took only a 1 July, and holds each preset Act's compilation in force on that date: the one starting on or before it and ending after it, so on the day one compilation ends the one starting that day applies. Compilations do not start only on 1 July: the Income Tax Assessment Act 1997's newest 3 started on 1 July, 27 August and 1 October 2026. A date that is not a valid `YYYY-MM-DD` is refused with its reason before anything is fetched.
- `rulings_targets FEED --out TARGETS.json` writes a `rulings` target list from an ATO Legal Database RSS feed, such as 'ATO - All Rulings and Determinations', from a saved copy or one fetch of its URL. It lists, in the feed's order and up to 100, each docid in a family `rulings` accepts, and prints each item it refuses (a draft, another family, a repeat or one past the cap) with its reason. An item whose link it cannot read is printed as malformed and makes it exit 1 after writing the rest; a feed whose items cannot be told apart, or with a namespace-prefixed item tag, writes nothing.

# v0.6.0

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- `rulings` reads a page that declares UTF-8 but holds single Windows-1252 bytes, as PCG 2021/4 does, where it refused it as not UTF-8. Each such byte is read as Windows-1252, the manifest records the count in the document's `windows_1252_bytes` and the run prints a `transcoded` line. A byte Windows-1252 leaves undefined or a UTF-16 byte order mark is still refused.
- `dist` publishes each `rulings` run under the corpus's `rulings/<run>/` to `dist/rulings/<run>/`: its rows, manifest and reuse notice, without the raw pages, and `rulings/sources.json` with each file's SHA-256. A document the ATO's copyright notice does not cover (another family, a page that did not print the notice, a label its docid contradicts, or text carrying a copyright notice of its own), and any edited version of private advice, is left out and listed in the manifest and `REMOVED.md`; a row holding a contact or a name beside a registration number stops `dist`. `LICENCE-NOTICE.md` gains an `ATO rulings` section quoting the notice, and `dist_verify` adds 7 checks. A corpus without `rulings/` publishes as before (`docs/rulings.md`, 'Publishing a run'; #313).
- `rulings` labels Law Companion Rulings (`COG/LCR...`) as `Law Companion Ruling`, where it used `Practical Compliance Guideline`, and accepts GST determinations under `GSD` as `Goods and Services Tax Determination`, the Legal Database's name for them. `aus-accounting-mcp` 0.9.0 does not yet know either label and refuses a run that holds one (#313).
- `quick --in-force-on YYYY-07-01`, repeatable, also holds each preset Act's compilation in force on that 1 July under `compilations/<date>/`, for answers about past income years, and `versions --in-force-on YYYY-MM-DD` resolves those versions. A title with nothing earlier to fetch is listed with its reason and left out. The build stops before publishing if a date lacks rows for a title it fetched or 2 compilations of a title have overlapping windows. The search index, `finalize` and `as_at` read only the current compilations. `versions` now refuses arguments it used to ignore. Without the option the build is unchanged (#305).
- `dist` carries each date's `markdown/` to `dist/compilations/<date>/` with a `sources.json` giving each compilation's source, window, retrieval date and file digests, and lists the titles it leaves out; `dist_verify` adds 8 checks on them. `quick` treats an open and a closed window from the same start as an overlap, where it raised `TypeError` (#307).
- The privacy checks in `dist` and `dist_verify` read every decoded string and number in a row, keys and nested values included, so a JSON escape cannot hide a contact or a name beside a registration number. `dist` refuses a title with no rows and a listed title name that holds either. `as_at` accepts a compilation superseded on the day it starts, which holds no date (#308).
- The contact scan also reads each text with HTML character references decoded and NFKC-normalised, so a full-width `@`, full-width digits or a reference such as `&#64;` no longer hides an email address or phone number wherever the scan runs, `dist` and `dist_verify` included (#309).
- The contact scan also reads each text with invisible characters removed, then with controls removed too, and as it displays: in bidirectional order, with a non-breaking hyphen, figure dash, en dash or minus sign read as `-`. A zero-width space, soft hyphen, NUL from a JSON escape, a contact written backwards after a right-to-left override or a phone number with non-breaking hyphens no longer hides an email address, phone number or TFN from the scan, `dist` or `dist_verify`; a text that reads as a contact only these ways now fails them until reviewed. It does not find a contact broken by a character that shows as a gap or split across 2 strings (`docs/scope.md`). New dependency: `unicode-bidi` 0.3.18 (#311).
- `probe13` no longer falls back to a version that starts after the current one, which gave the root row a window ending before it began (#306).
- CI runs the samples demo on a debug build; pull requests skip the release compile, which pushes to `main` still run (#304).

# v0.5.0

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- `search cite-check INDEX DRAFT` checks a draft's legislation citations against a build: each is `resolved`, `assumed` or `not_held`, with the nearest held sections for a provision the build lacks. It grades a quotation in a citation's sentence as `exact`, `normalised`, `partial` or `none` (#270, #286). It does not check citations of rulings. `docs/build-evidence.md` adds a 46-query retrieval baseline on real law (#270).
- `search quote INDEX ROW_ID QUOTATION` grades one quotation against a chosen row by the `cite-check` rules (#286).
- `search build --rulings RUN_DIR` indexes each rulings run's references to a section, Division or Subdivision named with its Act, and `search refs` lists them under `cited_by_rulings` with each paragraph's withdrawal status. The build refuses a run whose `rulings.jsonl` does not match its `manifest.json`. Without `--rulings` the index holds no rulings tables (#286).
- `authorities` exports a build, and optionally a rulings run, as the closed list for DrDebits' `gate --authorities` (`BUILD.md`, 'Exporting an authorities list').
- `--as-at DATE` on `search query`, `define` and `cite-check` answers only from titles whose status on that date is `captured` and refuses the rest by name. No superseded text is held (#284).
- `quick --out FOLDER` fetches, builds and indexes 9 principal Acts from the Register in one command and prints the `AUS_ACCOUNTING_CORPUS_ROOT` setting; `finalize --preset` marks such a build (#284).
- `search query --stem` adds English word-form matches, marked as stemmed; exact search stays the default. Every `search build` now also fills the stemmed index, so an index differs from one built by 0.4.0 (#285).
- A re-run that reuses a cached EPUB records the compilation's resolved Register ID, where it copied the cached file's sidecar and could record `null` or another compilation's ID (#258).
- `witness` compares a fixed sample of titles' EPUB sections with the Register's Word rendition (#256). `search refs` resolves ITAA 1997, ITAA 1936, TAA 1953, GST Act and FBTAA 1986 through a closed table (#264), and `query` ranks current titles above superseded ones (#246).
- `discover` adds 3 Acts no tax keyword reaches from a reviewed list: the Major Bank Levy Act 2017, the Product Grants and Benefits Administration Act 2000 and the Venture Capital Act 2002. It stops if a listed title is no longer an in-force principal Act (`docs/scope.md`).
- `dist` keeps custom distribution notices and supports verified corpus snapshots; the first, `corpus-2026-11-11`, is a separate release (#292).
- v0.5.0 uses the [Ryan Duguid Public Attribution Licence 1.0](https://github.com/ryanduguid/PaulGoodman/blob/v0.5.0/LICENSE), the FSL-1.1-ALv2 text with a public attribution condition; earlier releases keep their licences (#267).
- `compare_builds` refuses a sections.jsonl row that repeats a JSON member at any depth, names another title, holds a container, section or heading that is neither text nor null (a lone surrogate counts as neither), holds a lone surrogate anywhere in its compilation number or date, or comes from a different compilation from the title's first row, and its text report lists the titles present in only one build. For such inputs it departs on purpose from the output of the Python stage at 43b5e0c.
- Dependencies: rustix 1.1.6 for RUSTSEC-2026-0486 (#299); the fuzz workspace uses the patched SQLite (#289).
- The release workflow is pinned to release-policy `ca5492b` (#281).

Known issues:

- `rulings` labels Law Companion Rulings, which the ATO lists under `COG`, as Practical Compliance Guidelines, and does not capture GST determinations, listed under `GSD` (`docs/rulings.md`).
- A `fadden` stage holds its output until it exits, so a long stage shows no progress, and a panic or Ctrl+C loses what it would have printed.

# v0.4.0

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- `discover` refuses to replace `titles_all.json` and `titles_principal.json` when the new list is missing any principal title or more than 1 in 20 of the titles the earlier `titles_all.json` held: it exits 1, names the missing ids and leaves both files unchanged. A smaller loss is printed. `--accept-missing` overrides and prints the accepted ids. Unknown arguments are now refused with argparse's usage error, where they were ignored (#235).
- Relicensed from Apache-2.0 to FSL-1.1-ALv2 (Functional Source License, with Apache-2.0 as the future licence). Released versions keep their licence (#228).
- Breaking: a finalised corpus no longer carries the builder's Python scripts in `build/`. `finalize` writes `build/build-record.json` instead (BUILD.md, "The build record": the run's time, the program's version and SHA-256, the size and SHA-256 of every file it read, and the shipped checker's digests, with unknown provenance recorded as `null` and a reason) and README.md gains a "Build record" section. It still copies `check_current.py`, `corpus_paths.py` and `http_fetch.py` to the corpus root. It refuses, before writing anything, a `build/` holding `discover.py`, `versions.py`, `download.py`, `extract.py` or `finalize.py` from an earlier run. Re-run stages from a source checkout (#224).
- `capture_register` removes only a staging directory it created, so a name that already existed is left alone (cleanup still trusts the output parent and its ancestors: an account that can write there could replace the directory between its creation and cleanup), and on Linux it promotes the capture with `renameat2(RENAME_NOREPLACE)`, refusing where the C library lacks it, so an empty directory that appears at the destination is never replaced. `export_live_evidence_bundles` gives Windows the UTF-16 length of each capture path component, so a component holding a character outside the Basic Multilingual Plane no longer stops the export. The Python stages and the binary change together (#224).
- Breaking: the review queue is a standalone Rust binary, `tax-radar-au` 1.0.0, built with `cargo build --locked --release`. Its commands, options, exit statuses, stdout and stderr lines, output file bytes (CRLF on Windows), digests and argparse usage and error text match the Python radar at 43b5e0c. The `tax_radar_au` import package, its `sample_path` helper and the wheel's console script are removed; the samples moved to `samples/`. The Python wheel carries the corpus builder only (#224).
- Documented differences from the Python radar:
  - stdout and stderr are always UTF-8. Python on a non-UTF-8 Windows code page printed an unencodable `--out` path backslash-escaped with a note on stderr; Python 3.15's UTF-8 mode behaves like the binary.
  - `rulings` fetches with its own HTTP client, a port of the `urllib.request` and `http.client` code it used: the request it sends, redirects, environment proxies, response framing and the exception names it reports match. It checks certificates with rustls against the operating system's store, where Python used OpenSSL with the system's root certificates. It does not read the Windows Internet Settings or macOS System Configuration proxy, which Python used when no proxy variable was set (set `HTTPS_PROXY` instead); a redirect or proxy to an FTP, file or data URL fails as `URLError`; and a non-ASCII host name is not IDNA-encoded.
  - `dist_verify` still exits 2 when the checks could not run, but prints only the traceback's last line where Python printed it whole.
  - `dist_verify` lists unapproved contact findings in its FAIL detail sorted by title and digest; Python listed them in set order, which follows string hashes and varied from run to run. Where two values that cannot be ordered meet in a sort (a non-string collection beside string ones), the TypeError can name the two types in the other order, as Python's own runs could.
  - An argument that is not valid Unicode (possible on Windows) is refused with `tax-radar-au: blocked: every argument must be valid Unicode.` and exit 2, where Python accepted it and failed later on the path.
  - Resolving an output path whose existing component cannot be opened (access denied, sharing violation) keeps that component's letter case as given; Python asked Windows for its stored name.
- The `as_at`, `compare_builds`, `discover`, `dist`, `dist_verify`, `export_monitor_contract`, `export_publication_bundles`, `extract`, `finalize`, `pii_scan`, `pii_scan2`, `probe13`, `rates`, `rulings`, `search` and `versions` corpus stages are the Rust `fadden` binary. Their Python modules `fadden/discover.py`, `versions.py`, `extract.py` and `finalize.py` are removed, with the Python tests of their internals. The publication export reads its inputs through the radar's snapshot loader, so `fadden/source_snapshot.py` is removed. The privacy patterns they share are `src/fadden/pii.rs`; `fadden/pii_patterns.py` is removed, and the fuzzing workflow runs a cargo-fuzz target on nightly Rust instead of the Atheris one. `python -m fadden` runs it with the same arguments, and it keeps their command lines, output bytes and exit statuses. Documented differences:
  - An exception the Python stage did not catch printed a traceback; the binary prints only its last line, with the same exit status 1.
  - A search index records the bundled SQLite's version (3.53.2) in its file header, so the file differs from Python's in those 4 header bytes only.
  - An argument that is not valid Unicode (possible on Windows) is refused with `fadden: every argument must be valid Unicode.` and exit 2, as the radar does.
  - A file or directory name that is not valid Unicode (bytes that are not UTF-8 on Linux, a lone surrogate on Windows) in a tree a stage lists stops the stage with `ValueError: file name is not valid Unicode: '<path>'`, exit 1, or exit 2 from `dist_verify`. Python carried such a name through as a surrogate-escaped string. The exception is the stale-title refusal in `finalize`, `rates` and `search`, which names such an entry as Python does (each unpaired surrogate written `\udXXX`).
  - When an observation fact carries several fields its state requires to be null, `export_monitor_contract` names the first alphabetically; Python named one in set order, which followed string hashes.
  - Without a `VERSION` file beside the package, `export_publication_bundles` looks for the installed distribution's metadata in that directory only, where Python's `importlib.metadata` searched every `sys.path` entry. Within that directory it reads the metadata as `importlib.metadata` does: a `.dist-info` before an `.egg-info`, the `Version` header in any letter case and its value unaltered.
  - A Python stage interrupted with Ctrl+C ran its recovery; the binary stops at once. For `export_monitor_contract` the publisher lock and any `.bak` files then stay for operator recovery, as after a failed rollback.
  - `export_monitor_contract` keeps writing its lock token after a short write, where Python made one `os.write` call and could leave a truncated token. A write error part way through still leaves the bytes written so far if the lock then cannot be removed. A failure to close a lock, staged or bundle file once its bytes are written is not reported; Python would have reported it.
- The `fadden` binary also carries `capture_register` and `export_live_evidence_bundles`, verified against the Python stages, which `python -m fadden` and the publication workflow still run. Their new directories get the private DACL CPython 3.13 and later give `os.mkdir(path, 0o700)` on Windows. Documented differences:
  - A Register response nested more than 1,000 levels deep is recorded as `INVALID_ODATA_SHAPE` without the rest of its syntax being checked; Python parsed it to its C-stack limit, so a later syntax error or duplicate member made it `INVALID_JSON`, and past that limit it raised `RecursionError`.
  - Timestamp offsets follow CPython 3.15, which refuses offset minutes past 59 that 3.14 accepted.
  - Interrupted with Ctrl+C, the binary stops at once; a capture's staging directory, or a live export's staging directory and its held files, stay behind for removal, where Python ran its cleanup.
  - The HTTP client allows 90 seconds for each address tried, each socket read and the whole TLS handshake, as Python's socket timeout does, and 90 seconds for each socket write, where Python gave sending the request one 90-second limit.
  - When closing one of the live export's pinned capture directories fails, the binary still closes the others; Python left them open until it exited. On Linux a failed close of a pinned descriptor is not reported.
- JSON nested more than 1,000 levels deep raises `RecursionError: maximum recursion depth exceeded while decoding a JSON array from a unicode string` (or `object`). CPython 3.15 raises it only where its C stack runs low, above 13,000 levels on Windows, and words the message by the stack used.
  - Writing indented JSON stops at the nesting where Python's encoder reaches its recursion limit under `python -m fadden` (about 990 containers, by stage), with the same `RecursionError` and notes, and leaves the part Python wrote. Python started another way, with more or fewer frames below the stage, stops at another depth.
  - Sorts follow CPython 3.15. Where 64 or more items include values that do not order (or NaNs), CPython 3.14 forms its runs differently and can meet a different pair of types, or leave NaNs elsewhere, as 3.14 and 3.15 differ from each other.
- A `search` stage builds a local SQLite FTS5 index over a finished corpus after checking every row against `sources.json`, and answers `query`, `define` and `refs` from it (#202). It records a decimal citation label only when the label is complete.
- `rulings` gives each row, and the manifest's document record, a `withdrawal_status` (`NOTICE_PRESENT` when paragraphs follow a Notice of Withdrawal heading, otherwise `UNKNOWN`) and the extracted `withdrawal_notice`. `UNKNOWN` does not establish that a ruling is current (#208).
- `publish-live-evidence.yml` fails closed when a live-evidence tag, draft or release already exists, where it reused them (#217), and `approve-live-evidence.yml` publishes a draft only when every asset's bytes match the producer's artifact attestation (#218).
- This release contains builder source only, without a corpus or live evidence.

# v0.3.0

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- Breaking: the builder and radar require Python 3.14 or later; 0.2.1 remains the last release for Python 3.11 to 3.13 (#166).
- Licence: Apache-2.0 replaces MIT for the code, with a `NOTICE` file whose attribution anyone redistributing the code or a derivative must keep (#179). Releases before 0.3.0 stay under MIT.
- A `compare_builds` stage lists the sections added, removed and changed between two local builds, title by title, and the titles present in only one of them (#170).
- Stage 2 resolves up to eight principal titles in each paced request, keeps record order, and falls back to single-title requests when batching is unavailable. A malformed response or unresolved title leaves `acts_resolved.json` unchanged (#175).
- EPUB tables keep source-cell columns under `rowspan`, overlapping row groups are refused, and the parser checks expanded, buffered and padded allocations against its limits (#178).
- The dot-leader pattern in title extraction no longer backtracks (#192).
- The release also carries its signed provenance bundle, `au-tax-legislation-corpus-builder-0.3.0.intoto.jsonl` (#191).
- This release contains builder source only, without a corpus or live evidence.

# v0.2.1

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- No v0.2.0 release exists. The v0.2.0 tag (5 October 2026) stopped at the release preflight because the release workflow listed its Python 3.11 check twice; it now lists it once, and a test refuses a repeated check. 0.2.1 carries every change below.
- Breaking: the builder and radar require Python 3.11 or later; 0.1.7 remains the last release for Python 3.10 (#162).
- An `as_at` stage checks a compilation's point in time, each row carries its compilation window, and a literal quotation check compares quoted text with the source (#154).
- Archive and table extraction are bounded, Register identities and timestamps are validated, and existing corpus and radar outputs survive a failed staging or promotion (#159).
- The radar keeps its input files when an output path names one of them, directly or through a link (#149), bounds its companion reads and rejects control characters in profile labels (#150), and reports a non-string observation schema version as blocked input with exit 2 (#155).
- The extractor treats a valueless `class` attribute as empty instead of stopping (#161), and the rulings fetch closes HTTP error responses before retrying (#160).
- CodeQL runs from a repository workflow so a release can require it (#152).
- This release contains builder source only, without a corpus or live evidence.

# v0.1.7

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- A rulings stage collects ATO Legal Database documents into a collection of their own (#139).
- Rate rows carry their provenance, discovery reads the Register's status before anything else, and the guides and labels are corrected (#114).
- A rebuild refuses titles the list no longer names instead of carrying them forward, the PII scan no longer takes decimal rate factors for phone numbers, five licence-restricted standards stay out of distributions, and a failed first build rolls back without discarding complete new downloads (#144).
- Corpus content is preserved and evidence publication requires review (#132); draft publication is retry-safe and title lists are written atomically (#118); a failed check is reported apart from a verifier that could not run (#119).
- Live-evidence tagging and publication run in a protected environment (#143), and a builder release now requires the mandatory `main` checks to have passed for its commit (#131).
- The radar gains an exposure command for pseudonymous client profiles (#145).
- This release contains builder source only, without a corpus or live evidence.

# v0.1.6

This candidate contains the corpus builder source. It excludes generated legislation and live evidence.

- Display the full queue digest and reject Markdown companions that differ from the JSON rendering.
- Record per-title EPUB metadata failures before refusing manifest publication.
- Validate the required PII summary before replacing publication artefacts.
- This release contains builder source only, without a corpus or live evidence.

# v0.1.5

This is a release of the corpus builder, not a prebuilt legislation corpus.

The `v0.1.4` tag was pushed on 7 September 2026 and its release preflight
failed before anything was published, so that tag carries no GitHub release.
A pushed tag is never moved, so `v0.1.5` is the same tree plus the fix.

Changes since `v0.1.3`:

- The release-policy preflight runs unittest discovery over the whole `tests`
  tree on a runner without pytest, and since the tax-radar-au merge that tree
  holds a pytest-only radar suite. `tests/radar/__init__.py` now withholds
  that package from unittest discovery, and a corpus test re-runs the
  preflight discovery with pytest hidden so it stays that way.
- The release workflow calls the shared release-policy archive workflow,
  pinned to a commit reachable from that repository's `main`
  (`99a6314`), after 2 repoints that followed release-policy's history
  rewrite. Dependabot no longer proposes bumps to that pin; the pin moves
  only through a reviewed change. `setup-uv` is pinned by commit, the
  evidence publisher runs without a cache, and every workflow carries a
  concurrency group and a job timeout.
- A repealed row that the Register still lists as current is recorded as no
  longer in force; `C2004A00982` is re-resolved against current Register
  metadata; `observed_at` is read without PowerShell datetime coercion; the
  distribution figures and stale documentation are corrected, raw HTML in
  radar Markdown is escaped, and the affected test paths are repaired.
- Documentation states the source-only package lifecycle, names GitHub
  Releases as the canonical release history and says what a release carries,
  adds cross-runtime contributor guidance for the corpus, and leads with a
  synthetic change-review export.

# v0.1.3

This is a release of the corpus builder, not a prebuilt legislation corpus.

First release cut from the repository's current history, restoring the full
verification story (`gh release verify` and `gh attestation verify`) that the
history rewrite broke for v0.1.1 and v0.1.2.

- `python -m fadden <stage>` works from a source checkout: the dispatcher puts
  the package directory on `sys.path` so the stages' flat imports resolve, and
  a forwarded retrieval date now reaches `extract`. A real-import test over
  every stage guards the entry point.
- BUILD.md documents the mandatory PII scan stages and no longer claims the
  source checkout ships the regenerated intermediates.
- RELEASING.md and the sibling references use the current repository names;
  the release workflow and its pinning test point at reachable
  release-policy history; `tools/build_release_archives.py` is synchronised
  with the shared script the release actually runs.

# v0.1.2

This is a release of the corpus builder, not a prebuilt legislation corpus.

Changes since `v0.1.1`:

- apply both privacy predicates to every declared title representation: Markdown, optional endnotes and JSONL
- reject undeclared title files, nested directories, invalid UTF-8, binary control data, symbolic links, junctions and other Windows reparse points
- make TFNs permanently non-allowlistable and reject allowlist reasons that contain a raw contact identifier
- turn malformed JSON, rate records and manipulated manifest paths into named publication failures rather than tracebacks
- derive and verify README and distribution-index counts independently from the validated output.

The corrected builder passed 112 tests and 2 complete builds from the public
4 August 2026 source snapshot. Both builds produced the same validated 2,105-file
distribution: 934 redistributed titles and 21,596 rows, that snapshot's 946
titles and 21,784 rows less the 12 titles `pii_flagged.json` names. Those 12
titles hold 188 rows between them, of which 169 are recorded as naming private
individuals. The build drops a flagged title whole rather than row by row, so
all 188 of its rows leave the distribution, not only the 169.
Those figures describe that validation run, not a promise that the underlying
legislation remains current after the snapshot date.

No downloaded EPUB, extracted legislation, corpus output or client data is included. Rebuild from the Federal Register of Legislation under the controls in `BUILD.md` and review the resulting licence notice before redistribution.
