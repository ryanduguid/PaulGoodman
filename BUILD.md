# Rebuilding this corpus

In a source checkout, run `python -m fadden <stage>` from the repository root.
Each stage resolves paths from its own module file under `fadden/`, so the
intermediate JSON files beside those modules are both the inputs and the
outputs of the pipeline. Derived corpus files are written below `./corpus/`.

The builder does not accept an environment-selected output root. To build at a
different location, use a source checkout there. A completed corpus does not
carry the builder: its `build/` holds `build-record.json` (see "The build
record" under "Running the pipeline"), and stages are re-run from a source
checkout. Corpora finalised before the Rust port carry the Python stage scripts
in `build/`, and `finalize` refuses to publish beside them. The stages and their
order are under [Running the pipeline](#running-the-pipeline).

## One-command preset build

`python -m fadden quick --out <folder>` takes an absent or empty folder to a searchable build of 9 principal Acts, on the machine that runs it. It is the shortest route from nothing to a `search_tax_legislation` hit: nothing is downloaded from this project. A corpus reaches a release only as a verified `dist` snapshot, on the conditions in `RELEASING.md`.

```bash
python -m fadden quick --out ../tax-law
```

The preset is the 8 principal Acts the MCP server ranks first, then the *Superannuation Industry (Supervision) Act 1993*: the ITAA 1997, ITAA 1936, GST Act, TAA 1953, FBTAA 1986, *Superannuation Guarantee (Administration) Act 1992*, *Income Tax (Transitional Provisions) Act 1997* and *Income Tax Rates Act 1986*.

The command runs `versions`, `download`, `probe13` and `retry13` when a title has no published document for its current version, `extract`, `pii_scan`, `pii_scan2`, `finalize --preset` and `search build`, with `build/` as their module directory, so the fetches are those stages' own, at the Crawl-delay. The stages run in a sibling `<folder>.building`. The command then checks that each of the 9 Acts holds indexed rows and that a query gets a hit, moves the build to the folder by rename, and prints the hit, the elapsed time and `AUS_ACCOUNTING_CORPUS_ROOT=<folder>`. A step that fails exits 1 and leaves the folder untouched; the partial build stays in `<folder>.building`, and the next run refuses until you remove it. The build covers this preset only: it holds no instruments, and a 'no match' from it says nothing about the other titles. `--preset` makes `finalize` describe the selection as this named list in the README and in `sources.json`'s `selection`, rather than as the keyword search `discover` runs.

One run took 116 seconds on 6 November 2026; [build evidence](docs/build-evidence.md#one-command-preset-build) gives the machine and what it built.

### Earlier compilations

`--in-force-on YYYY-MM-DD`, repeatable, also holds each preset Act's compilation in force on that date, for a consumer that answers for a past date or income year. The Register API gives each version a `start` and an `end` ('The start date of the version of the title', 'The end date of the version of the title', its OpenAPI `Version` schema, read 17 November 2026), and a version's `end`, when not null, is the next version's start, so the compilation in force on a date is the one that starts on or before it and ends after it, and on the day one compilation ends, the one starting that day applies. Compilations do not start only on 1 July: on 17 November 2026 the Income Tax Assessment Act 1997's newest 3 compilations started on 1 July, 27 August and 1 October 2026. A date that is not a valid `YYYY-MM-DD` is refused with its reason before anything is fetched. Without the option the build is unchanged. After the checked build, for each date in order, the command lays out `compilations/<date>/build/` as it laid out `build/`, runs `versions --in-force-on <date>`, then `download`, `extract`, `pii_scan` and `pii_scan2` there, so the date's corpus is `compilations/<date>/markdown/<register id>/sections.jsonl` in the root's row format, with its EPUBs in `compilations/<date>/epub/`. A compilation the root or an earlier date already holds is not fetched again, and a date left with nothing to fetch gets no folder. Root `sources.json` records the requested dates and each genuine omission in `historical_omissions`, even when a date has no folder. It gives the Register title ID and the lookup reason. A compilation already fetched for another date needs no duplicate entry. A failed or incomplete resolution cannot be recorded as an omission. The folder does not appear if a date lacks rows for a title it fetched or 2 compilations of a title have overlapping windows, so a reader never finds 2 compilations covering one date. Each date needs one history request per Act. If the first page cannot reach the date, a second request filters the entire history to the requested in-force window. Failed or ambiguous lookups stop the build. Each history request is followed by a 1.5-second pause, and `download` applies the Crawl-delay after each compilation it fetches. `finalize`, `search build` and the `as_at` stage read only the root: the index holds no earlier compilation, and only a consumer that reads `compilations/` answers from it ([scope](docs/scope.md#earlier-compilations)). `dist` carries each date's `markdown/` to `dist/compilations/<date>/`, leaving its `build/` and `epub/` behind, with a `sources.json` giving each compilation's source, window, retrieval date and file digests; the titles `dist` removes from the root, those the date's own `pii_scan` flagged and those under a restrictive copyright notice are left out and listed there. `dist_verify` then refuses a date `sources.json` does not list, a file not listed or changed since, a date without `markdown/`, a row whose window differs from its listing, and 2 windows of a title that overlap.

`diff ROOT REGISTER_ID SECTION FROM_DATE TO_DATE` reads the root's `markdown/<id>/sections.jsonl` and each `compilations/<date>/markdown/<id>/sections.jsonl`, a `quick` output or a `dist` alike, and takes each compilation's window from its rows: in force from `compilation_date` until `superseded_from`, and for the current compilation, which has none, only up to its `retrieved` date, since a later amendment may have started since. For each date it names the compilation in force and the section's `row_id`, then prints the heading if it changed and the section's changed lines, marked `-` and `+`, with 2 unchanged lines either side and `...` for the rest; `--json` prints one object with both sides, every compilation held and every line. A section absent from one compilation is shown whole as added or removed. When both dates fall in one compilation it prints no diff: it says the corpus holds no other compilation between them and lists the windows it holds. It exits 1, naming the reason, for a date no held compilation covers (listing the windows held), dates out of order, a title or section in neither compilation, a section label the compilation repeats, 2 held windows that overlap, 2 copies of one compilation whose rows are not identical, rows of one file that disagree on `superseded_from` or `retrieved`, a dated folder's compilation without `superseded_from` and a row without a valid window. The section label is matched as the build writes it (`104-10`, not `s 104-10`). Like `compare_builds`, it compares the derived reading view, not the authorised text: a changed line is no finding about the amendment's legal effect or its application date.

`diff_title ROOT REGISTER_ID FROM_DATE TO_DATE` resolves the 2 dates exactly as `diff` does and refuses what it refuses (a bad or out-of-order date, an unknown title, a date no held compilation covers, overlapping windows, unequal copies), then lists the sections added, removed and changed between the 2 compilations: each with its section label, heading and any container, in the title's own order, and no text. A section is changed when its text or its heading differs, the test `compare_builds` applies, matched on container and section label, a repeated label by position, so a section that moved or whose container was retitled is listed as removed and added where `diff` matches the label alone and shows it unchanged. The text form ends with a count line, then a note naming any label listed as both removed and added; `--json` prints one object with `register_id`, `from`, `to`, `same_compilation`, `held`, the 3 lists and `moved_candidates`, those labels. When both dates fall in one compilation it says so, as `diff` does, and the lists are empty. Run `diff` on a section for its text.

## Exporting monitor inputs

After the `finalize` stage has written a completed `sources.json`, a separately
collected fabricated or reviewed observation-facts document can be projected
by the `export_monitor_contract` stage (`src/fadden/monitor_contract.rs` in the `fadden` binary) for `tax-radar-au` (formerly `au_tax_change_impact_monitor`) without
giving that project access to this build tree:

```bash
python -m fadden export_monitor_contract -- corpus/sources.json observation-facts.json --out monitor-input
```

The facts document may use `au-tax-register-observation-facts.v1`, v2 or v3. The command
writes the deterministic, exact monitor inputs `monitor-baseline.json` and
`register-observation.json` with duplicate-member, control-character and
resolved input/output-collision checks. Existing output names must be ordinary
files, never directories, links, junctions or other special paths. Exactly one writer
can publish to a given output directory at a time. An existing lock blocks for up
to 30 seconds, then reports an active writer or interrupted publication. A dead
process or an old timestamp does not make the output pair safe. Stop writers and
readers, preserve the pair and recovery artefacts, then restore a known consistent
pair or retire the synthetic output and regenerate it in a new directory. Remove
`.monitor-contract.publish.lock` only after that recovery. Missing `.bak` files
alone do not prove consistency. If rollback itself fails, the exporter retains
the lock and unrecovered backups. Lock cleanup failures are reported. It never queries the Register:
`check_current.py` remains the read-only Register lookup stage, and the adapter
only validates and projects facts a caller has already collected.

The 2 names are replaced individually after staging and backup. An ordinary
promotion failure restores the prior pair, but a process or power loss between
the replacements can leave an old/new pair and lock or rollback evidence for
recovery. This is not a cross-file crash-atomic publication; that would require
versioned outputs plus an atomic generation pointer.

`complete: true` requires every title in `sources.json` exactly once. A partial
observation is allowed only with `complete: false`, so the monitor blocks rather
than inferring that unobserved titles are unchanged. The output is a review
queue input, not an authorised-text claim, legal conclusion or workflow change.

## Capturing live Register evidence

The `capture_register` stage of the `fadden` binary, reached through
`python -m fadden capture_register`, observes every title in a rich corpus
manifest directly against the Federal Register and preserves the exact bounded
HTTP 200 response bytes used for each decision:

```bash
python -m fadden capture_register -- fadden/manifest_md.json --out build/register-capture-20260829
```

The destination must not exist. Its immediate parent may be one absent,
safe-named directory whose parent already exists. The command validates the
manifest before filesystem creation, queries titles in Register-id order,
builds under a private sibling, re-reads every output and digest, then promotes
the 4-part graph with one directory rename:

```text
register-capture-20260829/
  monitor-baseline.json
  register-capture.json
  register-observation.json
  evidence/sha256-<digest>.json
```

The current 946-title manifest requires at least 946 requests. The enforced
1.5-second gap makes a no-retry run about 24 minutes; an empty current-version
result adds one history request, and retryable failures add 6-second waits.
Run incremental operational work outside the Register's preferred 08:00-20:00
Australian window. The API needs no key. The adapter refuses redirects, uses a
90-second socket timeout and makes at most 3 attempts.

The Register can label `@odata.context` with `http:` or `https:` in an HTTPS
response. Capture and export require the exact host, path and ordered fields
in either label. They never follow the label or change the response bytes.

The manifest's 47 legacy unnumbered compilations carry an explicit null
`compilationNumber`. Capture preserves the null and verifies it against the
same date and null in the current Register row; it never substitutes a display
dash or synthetic number into the evidence contract.

`VERIFIED` means every manifest identifier was attempted exactly once and no
title ended in `LOOKUP_FAILED`. A complete capture containing source or
consistency failures is still retained, with `run_status: BLOCKED`, so the
failure evidence is auditable. `CURRENT_NO_PUBLISHED_COMPILATION` and
`NO_LONGER_IN_FORCE` are valid observations but never publication candidates.

This is local source capture, not publication authority. Register responses
are authenticated in transit by HTTPS but are not individually government
signed. Do not commit raw captures. Stage 3B must transport the retained bytes
with authenticated producer provenance, prescribed Register attribution and
publisher-side revalidation before any live development can be admitted.

## Exporting live evidence bundles

Only a pinned, complete Stage 3A graph with `run_status: VERIFIED` can be
exported as the live-only v2 producer contract:

```bash
python -m fadden export_live_evidence_bundles -- build/register-capture-20260829 --out build/live-evidence-20260829
```

The command never queries the Register. It snapshots the local capture,
derives metadata-only `evidence-bundle.v2` files for `SUPERSEDED` titles, and
embeds the retained response bytes with the prescribed Federal Register
attribution and CC BY 4.0 rights. The source registration date remains
independent from the compilation date. Its official-output transaction is
currently supported on Windows only; a zero-candidate verified capture still
atomically creates its empty destination there.

The destination must be absent. On Windows, the exporter permits at most one
missing safe parent, writes files privately under a held owned sibling staging
directory, re-reads and validates those exact bytes, then makes one
identity-bound no-overwrite directory promotion. On other platforms it rejects
before creating an output parent or staging directory because the required
identity-bound directory operations are unavailable. It does not create a
release, make a network request, or create a public development. Those
authenticated release and publisher-admission steps remain separately
authorised.

`python -m fadden capture_register` and `export_live_evidence_bundles` run the
`fadden` binary (`src/fadden/capture_register.rs`, `src/fadden/live_evidence.rs`)
with the same command lines, so build it first with `cargo build --locked
--release`. The publication workflow builds that binary and runs both stages
from it; see [PORTING.md](PORTING.md) for the hosted HTTPS run and platform parity limits.

## Exporting publication evidence bundles

The publisher contract currently has one synthetic conformance path:

```bash
python -m fadden export_publication_bundles -- tests/corpus/fixtures/publication/sample-sources.json tests/corpus/fixtures/publication/sample-observation-facts-v3.json --out build/publication-bundles
```

V3 content evidence records the SHA-256 of the exact artificial payload used to
support each observation, plus its content kind and media type. It does not
reuse the observation-file digest as if that were source evidence. The export
requires complete scope; ignores `UNCHANGED`; and permits only a matching,
newer `SUPERSEDED` compilation. Every other changed, blocked or inconsistent
state aborts the complete run before output publication.

The destination itself must not exist. Its immediate parent may be an ordinary
directory or one absent, safe-named directory whose parent is ordinary; that
one parent is created only after input validation. Both inputs and every
existing parent must be ordinary filesystem objects, not links, junctions or
special files. The command captures both inputs once, builds all JSON files
under a private sibling and renames that complete directory into place. A
failure removes only that private staging directory. The bundle is metadata-only
and contains no source extract, impact assessment or explainer.

Directory promotion refuses a destination that appears after validation. This
operation uses Windows rename, Linux `renameat2(RENAME_NOREPLACE)` (the system
call, so static musl builds work) or macOS `renamex_np(RENAME_EXCL)`, and fails
closed where none is available. In an installed wheel, the producer version
comes from distribution metadata; a source checkout uses its `VERSION` file.

The publication adapter and its fixtures still accept only `mode: synthetic`
v3 input. The live capture emits v4 and is deliberately incompatible; passing
either contract test does not make a development ready for professional
publication.

In a source checkout the intermediates are regenerated, not shipped: the
.gitignore keeps titles_all.json, acts_resolved.json, manifest_raw.json and the
probe patches out of the tree, and only manifest_md.json and the title lists
travel with the repository. A corpus published before the Rust port carries in
`build/` the full set, with the Python stage scripts that produced it, and
there any single stage can be re-run with those scripts.

**`fadden/titles_principal.json` is unchanged from its 4 August 2026
commit.** The rows in `fadden/manifest_md.json` record retrieval on 3 or
4 August 2026. Version metadata and source URLs were corrected for C2004A00982
on 30 August and C2004A00707 on 16 December 2026. The 7 September 2000
EPUB for C2004A00707 matches the retained bytes. Its retrieval date is unchanged.
These files do not establish the Register's current status. In the manifest,
155 of the 175 rows marked `cached` have a null
`compilationRegisterId`.

The [extracted manifest schema](docs/manifest-md.schema.json) describes title
and compilation IDs, source URLs and retrieval dates, section and word counts,
and the fields that identify a superseded source. Rows may carry extra fields.
The counts describe what the extractor emitted. A conforming row can still
omit part of a title. CI checks [synthetic examples](tests/corpus/fixtures/manifest-md.json)
without fetching Register documents or rebuilding the corpus.

**`manifest_md.json` and the published corpus predate the volume-gate fix
below.** They were produced by the extractor as it stood before it, so
F2025L00281 is still recorded as `sections=20, words=18583` - the lossy parse,
not what the `extract` stage now produces for it. Re-running `extract` changes that
entry, and `finalize` reads the manifest, so the corpus README's title, row
and word totals move with it. In the corpus deployed before the Rust port, re-running its `build/finalize.py` on its own reproduces
today's published figures, because it is fed the pre-fix manifest. Those
intermediates are still re-runnable; they are simply not a description of what
this code does now.

The same is true of the table stack added after that run. A table nested inside
a cell used to discard the rows its enclosing table had already parsed. Four
titles carry nested tables (F2005B01198, F2005L00211, F2005L01901, F2026L00716)
and between them recovered 84 text fragments; the other 942 parse identically,
so re-running `extract` moves those 4 titles' figures as well.

Two more changes move the figures further. Text ahead of a document's first
section had no row to hold it, so it reached the markdown and never
`sections.jsonl`; opening a row for it adds one `Introductory material` row to
511 of the 946 titles, and no title loses retrievable text. A table or figure
between two pre-body paragraphs was dropped while the prose either side was
kept; admitting it changes the markdown for one title.

## Timing

`download` sleeps 10 seconds between titles, honouring the Crawl-delay in
https://www.legislation.gov.au/robots.txt. The 944 principal titles take about
3 hours: on 27 November 2026 a run fetched the 660 titles not yet held in
7,921 seconds, about 12 seconds each
([build evidence](docs/build-evidence.md#full-staged-build)). It skips any EPUB already present whose sidecar `.meta.json`
records the same version, so re-runs cost only the new titles.

`discover` waits 3 seconds after each keyword/collection query and 2 seconds
between full pages, taking about 40 minutes in total. Its request count depends on the matching titles, plus 1
request for the named titles in [scope](docs/scope.md).

`versions` makes one diagnostic request, then resolves up to 8 principal
titles per request, with a 1.5-second pause after each resolution request.
Multi-title requests ask for one extra row to detect multiple current versions;
single-title requests retain `$top=1`. Every returned row must pass the existing
identity, date and document checks. A valid batch with missing or duplicate titles
is discarded and its entire group is resolved individually, then batching resumes.
Malformed, foreign, paginated or over-limit responses fail without replacing the
manifest. An unavailable batch switches the remainder to single-title lookups.

`versions --in-force-on YYYY-MM-DD` resolves instead the version of each principal
title in force on the date: one request per title for its newest 60 versions, the
query `probe13` makes, with the same 1.5-second pause. The version in force is the
one whose `start` is on or before the date and whose `end`, the next version's
start, is after it. Its manifest row has `version_is_current: false` and
`current_version_start` set to that `end`, so `extract` writes the window into every
row as `superseded_from`. If the history page runs short, a second query asks the
Register for the window covering the date. A current version needs no separate
download. A version that starts after the current one, has no published compilation
or was never in force on the date is listed with its reason and left out. A malformed
or failed lookup leaves the existing manifest intact. With `--report-omissions`,
`versions` writes `dated_resolution.json` instead. It lists the resolved earlier
compilations, the title IDs that use the current compilation and the omissions.

For 946 principal titles, a run with no ambiguous groups needs 119 resolution
requests plus the diagnostic, with 178.5 seconds of fixed pauses. Each ambiguous
group adds one request and pause per title in that group. For example, 7 ambiguous
groups containing 50 titles require 169 resolution requests and 253.5 seconds of
pauses, saving 1,165.5 seconds compared with single-title resolution. If every group
is ambiguous, the 119 batch attempts and 946 singleton retries make 1,065 resolution
requests, costing more than serial resolution. These figures are arithmetic, not
measured full-build times; network latency and retries add time.

The `extract`, `finalize` and `rates` stages are local: about 3 minutes for all 3
over 946 titles.

`check_current.py` is 946 API calls at 1.5 seconds, so allow half an hour. It
prints a progress line every 25 titles.

## Traps this code exists to avoid

The checkout-only stages require a source checkout or the deployed `build/`
layout before network access or writes. An installed wheel supports radar use
and stage imports, but refuses those corpus stages. The source distribution
includes `VERSION` so rebuilding a wheel retains the release version.

Mutable manifests and the finaliser's 4 documents use unique sibling files,
flush and sync them, then replace each destination. The rate JSONL and Markdown
use the same writer. Each replacement is atomic; this does not make the whole
set crash atomic. Extraction's document and section files still use ordinary
writes, so rerun extraction after an interrupted write before finalising.

Downloads permit only HTTPS, including redirects.
The transfer cap is 192 MiB; the decoded EPUB cap is 128 MiB. Archives admit at
most 4,096 members, 64 MiB per member and 256 MiB total declared uncompressed
content before CRC checks or extraction. Directory records and their actual
member count are checked before archive metadata allocation; duplicate names
and ZIP64 directories are refused. Stored and deflated members are decoded
in bounded chunks. Their actual length, CRC and stream end must match the
directory record, so a forged size cannot bypass the limits. Other compression
methods and encrypted members are refused. Table spans above 1,024 columns, rows
above 4,096 columns and EPUBs above 1,000,000 expanded, buffered or padded cells fail
extraction. Rows with no logical cells consume one buffered allocation unit without adding
output cells. Table nesting is limited to 64 open tables, including the root;
depth 65 fails before another table frame is allocated. This is a provisional
resource limit. Real Register template depth and total peak memory remain unverified.
An over-depth title follows the existing parse-failure path: later titles proceed,
the stage exits nonzero and the prior Markdown manifest is preserved.
The extractor rejects these inputs without changing their column alignment.
Front matter uses typed, quoted scalar values; corpus index
and rate metadata are escaped as literal Markdown.

- **`curl` does not truncate `-o` on transport failure.** A shared temp file
  silently re-reads the previous response. On the paging path that dropped 142
  titles; on version lookup it gave one Act another Act's compilation. Every
  `fetch_json` reads each response off the socket, so no attempt can
  inherit a file from the one before it.
- **Unordered `$skip`/`$top` paging drops rows.** `$orderby=id` is mandatory,
  and `discover` raises if paged ids are not unique.
- **A short title list is refused, not written.** Before replacing either list,
  `discover` compares ids with the earlier `fadden/titles_all.json`. If any
  principal title or more than 1 in 20 of the earlier titles are missing, it
  exits 1, names the missing ids and leaves both files unchanged. A smaller loss
  is printed and written. `--accept-missing` replaces the lists anyway and
  prints the ids it accepted, for a repeal the Register really made or an
  unreadable earlier list. The first run has nothing to compare.
- **`$top` is capped at 100.** Above that the API returns 400.
- **Any filter containing `isPrincipal` returns 400.** It is applied in Python.
- **The download endpoint answers in 2 shapes**: raw EPUB bytes, or a JSON
  envelope with the file base64 in a `bytes` field. Sniff the first byte.
- **An HTTP or invalid-content response is not evidence that an EPUB is
  absent.** The download stage stops on transport errors, HTTP errors and
  non-EPUB bodies instead of recording them as `no_epub`. Responses are staged
  in `.part`; only a validated archive replaces the `.epub`. The failure log
  records bounded status and content-type metadata, never the response body.
  Both `download` and `retry13` restore every changed EPUB and sidecar to
  the graph referenced by the prior manifest; retry audit, sidecar and manifest
  writes are staged and atomically replaced. A process or power loss while that
  run-level journal is open can still leave changed files and `.rollback`
  evidence beside the prior manifest. Fully crash-atomic cross-file publication
  would require versioned filenames plus a separately committed pointer.
- **`/latest/` is not a download alias.** It returns the SPA shell as
  `text/html`. Resolve the version date first.
- **The current version can have no document.** `versions?$filter=isCurrent eq
  true` happily returns a version whose `registerId` is null: the Register knows
  an amendment commenced but has not published the compilation. Every document
  path built from that date answers 404, which reads as a broken download rather
  than a missing document. Titles can enter or leave this state as compilations
  are published. `retry13` falls back to the
  most recent version that does have a `registerId` and does not start after the
  current one (a later version is not in force yet), and marks the result
  `version_is_current: false`, in the front matter, on every JSONL row, and in
  `sources.json`. Each row also carries `superseded_from` (the start of the
  version without a compilation) and `retrieved`. Substituting an older compilation silently would misreport the
  corpus as current. `check_current.py` reports these in their own bucket: it
  used to file them under 'SUPERSEDED, re-download these', which sends you at a
  URL that answers 404. An explicit null `registerId` from this API response is
  the only condition the download stage records as `no_epub`.
- **Acts use 2 EPUB templates.** Modern Acts use `ActHead1`-`ActHead5`; Acts
  predating it carry no structural headings and mark sections only with a
  `CharSectno` span. Some use `<h1>`-`<h6>` instead of `<p>`.
- **Instruments use dozens.** Three worth mapping by name, because together they
  cover most of the volume:
  - `LI-Heading1`/`LI-Heading2`: the standard modern instrument template.
    Heading1 is the Part, Heading2 the section. `LI-Heading3` and below are
    sub-headings *inside* a section and are deliberately left unmapped, or they
    split the section they belong to.
  - `IASBSectionTitle1`-`4`: accounting standards registered as instruments
    (AASB 112 Income Taxes). Unnumbered headings. Mapping them turned one
    29,000-word blob into 62 rows.
  - No classes at all, headings as bare paragraphs (`3 Definition`).
- **Do not decide the template from the markup.** Two attempts failed: cosmetic
  Word classes (`Header`, `ListParagraph`, `Normal`) look structural, and the
  one-off families run past 25. `extract` runs the structural pass, and only
  when that yields no section at all re-runs with `force_bare=True`. A document
  that parsed keeps its result untouched, so this cannot corrupt an Act.
  Verified across all 175, which come out row-for-row identical.
- **Accept the fallback only if it found headings.** A single "Introductory
  material" row holding the whole document is the same blob under a worse label;
  let the `whole_act` path own that case and say so.
- **Let the document supply its own heading vocabulary.** APRA prudential
  standards head their sections with classless, unnumbered paragraphs
  ('Authority', 'Application') that no rule can pick out of body text, but they
  list every one in their own table of contents. The fallback collects the
  `TOC\d` entries and treats a later exact match as a heading. `SKIP_CLASS`
  already drops the contents page, so the only hits are the real headings.
  Took CPS 226 from one blob to 30 rows holding 98% of its text.
- **An unstyled heading is still a heading.** Most APRA determinations carry no
  contents page either. They mark headings by omission: the heading is unstyled
  and the body under it is styled. That asymmetry is the whole signal, and it
  rejects the signature block for free: 'Clare Gibney' is followed by
  'Executive Director', unstyled as well, while 'Authority' is followed by
  `BodyText1`. Guard on length (<= 80) and no trailing `.;,:` so the making
  words do not qualify. Do NOT test the following block against
  `COSMETIC_CLASS`: it contains `BodyText`, which prefix-matches `BodyText1`,
  the very class that proves the paragraph is styled body. That one mistake left
  the rule finding 2 headings where it should have found 17.
- **Bare heading detection, 3 ways it goes wrong.** Numbering is `1` or
  `1.`; headings run past 100 characters and end on a digit (`... for the
  purposes of Division 75`) or `?`, so neither length nor closing character
  separates heading from body. What works: no period or semicolon anywhere
  inside and no trailing comma. And `1 October 2016` on its own line parses as
  section 1 under any rule loose enough to accept the real headings, so month
  names are excluded explicitly.
- **Some documents are tables, not sections.** The Tax Practitioners Board
  publishes its terminations as 3 paragraphs and 24 tables, with no
  heading anywhere for either pass to find, so 15,000 words landed in one row.
  The table is the document's own unit. Two things make the split safe. Count
  word mass, not lines, when deciding the document is table-shaped: those
  instruments repeat their lead-in sentence above every table, so 36 prose lines
  against 32 tables reads as narrative when it is the same sentence 32 times.
  And keep the prose in document order rather than hoisting the first line as a
  shared lead. Excise By-law No 127 prescribes petroleum fields one table per
  basin, and hoisting stranded 'C. PERTH BASIN' and dropped the operative
  paragraphs entirely. `table_split` asserts afterwards that every segmented
  line appears in some chunk and raises if one does not; that check is what
  caught it, and it now runs on every build. It covers the table-split path
  only. `to_markdown` has no equivalent whole-document assertion, which is how
  a heading-less EPUB volume was able to lose its whole body silently. See the
  volume gate below.
- **The pre-body gate is per volume, not per document.** A multi-volume EPUB
  repeats its compilation cover page at the head of every volume, so `seen_body`
  resets at each volume boundary, but the decision that the document *has*
  structural headings was taken once, across all volumes. A volume that carries
  none (F2025L00281 keeps Schedule 1 behind `ScheduleHeading`/`P1` markup) then
  never opened its gate, and its tables, images and paragraphs were dropped with
  no placeholder, no counter and no parse failure: 92% of that instrument, and
  `manifest_md.json` recorded `sections=20, words=18583` with no error field.
  Three things hold it shut now. Decide the gate from the volume's own blocks.
  Open it, for a heading-less volume, at that volume's contents page, or at the
  first paragraph carrying a body class if one comes first, never at the
  volume's own first block, which is the compilation cover page that every
  markdown file and every JSONL row states was omitted. `Header` and `Footer`
  are skipped classes but not boundaries: Word repeats the running header above
  the cover page. In the normal pass, a volume with non-skipped content and no
  identifiable boundary fails extraction when the document has mapped headings.
  Empty and skipped-only volumes are exempt from that refusal. In the documented
  946-EPUB inventory, all 11 heading-less volumes open at a contents page. Leave
  the bare-text endnote trigger armed only once a mapped heading has been seen.
  The cover page lists 'Endnotes' as one of the volumes, so arming it at the
  top of a heading-less volume routes that volume's whole body into
  `endnotes.md`, which is the same loss wearing a different hat. Recovered text
  also opens a row of its own, or it is retrieved under the section number of
  whatever was still open when the previous volume ended.
- **Numbering gaps in ActHead instruments are genuine**, not parser misses.
  Compilation removes repealed sections, so 21-29 simply do not appear.
- **`contains(name,...)` matches more than the current name.** It found the
  *Passenger Movement Charge Act 1978* under its former title, the Departure Tax
  Act 1978. It also matches substrings, which is how 2 dozen `AD/ROTAX/...`
  airworthiness directives arrived: 'Rotax' contains 'tax'. Do not filter these
  out on a name regex, because any rule strict enough to drop Rotax also drops the
  Departure Tax Act. `sources.json` records `keywords_in_name` instead.
- **Section numbers render as `40 <U+2011> 1`**, a non-breaking hyphen padded
  with non-breaking spaces. A regex expecting a plain adjacent hyphen matches
  nothing.
- **Table cells wrap their content in `<p>`.** A parser that flushes its buffer
  on `<p>` open reads every cell as empty.
- **Never filter images by byte size.** Doing so deleted a GST decision
  flowchart and a maintenance-income formula. Gate on pixel dimensions and
  always emit a placeholder when discarding.


## Deriving ATO rulings

`python -m fadden rulings TARGETS.json --out NEW_DIR` fetches up to 100 named ATO-authored Legal Database documents and writes paragraph JSONL with a reuse notice. It is separate from the legislation pipeline and does not touch `./corpus/`. Scope, reuse basis, fetch rules and the data dictionary are in [docs/rulings.md](docs/rulings.md). A run written under the corpus's `rulings/<run>/` is published by `dist` to `dist/rulings/`, less what the ATO's notice does not cover, and checked by `dist_verify` ([publishing a run](docs/rulings.md#publishing-a-run)).

`python -m fadden rulings_targets FEED --out TARGETS.json` writes that target list from the ATO's 'All Rulings and Determinations' RSS feed, a saved copy or its URL, keeping only the families `rulings` accepts; it fetches nothing but the feed ([targets from the ATO's feed](docs/rulings.md#targets-from-the-atos-feed)).

## Deriving state revenue titles

`python -m fadden state --source qld --out NEW_DIR` fetches the reviewed
Queensland titles in `src/fadden/state.rs` as whole-title XML from
`https://www.legislation.qld.gov.au/view/whole/xml/inforce/current/<id>` and
writes a corpus root: `sources.json` naming `"state_register": "qld"`, `markdown/<id>/`
with one row per section (a schedule's text is one row under its heading) and
`raw/<id>.xml`, the exact bytes each title returned. It reads robots.txt
first and refuses a disallowed path, sends one request at a time with a
5-second pause (longer if robots.txt sets a crawl delay) and a User-Agent
naming only the tool, and writes nothing unless every title arrives, parses,
carries the name the list expects and passes the corpus personal-data
patterns. Each row keeps the register's as-at date as `compilation_date`,
`compilation_number: null`, a link to its section on the register, the
copyright notice and the attribution docs/scope.md records; the title's
disclaimer goes in `sources.json` and the Markdown front matter.

```bash
python -m fadden state --source qld --out qld
python -m fadden search build qld --out qld.sqlite
python -m fadden search query qld.sqlite liable land tax --source qld
```

An index holds one source. `query`, `define` and `refs` refuse a state index
unless `--source` names it, and refuse a Commonwealth index under any other
`--source`; `cite-check` and `quote` read Commonwealth indexes only, and
`--as-at` and `--rulings` apply only to them. Queensland numbers divisions
within each part, so a cited division can match more than one row.

`python -m fadden state --source tas --out NEW_DIR` does the same for the
reviewed Tasmanian Acts, from
`https://www.legislation.tas.gov.au/view/whole/xml/inforce/current/<id>`: the
Duties Act 2001, the Land Tax Act 2000, the Land Tax Rating Act 2000, the
Payroll Tax Act 2008, the Taxation Administration Act 1997 and the First Home
Owner Grant Act 2000. Tasmania's XML has its own vocabulary, read by
`src/fadden/state_tas.rs`: numbers are attributes, shown as `(1)` or `(a)`
before their text; a date element is written as `1 July 2001`; an equation,
published as an image, becomes `[formula]`; a schedule's clauses are rows
like sections; a section the register marks omitted keeps its row, with
the text `[omitted]`; and the amendment history between provisions is left out.
Each row's `register_page` links its anchor on the register's HTML page. The
XML carries no disclaimer, so `disclaimer` is `null`; the rows carry the
copyright notice and the changed-material attribution docs/scope.md records.

## Searching a built corpus

`python -m fadden search` indexes a finished corpus root into one SQLite file and
answers 4 questions from it. It uses SQLite FTS5 and
makes no request.

```bash
python -m fadden search build corpus --out search.sqlite
python -m fadden search build corpus --out search.sqlite --rulings rulings-run
python -m fadden search query search.sqlite general deductions --limit 5
python -m fadden search query search.sqlite losses outgoings incurred deductible --limit 5
python -m fadden search query search.sqlite general deductions --exact --limit 5
python -m fadden search query search.sqlite 8-1 --title C2004A05138
python -m fadden search define search.sqlite assessable income
python -m fadden search define search.sqlite taxable supply --title C2004A00446 --follow
python -m fadden search refs search.sqlite C2004A05138:0035:8-1
python -m fadden search refs search.sqlite 'ITAA 1997 s 104-10'
python -m fadden search refs search.sqlite C2004A00446:0025:9-5 --terms
python -m fadden search cite-check search.sqlite draft.md --title C2004A05138
python -m fadden search quote search.sqlite C2004A05138:0035:8-1 'You can deduct from your assessable income'
python -m fadden search query search.sqlite general deductions --as-at 2026-07-15
python -m fadden search define search.sqlite assessable income --as-at 2026-07-15
python -m fadden search cite-check search.sqlite draft.md --as-at 2026-07-15
```

- `build` checks every row before writing: no `markdown/` title that
  `sources.json` does not list, each row naming its own title with the `row_id`
  its ordinal implies, the title's compilation number and date on every row,
  `authorised: false`, and exactly the `jsonl_rows` that `sources.json` records.
  Any failure stops the build and writes nothing. The destination must not
  exist. The index records the SHA-256 of `sources.json` and of every
  `sections.jsonl` and `<register_id>.md` it read.
- `query` requires every word, in the form typed or another English form of it
  (SQLite's Porter tokenizer, in a separate full-text index), and ranks a row
  whose section number equals a query word first, then rows from current titles
  above superseded ones, then by the word-form BM25 plus the exact BM25, each with
  the heading weighted above the text. A row holding the words as typed is
  therefore favoured over one holding only other forms, though a much stronger
  word-form match can still outrank it. A row only a word form
  matched is marked `*` in text output, which then prints the warning, and its
  JSON hit adds `stemmed: true` and `stem_boundary`. Word-form matches are not
  quotation matches, and Porter can conflate unrelated words (`universe` and
  `university`).
  Text is NFKC-normalised for matching, so `8-1` matches the Register's `8<U+2011>1`.
  Each hit prints its `row_id`, compilation, current status, retrieval date and
  Register page; `--json` adds the row text and the file digests.
- `query --exact` matches only the words as typed and ranks by the exact BM25.
  `query --stem` ranks by the word-form BM25 alone and marks every hit, with the
  warning printed even with no hits. Each works with the title filter, limit and
  `--as-at`; they cannot be combined.
  Definitions and quotation checks do not stem words. See the paired
  [reference measurements](docs/build-evidence.md#word-form-search-reference-set).
  Index schema 4 added the separate Porter table; index schema 5 added the
  build-time `unmatched_citations` audit table over `refs` and its
  `unmatched_citations_count` entry in `meta`; and index schema 6 adds
  `rows.part_key`, `refs.to_part_key` and `ruling_refs.to_part_key` so
  `Division X of Part Y` citations resolve within the stated `Part` and bare
  `Division` citations repeated across Parts stay unresolved rather than
  returning rows from every Part. Each `refs` row is classified at
  most once without target-row fan-out: `'unheld_act'` where a named title did
  not resolve to a held register identifier (absent from the corpus, ambiguous
  between held titles, an unsupported abbreviation or a name such as `that Act`),
  `'missing_provision'` where the held title has no matching target row of that
  kind in the captured index (including repealed provisions removed from
  Commonwealth compilations),
  and `'repealed_or_omitted'` where every matching target row is an explicit
  repeal or omission placeholder (`[Repealed]`, `[Omitted]`, `Repealed` or
  `Omitted`, or an empty body with such a heading; for divisions and
  subdivisions, this describes the captured descendant rows rather than a formal
  repeal of the container). The audit inherits `refs` section-level resolution,
  excludes `ruling_refs`, and is a conservative diagnostic rather than a finding
  of legal invalidity. Rebuild schema 5 or earlier with `search build` into a
  new file. Opening an old index refuses it without modifying it; no automatic
  migration runs.
- `define` reads only rows headed Definitions, Definition, Dictionary or
  Interpretation, and only paragraphs that open with `<term> means`, `has the
  meaning given by`, `has a meaning affected by`, `has the meanings given by`, `has
  the same meaning as`, `includes`, `does not include` or `<term>: <text>`. After a
  paragraph that ends an entry (not one ending in `;`, `,`, `and` or `or`), it also
  reads `<term> is` or `<term> are`, and a term alone before its paragraphs, such as
  `head company:` in ITAA 1997 s 995-1, unless the paragraph opens with words such as
  `the`, `if` or `reduced` that continue an entry. It returns every title's
  definition of the term, or terms that begin with it when none matches exactly.
  An empty result is not a finding that the term has its ordinary meaning. When no
  definition of the term itself is found (in `--title`'s Act, if given), `--json`
  prints first `{"term": ..., "defined": false, "register_id": ..., "longer_terms":
  N, "note": ...}`, N counting the longer terms listed after it, and text output
  says the listed terms only begin with it. An `--as-at` run that refused a title
  prints no such line, since the refused title may define the term.
- `query`, `define` and `refs` cap what they print so an agent's context window is
  not flooded. `--limit` caps the rows (`query` 10, `define` 20, and 100 in each of
  `refs`'s lists by default; 1 to 100), and `--max-chars` (default 20,000; 1,000 to
  100,000) caps the characters of the rows' JSON forms, counted together across a
  command's lists, so text and `--json` keep the same rows. It chooses the rows kept;
  headings, notices and the source line are printed besides, so text output is not
  held to exactly that many characters. Rows are kept in order until the next would
  pass either cap, and once one passes the budget every later row is withheld. With
  `--as-at`, the refusals are a second list after the rows. When rows are withheld,
  `query` and `define` print `[truncated] N rows shown, M withheld: past --limit L or
  --max-chars C` (or `N refusals shown`), or in JSON a line `{"truncated": true,
  "list": "rows", "shown": N, "withheld": M, "limit": L, "max_chars": C}` after the
  list; `refs` prints `[truncated] withheld ...` naming each list, or adds `truncated`
  with a count per list. Output that passes neither cap is unchanged.
- `query --as-at DATE` and `define --as-at DATE` answer from a title only when its
  `as_at` status on that date is `captured`. Each other title that matched, or that
  `--title` named, is refused by name with its status, the rows withheld and the next
  step; a summary counts all titles by status. A date before the compilation therefore
  gives 0 rows and `before_compilation`, never a silent empty result. With no rows to
  return, every title in scope that is not `captured` is refused, so 0 rows with exit 0
  means each title in scope was `captured`. The command exits
  1 if any title was refused, and refuses a date that is not `YYYY-MM-DD`. See
  [dates in search](docs/scope.md#dates-in-search).
- `refs` takes a `row_id` or a citation naming its title (such as `ITAA 1997 s 104-10` or `section 104-10 of the ITAA 1997`) and lists the sections, Divisions and numbered Subdivisions the row cites,
  and the rows that cite its section, Division or Subdivision. A list such as
  `sections 8-1, 8-5 and 8-10` gives one reference per item and ends at an
  item numbered unlike the first, so `section 8-1 and 2 other provisions`
  reads only `8-1`. A title named after the last item binds the whole list, through
  bare parts and items with their own keyword joined by `and` or `or`, so each of
  `subsections 6(1) and (4) and 6BA(5) and section 94L of the Income Tax Assessment
  Act 1936` cites the ITAA 1936. A comma before an item with its own keyword, with
  or without `and` or `or`, ends the list instead, and no item takes the title when
  one is numbered unlike the first, so in `section 23AI or section 768-5 of the ITAA
  1997` only `768-5` cites the ITAA 1997. A bare `and` or `or` before an item with its
  own keyword can also join 2 clauses, so the title reaches back past it only when
  the verb after the title, if any, could take the whole list: in `section 6 and
  section 7 of the X Act applies`, the singular `applies` makes `section 7 of the X
  Act` a clause of its own, so section 6 keeps the citing title, whilst `do not
  apply` keeps the list whole. A modal verb (`may`, `must`) or a singular verb after
  `or` does not show which, so the earlier items keep the citing title then too. On
  the `corpus-2026-11-18` snapshot no such list is followed by one of these verbs:
  all 111 citations whose attribution changed when lists began to take their title
  (187 references) were read, and none binds an item of the citing title to
  another. A range such as `sections 8-1 to 8-10` reads only its first
  item. A Subdivision named by letter alone (`Subdivision B`) is not read, because
  the same letter recurs across Divisions of one title.
- `define --follow` adds `refers_to` to each definition: the provisions its text
  cites, read and resolved as `refs` reads a row, with the rows each reaches. So the
  GST Act's `taxable supply has the meaning given by sections 9-5, 78-50, 84-5 and
  105-5` reaches those 4 sections. It has the same limits as `refs`.
- Every row `query`, `refs`, `define --follow`, `cite-check --json` and `quote`
  report carries its text as the index holds it, and its title's `register_page` and
  `source_url`, so the text can be checked on the register: `refs --json` gives them
  for the row asked about, each row it cites and each row citing it; `cite-check`
  gives the text of the one row a section citation reached (otherwise `null`).
  `define` gives the definition paragraph with the same 2 links. A ruling paragraph
  under `cited_by_rulings` carries its source URL but not its text. Text output
  prints none of the added fields, and `--max-chars` measures its rows without them,
  so it withholds what it withheld before.
- `refs --terms` adds `terms`: the defined terms a row marks with an asterisk, each
  with the definitions it reaches. The asterisk marks only where a term starts (ITAA
  1997 s 2-10, GST Act s 3-1), so `refs` takes the longest run of following words, up
  to punctuation or the next asterisk, that the row's title defines, as written
  (`"match": "term"`) or in the singular (`"singular"`; `rates` tries `rate` before
  `rat`); failing that, the longest that a stored term begins with before its
  qualifier (`cost base` of `cost base of a CGT asset`), marked `"without
  qualifier"`. A longer term the index does not hold therefore reads as its longest
  defined start: `*entity status` gives `entity` if only `entity` is held. A term the
  row's title does not define is looked up in the ITAA 1997 only for Schedule 1 of
  the TAA 1953 (its rows numbered like `8-1`), whose s 3AA(2) gives Schedule 1
  expressions their ITAA 1997 meaning. `unresolved_terms` counts asterisks that reached no definition `define`
  reads; the [measurement](docs/build-evidence.md#defined-terms-a-provision-uses)
  gives the share. A listed term shows where the index holds a definition, not that
  it applies to that provision.
- `build --rulings RUN_DIR`, repeated for each `rulings` run, also reads the section,
  Division and Subdivision references in each run's paragraphs, and `refs` then lists
  under `cited_by_rulings` each ruling paragraph that cites the row's section, Division
  or Subdivision, with its title, paragraph number, citation, capture date and source
  URL. A ruling paragraph names no Act of its own, so only a citation naming the Act
  (`section 8-1 of the ITAA 1997`) is read; a bare `section 8-1` is not. The run
  directory must hold the stage's `rulings.jsonl`, `LICENCE-NOTICE.md` and
  `manifest.json`, and the index keeps the notice with the rows; a row the stage could
  not have written, such as one with no `withdrawal_status` or a `fetched_on` that is
  not a date, or rows other than the documents and paragraph counts the manifest lists,
  or a row whose title, source URL, digest, capture date or withdrawal status differs
  from its document's record in the manifest, stops the build. Each document's
  capture date must also match the run's. The build prints how many
  distinct documents the stage excluded and no run holds, whose citations are therefore absent. A
  document with a withdrawal notice in any run is `NOTICE_PRESENT` in every run. `UNKNOWN` does not show the ruling is
  current, and a listed ruling shows only that it cited the provision when captured:
  read [the rulings stage](docs/rulings.md) before relying on one. The index stores
  references, not ruling text. In text, `refs` says `no captured ruling cites this by
  its Act` when the index holds rulings and none cites the row, and `this index holds no
  rulings` when no run contributed any paragraphs or it was built without
  `--rulings`. Without `--rulings`, the index is byte
  for byte what an earlier build wrote and `refs --json` has no `cited_by_rulings`
  field. So the schema version stays the same: a reader finds the ruling tables in the
  index or does without them.
- `cite-check` judges the citations it recognises, in the forms listed here, and says how
  many it read. It can miss others, so a person still reads the draft. It reads a UTF-8
  draft 1 sentence at a time, and:

  1. `skipped` is a closed list of shapes that are not citations, set out below.
  2. A section is judged only in a closed list of shapes, set out below.
  3. Doubt is `unread`. If a negative, a contrast or a second Act leaves it open whose
     section it is, the section is not judged.

  `unread` means 'check this by hand'. It does not say that the draft is wrong.

  A sentence cites something if it holds a provision word with a number, the name of an Act
  in the index, a listed abbreviation such as `ITAA 1997` or `ITAA97`, or an ATO ruling's
  prefix with a number. The name of any other Act does not count, so `Under the Trusts Act
  2001, 50 trusts failed` cites nothing. A sentence ends at a full stop,
  `!` or `?` before a capital or an opening bracket, at a blank line, at the bar of a table cell or where a list
  item starts, but a list of sections may go on over the items below it. A number is a run
  that starts with a digit, with the letters, hyphens, full stops, slashes and bracketed
  parts attached to it (`999A`, `8-1(1)(a)`, `2022/1`). These numbers are part of a name and
  have no entry: any in the name of an Act, of regulations or of rules, such as 1997 and 2021
  in `Income Tax Assessment (1997 Act) Regulation 2021`, and the number of an Act's Schedule
  beside its name. Regulations or rules with only 1 word before that
  word, as in `the Corporations Regulations 2001`, are not read as a name: `Regulations 2001`
  is `unread`, as it could be a regulation's number. A number in a quotation that a citation
  lists is covered by the quotation. A number in a sentence that cites nothing is not listed.

  The provision words are `section`, `paragraph`, `division`, `clause`, `item` and
  `regulation`, their short forms `s`, `§`, `sec`, `sect`, `sctn`, `para`, `div`, `cl`,
  `reg` and `r`, each apart from `r` with `sub` before it, and their plurals (`ss`, `§§`,
  `cll` and `rr` included). All but `r` and `rr` may be in any letter case. A full stop, a
  space, a line break, `no`, `number`, an opening bracket or a quotation mark may stand
  before the number. The ruling prefixes are `TR`, `GSTR`, `GSTD`, `GSTB`, `LCTR`, `LCTD`,
  `FTR`, `FTD`, `WETR`, `WETD`, `SMSFR`, `SMSFRB`, `SMSFD`, `SGR`, `PCG`, `LCG`, `PS LA` and
  `PS GA`. `TD`, `MT`, `CR`, `PR`, `ER`, `TA`, `ID`, `LCR` and `SGD`, any prefix in lower
  case and the words `ruling`, `determination`, `compliance guideline` and `practice
  statement` count only before a year and a slash (`CR 2023/12`), and `IT` also before 3 or 4
  digits (`IT 2650`). Parts, Chapters and cases are not read, so their numbers are `unread`.

  These shapes are `skipped`, and no others:

  | Shape | Examples |
  | --- | --- |
  | Money, after `$`, `€` or `£` | `$5,000`, `€5`, `$5,000-$10,000`, `$5-10` |
  | A percentage | `30%`, `2.5 per cent` |
  | A date | `30 June 2026`, `1 July`, `June 30, 2026`, `30/6/2026`, `30/6/26`, `30.6.2026`, `2026-06-30`, and after a word such as `on` or `from`, `1 to 5 March` |
  | An income year, or a year | `2024-25`, `2024/25`, `2025 income year`, the years in `the 1936 and 1997 Acts`, and a lone year after `in`, `since`, `from`, `until`, `till`, `before`, `after`, `between`, `during`, `for`, `up to`, `year`, `ended`, `ending`, `calendar`, `early`, `mid` or `late` |
  | A clock time | `9:30 am`, `14:05`, `9 pm` |
  | A list item's own number | `1.`, `2)` or `1.2` at the start of a line |
  | A number alone in square brackets | `[45]`, `[2010]` |
  | A provision of another document | A word and a number, then `of the` and `lease`, `sublease`, `contract`, `agreement`, `deed`, `trust deed`, `policy`, `handbook`, `manual`, `guide`, `memorandum`, `report`, `submission`, `judgment`, `agenda`, `minutes`, `invoice`, `letter`, `email` or `memo`, as in `clause 5 of the lease` |

  Only a date, an income year or a provision of another document is `skipped` straight after
  a provision word or in its list. There, a number with full stops (`reg 7.9.11`), or with
  slashes and a 2-digit year (`ss 97/98/99`), is never a date. A section or Division of another
  document is `skipped` only where the document ends its clause, as `the assignment under s 9
  of the lease was a CGT event` may cite an Act. A list with a hyphen in any of its numbers
  (`ss 97 and 8-5 of the lease`) is not `skipped`. Any other number it reads is `unread`: a count
  (`5 clients`), an ordinal, a page, the volume or the number of a law report, a number in a
  link's address, and a year that nothing marks as a date. A count from 1800 to 2099 with no
  comma is taken as a year after the words above, as in `for 2000 shares`.

  A section, paragraph, Division or Subdivision is judged in these shapes, and no others:

  | Shape | Examples |
  | --- | --- |
  | The provision word and its numbers, then `of`, `in`, `under` (with up to 3 container steps such as `of Part VA`), a comma or a space, then the Act | `s 8-1 of the ITAA 1997`, `Division 3 of Part VA of the ITAA 1936`, `s 8-1, ITAA 1997` |
  | The provision word and its numbers, then the Act alone in brackets | `ss 8-1 and 8-5 (ITAA 1997)` |
  | The Act, a space, then the provision word and its numbers | `ITAA 1997 s 8-1` |
  | The same with a comma, where the Act starts its sentence, its bracket or the clause after a semicolon or a colon, or follows `under`, `in` or `see` there | `ITAA 1997, s 8-1`, `Under the ITAA 1997, ss 8-1 and 8-5` |

  A note in brackets may follow a number (`s 8-1 (general deductions) of the ITAA 1997`). A
  bracket that holds more than the Act is a note, and a section in it is read on its own:
  `ITAA 1997 s 8-1 (ITAA 1936 s 6)` cites 2 sections. A number in a note has its own entry. The
  numbers of a list are joined by a comma, `and`, `or`, `and/or`, `&`, `to` or a dash, with
  nothing else between them. After a singular word (`s`, `Div`), and after the `and` or `or`
  that ends a list, a further number belongs only if it has a hyphen or a letter after its
  digits (`8-5`, `99A`) or if the Act follows it. So `ITAA 1936 s 97 and 98 trustees` leaves
  98 `unread`, and so does `s 97 and s 98 of the ITAA 1936` leave 97, which has a provision
  word of its own and no Act beside it. Write the Act beside each, or use `ss 97 and 98`.

  The shape is all that is read, not the words after it. In `ITAA 1936 ss 97, 98 and 5
  clients`, 5 is read as a section, and in `ITAA 1936 s 97 and 2-3 weeks`, 2-3 is.

  A section in either shape is still `unread` if:

  - the Act comes first and a negative or a contrast, such as `not`, `unless`, `except`,
    `unlike`, `despite`, `rather` or `amended`, stands anywhere before it in the sentence;
  - the Act comes first with a comma after it, and other words stand before it, as in
    `Subject to the ITAA 1936, s 8-1 allows it` or `It is taxed under the ITAA 1936, s 97`.
    Leave out the comma, or write `s 97 of the ITAA 1936`;
  - the Act comes after a comma and does not end its clause, unless the section starts the
    clause or follows only `see`, as in `Despite s 8-1, ITAA 1936 applies to old losses`. A
    second comma ends the clause only if the section starts it or follows only `under`, `in`
    or `see`, so `Despite s 8-1, ITAA 1936, as amended, applies` is `unread` too;
  - a year, initials that end in `A` or a year, or words such as `the new Act` that may name
    another Act are joined to the Act or its section, as in `s 8-1 of the ITAA 1936 or 1997`
    or `s 8-1 of the ITAA 1936 or SISA`;
  - the Act comes first and `of`, another document or `ff` follows the section;
  - the next Act that the sentence names has no section of its own and no semicolon stands
    before it, as in `s 5 of the ITAA 1936 or the ITAA 1997`. The words between are not read,
    so `s 97 of the ITAA 1936 applies, but the TAA 1953 does not` also leaves 97 `unread`;
  - the Act comes first and another Act before it has no section of its own, or 1 Act stands
    evenly between 2 sections; or
  - the Act's name goes on, as in `s 8-1 of the ITAA 1997 Amendment Act 2025`.

  It reports each citation it reads with its line, one outcome and the rows it reached. `--json`
  prints one object per citation, unread number and skipped number, all with the same
  fields: `outcome` says which it is, and `reason` says why an item was not checked. The
  count of citations read then goes to stderr. It counts an unread number with no provision
  word, such as 5 in `5 clients`, apart from the citations. A
  citation has the title's compilation, its `sections.jsonl` digest and the digest of
  `sources.json`, which pin the result to this build, and `retrieved`, the day the build
  obtained the title's EPUB. `superseded` and the
  currency behind `resolved` come from `version_is_current`, which a separate stage set
  from its own Register query, so `retrieved` does not date them and a later amendment
  can outdate them. It makes no request. A citation naming no Act is checked
  against the title `--title` gives. Exit codes (precedence `1`, `4`, `3`, `0`;
  `2` is raised during argument parsing):

  - `0`: at least one citation was read, every read citation is `resolved`,
    `assumed` or `container_level`, every quotation is graded `exact` or
    `normalised`, no `--as-at` refusal occurred and nothing is `unread`.
  - `1`: any read outcome is `ambiguous`, `multi_section`, `not_held` or
    `superseded`, any quotation is not graded `exact` or `normalised`, any
    `--as-at` status is not `captured`, `--title` names a title that is not
    `captured`, or reading the draft or index failed.
  - `2`: command-line usage error.
  - `3`: no citation was read and nothing is `unread`. A draft with only `skipped`
    entries exits `3`.
  - `4`: one or more items were reported as `unread`, with no exit `1` failure.

  `--as-at DATE` adds each cited title's status on that date and leaves outcomes
  alone, so a citation of a title marked `superseded` stays `superseded` even on a date inside
  that compilation.

  | Outcome | Meaning |
  | --- | --- |
  | `resolved` | The citation's own text names the title in full, and one row of that current title has that section |
  | `assumed` | No Act is named, and the title `--title` gives holds the provision. It never means the author meant that title |
  | `container_level` | A Division or Subdivision of a named current title, which is not a pinpoint |
  | `ambiguous` | The text names 2 Acts for 1 section (`ITAA 1997 s 8 of the ITAA 1936`), 2 titles share the cited name, several rows share the section number, or a bare Division repeats across multiple Parts without stating a Part |
  | `multi_section` | A range such as `sections 8-1 to 8-10` or `ss 8-1 – 8-10`, of which only the first number is read |
  | `not_held` | The name is not a title or listed abbreviation in the index, or the title has no such row. For a section of a held title, `nearest` lists the sections it holds either side of the number |
  | `superseded` | The rows exist, but `sources.json` marks the title's captured compilation as not current |
  | `unread` | Check this by hand. The number was not checked against section rows, and `reason` says why: it is of a clause, an item, a regulation or an ATO ruling, it is a paragraph or subsection with no section, its form is not one that a section has (`s 4.2`, `s 999a`), no Act is beside it, its Act is open to doubt, or it has no provision word |
  | `skipped` | The number is in 1 of the shapes listed above that are not citations. It has no effect on the exit code. The text output lists these under their own heading |

  `nearest` is `null` for every other citation. It orders labels by each part's number,
  then its letters, so `8-5` comes before `8-10`, and it shows only what the title
  holds near a missing number: not that the author meant either section.

  `resolved` means the draft names the title and the build holds a provision with that number. It does not
  show that the provision says what the draft claims or applied at any date.

  A quotation is text in quotation marks (straight or curly, double or single) in
  a citation's sentence. Each citation lists its own under `quotations`, and each
  is graded against the one row a `resolved` or `assumed` section reached,
  case-sensitively and by whole words, so `deductible` is not found in
  `nondeductible`, nor `$1` or `$1.` in `$1.50`, `10` in `10%`, `2019` in `2019–20`
  or `1` in `1/2`.

  | Grade | Meaning |
  | --- | --- |
  | `exact` | The quotation's characters appear unchanged in the row |
  | `normalised` | They appear once both are folded: Unicode compatibility forms (NFKC), the Register's non-breaking hyphen, curly quotation marks and apostrophes, white space and the asterisk opening a defined term, and, in the row only, the Markdown mark opening a line |
  | `partial` | Neither, but at least 4 consecutive quotation words match. `matched_words` and `quote_words` give the longest run |
  | `none` | None of these |

  A quotation with `grade` `null` was not compared, and `reason` says why: the
  citation reached no one section, as with `not_held`, `superseded`, a Division or
  a range; the quotation has no closing mark before a blank line, when the first
  200 characters are shown; or the citation is inside the quotation and no citation
  outside it is beside it. It is never reported as `none`, which is a comparison
  that failed. `start` is the quotation's byte offset in the draft, and the summary
  counts each quotation once and each comparison with a citation.

  A quotation the section holds, whole, also reports `other_rows`: how many other
  rows in the index hold it, by the same test, across every title. `distinct` is
  true when that is 0 and the quotation has at least 10 words, a floor measured on
  one build ([build evidence](docs/build-evidence.md)). Neither changes the exit
  status. A stock phrase can be `exact` in the cited section and in many others, so
  `distinct` is the stronger sign that the words came from this section. It is not
  proof: a build holding fewer titles has fewer rows to repeat them.

  Know these limits before relying on a grade:

  - `exact` and `normalised` show the words are in that row of this build. They do
    not show the quotation is fair to its context, that the row is authorised text
    or that it was the law at any date. A citation of a subsection is compared with
    the whole section.
  - `partial` is not a match. The run can leave out a word such as `not`, and an
    elided or altered quotation (`...`, `[the]`) can reach only `partial`.
  - An empty `quotations` does not show the sentence quotes nothing that matters.
    A block quotation, unmarked wording and a quotation in another sentence are not
    read, and a quotation beside text that is `unread` or `skipped` has no citation to
    answer to. A sentence ends at a stop, `!` or `?` before a capital or `(`, or at a
    blank line, so a quotation opening the next sentence with its mark is read with
    the citation before it.
  - With `--title`, a capitalised word in a quotation may name another source, so
    the citation is `unread` and its quotation is not compared.
  - Each quotation in a sentence is compared with each citation in it, so
    `sections 8-1 and 8-5 say "..."` must hold in both to exit 0. A sentence ending
    inside its closing mark, as in `"...income." Section 8-5`, runs on into the next,
    with the same effect.
  - Finding quotation marks fails closed but is not guaranteed. A stray straight
    double mark before white space, a straight single mark after punctuation with no
    quotation open and a straight mark closing after a space all read as an unclosed
    quotation, so a draft can exit 1 with nothing misquoted. That is deliberate. A
    mark straight after a letter or digit reads as an apostrophe or a closing mark,
    so it opens nothing.
  - A single closing mark looks like an apostrophe, so a single quotation closes at
    the last candidate before the next opening mark in the paragraph:
    `the taxpayers' income` never stops at `taxpayers`. That can read past the
    author's closing mark, even past the citation, which lowers a grade. It never
    drops the quotation: one with several candidates is compared with any citation it
    runs over.

  A sentence that never names the Act cannot prove which Act it means, so a bare
  citation is never `resolved`, even `of this Act`. With `--title` it is `assumed`:
  the provision exists in the title you chose, which says nothing about what the
  author meant. A caller who needs certainty must name the Act in the text. Before
  giving `assumed`, one check reads the whole sentence, head and tail, and gives
  `unread` for any capitalised word after the first, an `of the` or `of this`
  phrase or an instrument word such as `regulations`, apart from `this Act`, a `this`
  provision or a numbered provision. That check is a net, not a proof. It also
  catches harmless phrases such as `as the Commissioner allows`, and whatever it
  misses, such as `of Éire`, is what the `assumed` label is for.
- `quote INDEX ROW_ID QUOTATION` grades one quotation against one row by the rules
  `cite-check` uses, for a quotation whose citation `cite-check` does not read, such as
  `8-1` with no `s`, or whose row you chose yourself. Give the quoted words without their
  quotation marks. It reports the grade, `matched_words`, `quote_words`, `other_rows`
  and `distinct` as `cite-check` does, with the row's compilation, current status,
  retrieval date, `sections.jsonl` digest and the digest of `sources.json`, and exits 1
  unless the grade is `exact` or `normalised`. It refuses a quotation with no letter or
  digit, such as `.`, which `cite-check` does not read as a quotation either. The limits
  listed for `cite-check` apply, and a row of a section is compared whole whatever
  subsection is quoted.
- A row's Part, Division and Subdivision come from the headings in the title's
  `<register_id>.md`, because a row's `container` names only its innermost
  heading. A row with no matching heading, such as `Introductory material`,
  has none. A Division citation naming its Part (`Division 3 of Part VA`)
  matches only rows in that Part; a bare Division citation repeated across
  Parts stays unresolved (ambiguous) rather than returning rows from every Part.
- A bare citation, or one `of this Act`, resolves to the same title. A
  citation naming another instrument resolves only by its exact title or by
  an abbreviation in the table below. Any other name, such as `the Act`,
  `that Act`, `that Schedule`, `the former Act`, `the 1936 Act`, `ITAA 2097`,
  `Itaa 1997` or `Income Tax Assessment Act` without its year, stays unresolved
  with the cited name kept; nothing is matched by resemblance.
- Up to 3 Parts, Chapters, Divisions or Subdivisions between a provision and
  its title are passed over, so `Division 6 of Part III of the ITAA 1936` and
  `Division 1A of former Part IIIAA of the ITAA 1936` cite the *Income Tax
  Assessment Act 1936*.
- The cited name is compared as written, except that whitespace runs
  (including a line break or no-break space) read as one space and a leading
  `the` or `*` is dropped. Case counts. A name is read only when it ends in
  `Act`, `Regulation`, `Regulations` or `Rules`, in 1 of these or a word such as
  `Determination` and a year, or in a year after up to 4 plain words, or is the
  `Constitution` or `Criminal Code`, so the table lists `FBTAA 1986` rather than
  `FBTAA`. It may hold `No.`, and commas in brackets or in a list of capitalised
  words, as in *Public Governance, Performance and Accountability Act 2013*. A
  citation of anything else, such as `section 5 of the lease`, is stored as a
  bare one.
- An abbreviation resolves only where what follows it is on a closed list,
  so that it does not stand for the longer names it begins in the measured
  sample. The list is a rule about the text, not a guarantee: a longer name
  written inside brackets, such as `ITAA 1997 (Amendment Act 2025)`, still
  resolves to the base Act. After any whitespace (a line break included),
  only these may follow it:
  - the end of the text, or `,`, `.`, `;`, `:`, `)` or `]`;
  - a lower-case word other than `and` or `or`, such as `section`, `s` or
    `ss`;
  - `Division`, `Subdivision`, `Part`, `Schedule` or `Chapter`;
  - a parenthesised part, such as `(Cth)` or a note, followed by any of
    these;
  - `and` or `or`, optionally followed by `the`, before one of those words or
    before a listed abbreviation or held title whose own name ends by this
    same test.

  Anything else leaves the abbreviation unresolved, never sent to the base
  Act: a capitalised word (`ITAA 1997 Amendment Act 2025`), a parenthesised
  part followed by one (`ITAA 1997 (No. 2) Amendment Act 2025`), a digit
  (`ITAA 1997 2025 Amendment Act 2025`), text joined to the year
  (`ITAA 1997-2`) or a second name that runs on
  (`ITAA 1997 and ITAA 1936 Amendment Act 2025`). The cost is that an
  abbreviation ending a paragraph or table row before text that opens with a
  capital or a number also stays unresolved. `refs` does not check an exact title
  this way; `cite-check` does, so `Sample Levy Act 2099 Rules` is `unread`. A
  source word such as `bill`, `regulations` or `rules` after a name carries it on.

  Measured on 4 November 2026 with `fadden search build` over a corpus that
  holds every title in `fadden/manifest_md.json`, with the EPUB text of 5 Acts
  and 6 instruments from the Register each as one row: of 37,343 references,
  234 name a listed abbreviation and 231 of those resolve. The 3 that do not
  cite the GST Act in rows of a table in the *Income Tax Assessment Act
  1997*, before a line break and an item number. The test changed no
  reference to an exact title, and all 24 abbreviation references in the
  texts of the golden search fixtures resolve.

| Cited as | Title | Register ID |
| --- | --- | --- |
| `ITAA 1997` | *Income Tax Assessment Act 1997* | C2004A05138 |
| `ITAA 1936` | *Income Tax Assessment Act 1936* | C1936A00027 |
| `TAA 1953` | *Taxation Administration Act 1953* | C1953A00001 |
| `GST Act` | *A New Tax System (Goods and Services Tax) Act 1999* | C2004A00446 |
| `FBTAA 1986` | *Fringe Benefits Tax Assessment Act 1986* | C2004A03280 |

Each title and ID matched the Register API's `titles` record on 4 November
2026, and the committed `fadden/manifest_md.json` (the 4 August 2026 build)
holds each title once under that ID. An abbreviation resolves only when the
index holds exactly one title of that name: in a corpus without it, the
citation stays unresolved and `refs` prints `not in this index`. Section 995-1
of the *Income Tax Assessment Act 1997* defines `GST Act`, and section 195-1 of
the GST Act defines `ITAA 1936` and `ITAA 1997`, as the table reads them.

Measured on a full build of 27 November 2026 on a Linux laptop (AMD Ryzen 7
4800H): 944 titles and 22,113 rows indexed in 31 to 35 seconds into a 92.7 MB
file, with 8,868 definition paragraphs and 62,065 section, Division and
Subdivision references. The Porter copy of the text that `--stem` reads takes
15.4 MB of the file; from the same corpus, the commit before word-form matching
wrote 77.3 MB in about 26 seconds ([build evidence](docs/build-evidence.md#full-staged-build)).
Keep the index with the corpus it came from and out of git; rebuild it after any
corpus rebuild.

## Exporting an authorities list

`python -m fadden authorities` writes the closed list that `gate --authorities` in
[DrDebits](https://github.com/ryanduguid/DrDebits) reads, so that
gate can check a draft's citations against your build. Run it on your own build; the
file describes that build and, like an index, stays out of git. It makes no request.

```bash
python -m fadden authorities search.sqlite --out authorities.json --rulings rulings-run/rulings.jsonl
```

`--out` must not exist. `--rulings` is optional; repeat it for each `rulings` run. The
file holds one key, the only one the gate accepts:

```json
{
  "authorities": [
    "TR 2022/1",
    "s 8-1 of the Income Tax Assessment Act 1997"
  ]
}
```

So provenance goes to stdout: the `sources.json` digest, each rulings file's digest and
a `skipped` line for every title, row or document left out, with its reason. An entry
the gate cannot read would make it refuse the whole file, so these are left out:

- a title whose name the gate does not read as an Act: every legislative and notifiable
  instrument, and of the 175 Acts in `fadden/titles_principal.json`, 9 such as
  `Taxation (Deficit Reduction) Act (No. 3) 1993`;
- a title sharing its name with another, or whose compilation is not the current one in
  this build;
- a numbered row directly under a Schedule, which is a clause or item and not a section,
  such as the items in Schedules 1 and 2 of the GST Act;
- a section label the gate does not read;
- a ruling whose title does not start with an id in the gate's series, such as a
  decision impact statement or edited private advice, and any ruling carrying a
  withdrawal notice in any capture.

It stops with exit 1 and writes no file if no section remains, because a list of rulings
alone would send every section a draft cites to review, if a `--rulings` file has no rows,
or if a row carries a `withdrawal_status` the `rulings` stage does not write.

Know these limits before relying on a result:

- A listed authority exists in this build. That is all it shows: not that the section
  was the law on the draft's date or says what the draft claims. A ruling with no
  notice (`UNKNOWN`) is not thereby current. A withdrawn document's ids come from its
  captures' titles, so a document with no readable title in any capture cannot take
  another document's listing of its id out.
- The list holds whole sections. At DrDebits f745aa1 the gate compares
  citations exactly, so `s 8-1(1)` is not `s 8-1` and goes to review, and so does
  `s 8-1 ITAA 1997`: that gate reads an Act named in full only. A later gate may differ;
  see [Checking a draft end to end](#checking-a-draft-end-to-end).
- A section is listed by its label in the title. A provision in a Schedule with its own
  Divisions, such as Schedule 1 to the *Taxation Administration Act 1953*, is listed as
  a section of the Act, and `container` cannot show which Schedule it sits in.

## Checking a draft end to end

These commands check one draft against your own build and the rulings you captured.
None makes a request, and none of their output belongs in git.

```bash
python -m fadden search build corpus --out search.sqlite --rulings rulings-run
python -m fadden search cite-check search.sqlite draft.md --as-at 2026-07-15
python -m fadden search quote search.sqlite C2004A05138:0035:8-1 'You can deduct from your assessable income'
python -m fadden search refs search.sqlite C2004A05138:0035:8-1
python -m fadden authorities search.sqlite --out authorities.json --rulings rulings-run/rulings.jsonl
```

Then, in a checkout of [DrDebits](https://github.com/ryanduguid/DrDebits),
give the same draft and the list to its gate:

```bash
cargo run --manifest-path tools/drdebits_build/Cargo.toml --locked --release -- gate draft.md --authorities authorities.json
```

The interface between the 2 is the file `authorities` writes: one key, `authorities`,
listing `s <label> of the <Act>` for each section and each ruling id, as
[above](#exporting-an-authorities-list). `cite-check` reads `section 8-1` or `s 8-1` of
the Income Tax Assessment Act 1997 and `subsection 8-1(1)` or `s 8-1(1)` of that Act,
grades the quotation beside it and lists a ruling id as `unread`. At DrDebits f745aa1
the 2 tools read different citation forms: that gate reads `s 8-1` or `section 8-1` of
an Act named in full and ruling ids such as `TR 2022/1`, matches each with the list
exactly, and does not read `subsection 8-1(1)`. So there `s 8-1(1)` goes to review even
when `s 8-1` is listed, and a draft citing only `subsection 8-1(1)` passes the gate
unchecked. A later gate may read more forms; its own pass note says which. A citation in
a form only one tool reads is checked by that tool alone. `search quote` grades a
quotation whose citation `cite-check` does not read. `tests/fadden_consumer_case.rs`
runs the commands above, apart from the gate, on the fabricated search demo.

## Witnessing section structure

`extract` takes each title's section structure from the EPUB alone, so a section
the EPUB conversion or the extractor loses would go unnoticed. `python -m fadden
witness` checks a fixed sample, `fadden/witness_sample.json`, against a second
rendition of the same compilation: the Register's Word volumes. It is a Rust stage
of the `fadden` binary with no Python predecessor, reads local files only and
makes no request.

```bash
python -m fadden witness fadden/witness_sample.json --epub-dir corpus/epub --word-dir WORD_DIR --out witness.json
```

- The EPUB side is the `section` of every section row `extract` writes for
  `<id>.epub`, through the same passes.
- The Word side is `WORD_DIR/<id>/<id>.vol<NN>.docx`: in each volume's
  `word/document.xml`, the `CharSectno` run text of every `ActHead5` paragraph.
  Styles inside a tracked change (`w:pPrChange`, `w:rPrChange`) are earlier
  ones and are not read.
- `WORD_DIR/<id>/documents.json` is the Register's `documents` listing for the
  compilation, saved as returned. Every row must be this title's. The EPUB's
  version is the one `download` fetches: `text/original/epub` serves the
  original text (`rectificationVersionNumber` 0) of the primary document, so
  its key is the `compilationRegisterId`, `compilationNumber` and start date in
  the `<id>.epub.meta.json` that `download` writes, with `retrospectiveStart`
  on that date, `type` `Primary` and `uniqueTypeNumber` 0. On 3 November 2026
  the Income Tax Assessment Act 1997's compilation 237 (14 October 2022), which
  has a rectification, gave the same SHA-256 through `text/original/epub` as
  the API's rectification 0 EPUB, and through `text/1/epub` as rectification 1.
  None of the API's 796,600 document rows had a `retrospectiveStart` other
  than its `start`; of 359,583 versions, the 799 that did had no `registerId`.
  A compilation whose rows differed would be refused: its listing would hold
  no `Epub` row with the key. The listing must
  hold exactly one `Epub` row with that key, and the `Word` rows with the same
  key are the volumes. Rows of other versions on the date are not: on the
  Register a rectification shares the compilation's id, number and dates, and
  the text as made can start on the same day. A listing that is one page of
  several (it has `@odata.nextLink`) is refused. The `.docx` files must be
  exactly those volumes, `NN` being the row's two-digit `volumeNumber`: a
  missing, extra or repeated volume is refused.
- Each volume's `CompilationNumber` property must equal the sidecar's
  `compilationNumber`, and its `ShortT` property the sample's `name`. Both
  parts must be UTF-8 and well formed (every element closed in order inside a
  single root), and no property may be set twice. XML names are
  case-sensitive: only their exact spellings count (`w:pStyle`, not
  `w:pstyle`), and a closing tag must match its opening tag as written.
- A mismatch or any refusal above, a missing listing, property or sidecar, a
  sample that repeats a title or lacks an id or name, or an archive that is
  not a ZIP or lacks `word/document.xml` stops the stage with `error:` and
  exit 1, and no report is written.
- The report gives each title's counts and one review item for each identifier
  whose count differs between the sides: `title`, `compilation` (`number`,
  `date`), `identifier`, `side` (`epub` or `word`, whichever has more), both
  counts and a `reason`. Items are ordered by title, then identifier. Exit 0
  means the report was written, whether or not it holds items.

**Tolerance.** Word writes the hyphen in a section number such as `8-1` as a
`<w:noBreakHyphen/>` element, the EPUB as U+2011 and `extract` as `-`, so the
element reads as `-`. Nothing else is normalised. A table-of-sections entry
(`TofSectsSection`) carries the same run style but is not a heading, so only
`ActHead5` paragraphs count. Any other difference is a review item: review it
before widening the tolerance.

**Fetching the Word volumes.** The Register API's `documents` entity has a row
per format and `volumeNumber`; its key is in
`https://api.prod.legislation.gov.au/v1/$metadata`. Save a compilation's listing as
`WORD_DIR/<id>/documents.json`, then fetch each `Word` row of the EPUB's
version (rectification 0) by its key, which returns the `.docx` bytes. The key
has no `registerId`, so on the day the text as made starts it also matches the
as-made document: for the Fringe Benefits Tax Assessment Act 1986's compilation
1 (24 June 1986) the API served that file, which has no `CompilationNumber`
property and is refused, whilst the website's
`<id>/<date>/<date>/text/original/word` served compilation 1. The
listing below fits on one page; an unfiltered title listing may not (on 3 November
2026 the Income Tax Assessment Act 1997's had 15 pages of 510 rows or fewer). Send `fadden/http_fetch.py`'s `UA`, allow 10 seconds
between files and keep the volumes out of git:

```bash
curl -G -A "$UA" -o WORD_DIR/C2004A00467/documents.json "https://api.prod.legislation.gov.au/v1/documents" \
  --data-urlencode "\$filter=titleId eq 'C2004A00467' and start eq 2026-06-30T00:00:00 and type eq 'Primary'" \
  --data-urlencode '$select=titleId,registerId,start,retrospectiveStart,rectificationVersionNumber,type,uniqueTypeNumber,volumeNumber,format,compilationNumber,sizeInBytes'
curl -A "$UA" -o WORD_DIR/C2004A00467/C2004A00467.vol00.docx \
  "https://api.prod.legislation.gov.au/v1/documents(titleId=%27C2004A00467%27,start=2026-06-30T00%3A00%3A00,retrospectiveStart=2026-06-30T00%3A00%3A00,rectificationVersionNumber=0,type=%27Primary%27,uniqueTypeNumber=0,volumeNumber=0,format=%27Word%27)"
```

**Results, 2 November 2026.** Each title's current compilation was fetched as
EPUB (through `download`'s URL and curl arguments) and as Word (as above); the
Register served every request. The sample is a small, a medium and a large Act;
the release build of the stage read all 3 in 1.8 seconds:

| Title | Compilation | Word volumes | EPUB sections | Word sections | Review items |
| --- | --- | --- | --- | --- | --- |
| C2004A00467 *A New Tax System (Australian Business Number) Act 1999* | 32, 30 June 2026 | 1 | 39 | 39 | 0 |
| C2004A03280 *Fringe Benefits Tax Assessment Act 1986* | 97, 1 July 2026 | 2 | 294 | 294 | 0 |
| C2004A05138 *Income Tax Assessment Act 1997* | 268, 1 October 2026 | 12 | 4,653 | 4,653 | 0 |

Before the tolerance, all 4,653 *Income Tax Assessment Act 1997* identifiers
differed (each is a Division-style number) and the tolerance removed every one;
the other 2 titles needed none. The Word volumes of that Act also carry 3
`TofSectsSection` entries with `CharSectno` runs. No other difference appeared,
so the sample needed no handling for repealed or omitted provisions, notes or
other numbering forms. Planting 2 defects in the real
*Fringe Benefits Tax Assessment Act 1986* EPUB showed the check is not blind:
dropping its second volume gave 108 Word-only items, and renaming the class of
every 25th `ActHead5` paragraph, which `extract` silently folds into the row
before, gave 11.

**Limits.** This is a 3-title sample of Acts, not a correctness proof. Both
renditions come from one Register source (the EPUB keeps Word's style names as
classes), so agreement shows the conversion and the extractor kept the section
structure, not that the source is right. Only identifiers and their counts are
compared, not order, headings or text. The Word side reads the Acts' template;
instruments use other templates and are not sampled. The EPUB and its sidecar
are taken as `download` wrote them: neither records a hash, so the stage
checks the Word side against the sidecar but not the EPUB's bytes. A Word
volume records no rectification number, so only the listing tells a
rectification's volumes from the original's; the stage trusts that each
`.docx` was fetched by the key of the listed row its name gives.

## Running the pipeline

The builder deliberately does **not** read `ATO_KB_ROOT` or `ATO_DIST`.
Environment-selected output roots made it possible for a poisoned process
environment to redirect downloads, deletes, or distribution output. In a source
checkout, generated corpus files live in the deterministic `./corpus/`
directory. To build at another location, use a source checkout there.

From an empty checkout, run the stages in order. Stage names are unchanged;
the dispatcher lives at `python -m fadden <stage>`. Intermediate JSON files
are written beside the stage modules under `fadden/`.

Every stage is the Rust `fadden` binary, built
with `cargo build --locked --release`; the dispatcher runs it with the same
arguments and the binary keeps their command lines, messages and exit
statuses. `FADDEN_BIN` names another build of it. An exception the Python
stages did not catch printed a traceback; the binary prints its last line.

```bash
python -m fadden discover      # list every in-force title matching the tax keywords, plus the reviewed named titles -> fadden/titles_all.json, fadden/titles_principal.json (refuses a list missing earlier titles; --accept-missing overrides)
python -m fadden versions      # dedup titles and resolve each one's current version date -> fadden/acts_resolved.json
python -m fadden download      # fetch the current EPUB for each resolved title -> ./corpus/epub/*.epub, fadden/manifest_raw.json
python -m fadden probe13       # only if download reports no_epub: probe version history -> fadden/probe13.json
python -m fadden retry13       # fetch the latest published compilation for those titles -> fadden/retry13_patch.json; patches manifest_raw.json in place
python -m fadden extract       # convert each EPUB to markdown and per-section JSONL -> ./corpus/markdown/**, fadden/manifest_md.json
python -m fadden pii_scan      # flag disciplinary-register rows naming private individuals -> fadden/pii_flagged.json
python -m fadden pii_scan2     # second pass at a lower threshold, plus emails, phones and TFNs; reports only, writes nothing
python -m fadden finalize      # write the corpus-level index and licence files -> ./corpus/sources.json, INDEX.md, README.md, LICENCE-NOTICE.md
python -m fadden rates         # derive the rates-and-thresholds index -> ./corpus/rates/rates.jsonl, RATES.md
python -m fadden check_current # read-only staleness check against the Register
python -m fadden as_at 2026-07-15 # classify each title's captured compilation against a date (docs/scope.md)
python -m fadden compare_builds OLD_ROOT NEW_ROOT # list the sections added, removed and changed between two builds
python -m fadden diff corpus C2004A05138 104-10 2024-07-01 2026-07-01 # one section's text in the compilations in force on 2 dates, as a line diff (see "Earlier compilations")
python -m fadden diff_title corpus C2004A05138 2024-07-01 2026-07-01 # the sections of a title added, removed and changed between 2 dates, without their text
python -m fadden search build corpus --out search.sqlite # full-text, definitions and reference index (see "Searching a built corpus")
python -m fadden witness fadden/witness_sample.json --epub-dir corpus/epub --word-dir WORD_DIR --out witness.json # check sampled titles' section structure against the Word rendition (see "Witnessing section structure")
python -m fadden capture_register -- fadden/manifest_md.json --out build/register-capture-20260829
python -m fadden export_live_evidence_bundles -- build/register-capture-20260829 --out build/live-evidence-20260829
```

The PII scans run before `finalize` because the generated corpus README
reports the scan's totals; `finalize` refuses to run without
`pii_flagged.json` rather than print counts no scan produced.

A rebuild that drops a title leaves its `markdown/<id>/` directory behind, and
the rates index and MCP search would go on reading it as in force. `finalize`
therefore stops before writing anything when `markdown/` holds a title entry
that `manifest_md.json` does not list, and the `rates` stage does the same against the
titles in `sources.json`. Dot-directories are ignored. Neither stage deletes
anything: move the listed directories out of the corpus, then re-run.

### The build record

`finalize` writes `build/build-record.json` (schema
`au-tax-corpus-build-record.v1`) after everything else it publishes, and
removes the previous run's record before its first write, so a run that stops
part way leaves none: a missing record means finalisation did not finish. The
record holds:

| Field | Content |
| --- | --- |
| `schema`, `scope` | The schema name, and `finalize`: the record covers this finalisation and the files it read, not the whole build (`rates` runs after it) |
| `finalized_at` | UTC time the record was written |
| `source` | The repository; `revision` and `dirty` are `null` with a `reason`, because the binary carries no verified record of the source it was built from |
| `implementation` | `rust`, the program's file name, the crate version and the SHA-256 of the running executable (`FADDEN_BIN` can name any build); `cargo_lock_sha256` is `null` with a reason |
| `inputs` | `root` (`module` for the stage's directory, `corpus` for the corpus root), `path`, `bytes` and `sha256` of each file read: `manifest_md.json`, `manifest_raw.json`, `pii_flagged.json` and each published title's `sections.jsonl`, hashed as they were read |
| `lineage` | `known` is empty and `unknown` says why: the inputs carry no record of the stage or revision that produced them |
| `shipped_tools` | The Python requirement and the `name`, `bytes` and `sha256` of `check_current.py`, `corpus_paths.py` and `http_fetch.py` as installed, hashed from the installed file: at the corpus root, or `<name>/<name>` where a directory of that name already stood there and the copy went inside it, as `shutil.copy` does |
| `environment` | The operating system and architecture |

A corpus finalised by the Python stage carries the builder's scripts
(`discover.py`, `versions.py`, `download.py`, `extract.py`, `finalize.py`) in
`build/`. `finalize` stops before writing anything when `build/` holds any of
them, and deletes none: finalise into a new corpus directory, or move them out
first. Published corpora are not re-finalised in place.

### The verifier's exit status has three states

`python -m fadden dist_verify` is the gate before anything is published, and
its status says which of three things happened:

| Status | Meaning | What to do |
| --- | --- | --- |
| `0` | every check passed | publish |
| `1` | a check failed | fix the distribution; the failed labels are listed |
| `2` | the checks did not run | fix the verifier or its inputs, then run it again |

Anything unexpected, such as a missing `sources.json` or an unreadable tree, is
reported as `VERIFIER ERROR: the checks did not run, so this distribution is
unverified, not clean`, so an operator or a script cannot read a broken gate as
a passing one; only the checks themselves can produce a 1.
`the_exit_status_has_three_bands` in `tests/fadden_dist.rs` covers a clean tree,
a tree with a title removed and a tree whose `sources.json` is missing or
malformed; CI cannot run the verifier on a real distribution, which needs the
downloaded corpus.
## Human review before live-evidence publication

`publish-live-evidence.yml` requires a manual dispatch with `authorise-tag`
selected. That selection authorises a public tag and a draft for that capture.
It captures and attests candidate assets, then leaves the draft for review.
It does not publish that release. After reviewing the
complete draft, an authorised operator runs `approve-live-evidence.yml` on `main`
with that existing draft's exact tag. That dispatch authorises only the selected
draft. Before publishing, it downloads every asset and stops unless the assets'
names and SHA-256 digests equal one verified artifact attestation from
`publish-live-evidence.yml` at the tag's commit; the
[admission design](docs/superpowers/specs/2026-08-29-authenticated-live-evidence-admission-design.md)
lists every check. If the publication command itself fails, check the release
state before any retry. Capture, export and passing tests alone do not
authorise publication.
