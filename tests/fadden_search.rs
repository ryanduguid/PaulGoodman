// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden search`: ported from tests/corpus/test_search.py. Every title, row
//! and definition is fabricated.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tax_radar_au::fadden::{quotes, search};
use tax_radar_au::pyjson::{Json, Layout, dumps, loads_standard};

const ACT: &str = "C2099A00001";
const OTHER: &str = "C2099A00002";
const ITAA: &str = "C2004A05138";
const INSTRUMENT: &str = "F2099L00003";
const NBH: &str = "\u{2011}";

fn dictionary() -> String {
    [
        "(1) In this Act:".to_string(),
        format!("*widget has the meaning given by section 2{NBH}1."),
        "approved gadget means a gadget that:".into(),
        "- (a) is listed in the register; and".into(),
        "- (b) is not a *widget.".into(),
        "but does not include a toy.".into(),
        format!("R&D entity has the meaning given by section 3{NBH}1."),
        "lodgment day: a day on which the office is open.".into(),
        "Note 1: This note is not a definition.".into(),
        "However: this is not one either.".into(),
        "sample levy, in relation to a widget, means the levy imposed by this Act.".into(),
        "\u{201c}quoted term\u{201d} includes a term in curly quotes.".into(),
        "(2) In this Act, a reference to a gadget means one in Australia.".into(),
    ]
    .join("\n\n")
}

fn row(
    rid: &str,
    ordinal: u32,
    section: Option<&str>,
    text: &str,
    heading: &str,
    container: Option<&str>,
) -> Value {
    json!({
        "register_id": rid, "act": "fabricated", "collection": "Act",
        "compilation_number": "1", "compilation_date": "2099-07-01",
        "version_is_current": true,
        "row_id": format!("{rid}:{ordinal:04}:{}", section.unwrap_or("-")),
        "section": section, "heading": heading, "container": container,
        "kind": "section", "granularity": "section", "text": text,
        "source_url": format!("https://example.invalid/{rid}.epub"),
        "register_page": format!("https://example.invalid/{rid}"),
        "authorised": false,
    })
}

type Titles = BTreeMap<&'static str, (&'static str, Vec<Value>)>;
type Mutation = Box<dyn Fn(&mut Titles)>;
type Cited = (String, String, Option<String>);
type Counts = &'static [(&'static str, i64)];

fn sample_titles() -> Titles {
    let mut titles = BTreeMap::new();
    titles.insert(ACT, ("Sample Levy Act 2099", vec![
        row(ACT, 1, Some("1"), "This Act is the Sample Levy Act 2099. Divisions 2 and 3 apply, and Subdivision 2-A sets the rules.", "1 Short title", None),
        row(ACT, 2, Some(&format!("2{NBH}1")), &format!("A widget attracts the sample levy. See section 3{NBH}1 and section 5 of the Other Sample Act 2099."), &format!("2{NBH}1 Widgets"), None),
        row(ACT, 3, Some(&format!("3{NBH}1")), &format!("Research entities are covered by paragraph 2{NBH}1(1)(a) of this Act and section 9 of the ITAA 1997. The \u{fb01}nancial year matters."), &format!("3{NBH}1 Research"), None),
        row(ACT, 4, Some("4"), &dictionary(), "4 Definitions", None),
        row(ACT, 5, Some("1"), "A gadget means a thing in this schedule only.", "1 Schedule item", Some("Schedule 1")),
    ]));
    titles.insert(OTHER, ("Other Sample Act 2099", vec![
        row(OTHER, 1, Some("5"), &format!("Refer to section 2{NBH}1 of the Sample Levy Act 2099. See Subdivision 2-A of the Sample Levy Act 2099."), "5 Cross reference", None),
        row(OTHER, 2, Some("6"), "widget means a small device.", "6 Interpretation", None),
    ]));
    titles.insert(
        INSTRUMENT,
        (
            "Sample Levy Rules 2099",
            vec![row(
                INSTRUMENT,
                1,
                Some("1"),
                "Section 1 of the Act and section 1 in Schedule 1 apply.",
                "1 Application",
                None,
            )],
        ),
    );
    titles
}

fn act_structure() -> BTreeMap<usize, Vec<String>> {
    BTreeMap::from([
        (1, vec!["## Part 1\u{2014}Preliminary".to_string()]),
        (
            2,
            vec![
                "## Part 2\u{2014}Levy".into(),
                "### Division 2\u{2014}Widgets".into(),
                format!("#### Subdivision 2{NBH}A\u{2014}Basic rules"),
            ],
        ),
        (
            3,
            vec![
                "### Division 3\u{2014}Research".into(),
                "#### Subdivision B\u{2014}Lettered".into(),
            ],
        ),
        (4, vec!["### Division 6.1\u{2014}Decimal".into()]),
        (5, vec!["## Schedule 1\u{2014}Items".into()]),
    ])
}

fn markdown(name: &str, rows: &[Value], structure: &BTreeMap<usize, Vec<String>>) -> String {
    let mut lines = vec![format!("# {name}")];
    for (ordinal, entry) in rows.iter().enumerate().map(|(i, r)| (i + 1, r)) {
        lines.extend(structure.get(&ordinal).cloned().unwrap_or_default());
        lines.push(format!("##### {}", entry["heading"].as_str().unwrap()));
        lines.push(entry["text"].as_str().unwrap().to_string());
    }
    lines.join("\n\n") + "\n"
}

fn write_corpus(root: &Path, titles: &Titles, jsonl_rows: &[(&str, i64)]) {
    let mut listed = Vec::new();
    for (rid, (name, rows)) in titles {
        let directory = root.join("markdown").join(rid);
        std::fs::create_dir_all(&directory).unwrap();
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        std::fs::write(directory.join("sections.jsonl"), text).unwrap();
        let structure = if *rid == ACT {
            act_structure()
        } else {
            BTreeMap::new()
        };
        std::fs::write(
            directory.join(format!("{rid}.md")),
            markdown(name, rows, &structure),
        )
        .unwrap();
        let count = jsonl_rows
            .iter()
            .find(|(r, _)| r == rid)
            .map_or(rows.len() as i64, |(_, n)| *n);
        listed.push(json!({
            "register_id": rid, "name": name, "collection": "Act",
            "compilation_number": "1", "compilation_date": "2099-07-01",
            "version_is_current": *rid != OTHER, "retrieved": "2099-08-01",
            "jsonl_rows": count,
            "register_page": format!("https://example.invalid/{rid}"),
            "source_url": format!("https://example.invalid/{rid}.epub"),
        }));
    }
    std::fs::write(
        root.join("sources.json"),
        json!({"retrieved": "2099-08-01", "titles": listed}).to_string(),
    )
    .unwrap();
}

struct Case {
    _dir: tempfile::TempDir,
    root: PathBuf,
    out: PathBuf,
}

fn case() -> Case {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("corpus");
    std::fs::create_dir(&root).unwrap();
    let out = dir.path().join("index.sqlite");
    Case {
        root,
        out,
        _dir: dir,
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn build(c: &Case) -> [usize; 4] {
    search::build(&s(&c.root), &s(&c.out)).unwrap()
}

fn built(c: &Case) -> rusqlite::Connection {
    write_corpus(&c.root, &sample_titles(), &[]);
    build(c);
    search::open_index(&s(&c.out)).unwrap()
}

fn value(json: &Json) -> Value {
    serde_json::from_str(&dumps(json, Layout::Canonical)).unwrap()
}

fn values(items: Vec<Json>) -> Vec<Value> {
    items.iter().map(value).collect()
}

fn refused(c: &Case, pattern: &str) {
    let error = search::build(&s(&c.root), &s(&c.out))
        .unwrap_err()
        .to_string();
    assert!(
        regex::Regex::new(pattern).unwrap().is_match(&error),
        "{error:?} !~ {pattern:?}"
    );
    assert!(!c.out.exists());
    let names: Vec<String> = std::fs::read_dir(c.out.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["corpus"]);
}

#[test]
fn build_records_counts_and_source_digests() {
    let c = case();
    write_corpus(&c.root, &sample_titles(), &[]);
    let counts = search::build(&s(&c.root), &s(&c.out)).unwrap();
    assert_eq!((counts[0], counts[1]), (3, 8));
    let connection = search::open_index(&s(&c.out)).unwrap();
    let meta: BTreeMap<String, String> = connection
        .prepare("SELECT key, value FROM meta")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    use sha2::Digest;
    let digest = |p: &Path| -> String {
        sha2::Sha256::digest(std::fs::read(p).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    assert_eq!(meta["sources_sha256"], digest(&c.root.join("sources.json")));
    assert_eq!(meta["corpus_retrieved"], "2099-08-01");
    let sections: String = connection
        .query_row(
            "SELECT sections_sha256 FROM titles WHERE register_id = ?",
            [ACT],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        sections,
        digest(&c.root.join("markdown").join(ACT).join("sections.jsonl"))
    );
    let hidden: Vec<String> = std::fs::read_dir(c.out.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(hidden.is_empty());
}

#[test]
fn an_existing_destination_or_missing_parent_is_refused() {
    let c = case();
    write_corpus(&c.root, &sample_titles(), &[]);
    std::fs::write(&c.out, b"earlier index").unwrap();
    let error = search::build(&s(&c.root), &s(&c.out))
        .unwrap_err()
        .to_string();
    assert!(error.contains("must not already exist"));
    assert_eq!(std::fs::read(&c.out).unwrap(), b"earlier index");
    let absent = c.out.parent().unwrap().join("absent").join("index.sqlite");
    assert!(
        search::build(&s(&c.root), &s(&absent))
            .unwrap_err()
            .to_string()
            .contains("parent directory")
    );
}

#[test]
fn integrity_failures_are_refused_before_anything_is_written() {
    let c = case();
    write_corpus(&c.root, &sample_titles(), &[]);
    std::fs::create_dir(c.root.join("markdown").join("C2099A00009")).unwrap();
    refused(&c, "C2099A00009");

    let cases: Vec<(Mutation, Counts, &str)> = vec![
        (
            Box::new(|t: &mut Titles| {
                let first = t.get(OTHER).unwrap().1[0].clone();
                t.get_mut(OTHER).unwrap().1 = vec![first.clone(), first];
            }),
            &[],
            "expected 'C2099A00002:0002:5'",
        ),
        (
            Box::new(|_t: &mut Titles| {}),
            &[(ACT, 4)],
            "holds 5 rows; sources.json records 4",
        ),
        (
            Box::new(|t: &mut Titles| t.get_mut(OTHER).unwrap().1[0]["register_id"] = json!(ACT)),
            &[],
            "names another title",
        ),
        (
            Box::new(|t: &mut Titles| {
                t.get_mut(OTHER).unwrap().1[1]["compilation_number"] = json!("2")
            }),
            &[],
            "compilation_number differs",
        ),
        (
            Box::new(|t: &mut Titles| {
                t.get_mut(OTHER).unwrap().1[1]
                    .as_object_mut()
                    .unwrap()
                    .remove("authorised");
            }),
            &[],
            "authorised: false",
        ),
    ];
    for (mutate, rows, pattern) in cases {
        let c = case();
        let mut titles = sample_titles();
        mutate(&mut titles);
        write_corpus(&c.root, &titles, rows);
        refused(&c, pattern);
    }
}

#[test]
fn malformed_unreadable_or_foreign_files_are_refused() {
    let c = case();
    write_corpus(&c.root, &sample_titles(), &[]);
    let path = c.root.join("markdown").join(OTHER).join("sections.jsonl");
    let original = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{original}{{not json\n")).unwrap();
    refused(&c, "sections.jsonl:3 is not JSON");
    std::fs::write(&path, b"\n[1]\n").unwrap();
    refused(&c, "sections.jsonl:2 is not a sections.jsonl row");
    std::fs::write(&path, b"\xff\n").unwrap();
    refused(&c, "is not UTF-8");
    std::fs::remove_file(&path).unwrap();
    refused(&c, "cannot read sections.jsonl");

    let c = case();
    write_corpus(&c.root, &sample_titles(), &[]);
    std::fs::remove_file(
        c.root
            .join("markdown")
            .join(OTHER)
            .join(format!("{OTHER}.md")),
    )
    .unwrap();
    refused(&c, &format!("cannot read {OTHER}.md"));
    std::fs::write(c.root.join("sources.json"), r#"{"titles": {}}"#).unwrap();
    refused(&c, "not a finished corpus inventory");
    std::fs::remove_file(c.root.join("sources.json")).unwrap();
    refused(&c, "cannot read sources.json");
}

#[test]
fn query_folds_compatibility_forms_and_ranks_section_matches_first() {
    let c = case();
    let connection = built(&c);
    let ids = |words: &[&str]| -> Vec<Value> {
        values(
            search::query(
                &connection,
                &words.iter().map(|w| w.to_string()).collect::<Vec<_>>(),
                None,
                10,
            )
            .unwrap(),
        )
    };
    assert!(
        ids(&["financial"])
            .iter()
            .any(|h| h["row_id"] == format!("{ACT}:0003:3{NBH}1"))
    );
    assert_eq!(ids(&["2-1"])[0]["row_id"], format!("{ACT}:0002:2{NBH}1"));
    let hits = ids(&["3-1"]);
    assert_eq!(hits[0]["section"], format!("3{NBH}1"));
    assert!(hits.len() > 1);
    for words in [
        vec!["AND("],
        vec!["\"widget"],
        vec!["widget*"],
        vec!["NEAR(widget", "levy)"],
    ] {
        ids(&words);
    }
    let error = search::query(&connection, &["()".into(), "\"".into()], None, 10)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no searchable words"));
}

#[test]
fn query_ranks_current_titles_after_exact_sections_and_before_bm25() {
    let c = case();
    let mut titles = sample_titles();
    // OTHER is superseded and holds the stronger BM25 match, in heading and text.
    titles.get_mut(OTHER).unwrap().1.push(row(
        OTHER,
        3,
        Some("7"),
        "A gizmo is a gizmo.",
        "7 Gizmo",
        None,
    ));
    titles.get_mut(ACT).unwrap().1.push(row(
        ACT,
        6,
        Some("8"),
        "This long provision about the levy mentions a gizmo once, as item 7 does, among many other words.",
        "8 Other matters",
        None,
    ));
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let order = |words: &[&str], stemmed: bool| -> Vec<(Value, Value)> {
        let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        let query = if stemmed {
            search::query_stemmed
        } else {
            search::query
        };
        values(query(&connection, &words, None, 10).unwrap())
            .iter()
            .map(|h| (h["register_id"].clone(), h["version_is_current"].clone()))
            .collect()
    };
    let current_first = [(json!(ACT), json!(true)), (json!(OTHER), json!(false))];
    assert_eq!(order(&["gizmo"], false), current_first);
    assert_eq!(order(&["gizmos"], true), current_first);
    assert_eq!(order(&["gizmos"], true), order(&["gizmos"], true));
    // A superseded title's exact section still precedes a current title's other match.
    let section_first = [(json!(OTHER), json!(false)), (json!(ACT), json!(true))];
    assert_eq!(order(&["7", "gizmo"], false), section_first);
    assert_eq!(order(&["7", "gizmos"], true), section_first);
}

#[test]
fn porter_collisions_are_marked_without_altering_original_text() {
    let c = case();
    let mut titles = sample_titles();
    titles.get_mut(ACT).unwrap().1.push(row(
        ACT,
        6,
        Some("6"),
        "The universe is large.",
        "6 Example",
        None,
    ));
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let words = ["university".to_string()];
    assert!(
        search::query(&connection, &words, None, 10)
            .unwrap()
            .is_empty()
    );
    let hits = values(search::query_stemmed(&connection, &words, None, 10).unwrap());
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["text"], "The universe is large.");
    assert_eq!(hits[0]["stemmed"], true);
    assert_eq!(hits[0]["stem_boundary"], search::STEM_NOTICE);
}

#[test]
fn stemmed_search_is_opt_in_and_keeps_original_words_and_provenance() {
    let c = case();
    let connection = built(&c);
    assert!(
        search::query(&connection, &["researching".into()], None, 10)
            .unwrap()
            .is_empty()
    );
    let dir = c.out.parent().unwrap();
    let (code, out, err) = cli(
        &["query", "index.sqlite", "researching", "--stem", "--json"],
        dir,
    );
    assert_eq!(code, 0, "{out}\n{err}");
    let hits: Vec<Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(hits.len(), 1, "{out}");
    let hit = &hits[0];
    assert_eq!(hit["row_id"], format!("{ACT}:0003:3{NBH}1"));
    assert_eq!(hit["stemmed"], true);
    assert!(hit["stem_boundary"].as_str().unwrap().contains("quotation"));
    assert!(
        hit["text"]
            .as_str()
            .unwrap()
            .starts_with("Research entities")
    );
    assert!(hit["snippet"].as_str().unwrap().contains("[Research]"));
    assert_eq!(hit["authorised"], false);
    assert!(
        hit["sections_sha256"]
            .as_str()
            .is_some_and(|s| s.len() == 64)
    );
    let exact = values(search::query(&connection, &["research".into()], None, 10).unwrap());
    assert_eq!(exact[0]["row_id"], hit["row_id"]);
    assert!(exact[0].get("stemmed").is_none());
    assert!(exact[0].get("stem_boundary").is_none());
    let (code, out, err) = cli(&["query", "index.sqlite", "researching", "--stem"], dir);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Stemmed"), "{out}");
}

#[test]
fn default_query_matches_word_forms_and_marks_them() {
    let c = case();
    let _connection = built(&c);
    let dir = c.out.parent().unwrap();
    let (code, out, err) = cli(&["query", "index.sqlite", "researching", "--json"], dir);
    assert_eq!(code, 0, "{out}\n{err}");
    let hits: Vec<Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(hits.len(), 1, "{out}");
    assert_eq!(hits[0]["row_id"], format!("{ACT}:0003:3{NBH}1"));
    assert_eq!(hits[0]["stemmed"], true);
    assert_eq!(hits[0]["stem_boundary"], search::STEM_NOTICE);
    assert!(hits[0].get("word_form").is_none(), "{out}");
    let (code, out, err) = cli(&["query", "index.sqlite", "researching"], dir);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("matched a word form"), "{out}");
    assert!(out.contains("1. * Sample Levy Act 2099"), "{out}");
    let (code, out, err) = cli(&["query", "index.sqlite", "research", "--json"], dir);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("stemmed"), "{out}");
    let (code, out, err) = cli(&["query", "index.sqlite", "research"], dir);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("word form") && !out.contains("* "), "{out}");
    let (code, out, err) = cli(
        &["query", "index.sqlite", "researching", "--exact", "--json"],
        dir,
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "", "{out}");
    // The title filter binds after the doubled match expression.
    for (title, rows) in [(ACT, 1), (OTHER, 0)] {
        let args = [
            "query",
            "index.sqlite",
            "researching",
            "--title",
            title,
            "--json",
        ];
        let (code, out, err) = cli(&args, dir);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out.lines().count(), rows, "{out}");
    }
    let (code, _, err) = cli(
        &["query", "index.sqlite", "research", "--exact", "--stem"],
        dir,
    );
    assert_ne!(code, 0);
    assert!(
        err.contains("--stem and --exact cannot be combined"),
        "{err}"
    );
}

#[test]
fn word_forms_rank_the_query_words_above_other_forms() {
    let c = case();
    let mut titles = sample_titles();
    let rows = &mut titles.get_mut(ACT).unwrap().1;
    rows.push(row(
        ACT,
        6,
        Some("6"),
        "A deduction is allowed.",
        "6 Allowance",
        None,
    ));
    rows.push(row(
        ACT,
        7,
        Some("7"),
        "Deducting, deducted and deducts: deducting again.",
        "7 Deducting",
        None,
    ));
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let words = ["deduction".to_string()];
    let ids = |hits: Vec<Json>| -> Vec<(Value, Value)> {
        values(hits)
            .iter()
            .map(|h| {
                (
                    h["row_id"].clone(),
                    h.get("stemmed").cloned().unwrap_or(Value::Null),
                )
            })
            .collect()
    };
    let (exact, form) = (
        json!(format!("{ACT}:0006:6")),
        json!(format!("{ACT}:0007:7")),
    );
    // Porter alone ranks the row full of other forms first.
    assert_eq!(
        ids(search::query_stemmed(&connection, &words, None, 10).unwrap())[0].0,
        form
    );
    assert_eq!(
        ids(search::query_word_forms(&connection, &words, None, 10).unwrap()),
        [(exact.clone(), Value::Null), (form.clone(), json!(true))]
    );
    assert_eq!(
        ids(search::query_word_forms(&connection, &words, None, 1).unwrap()),
        [(exact.clone(), Value::Null)]
    );
    assert_eq!(
        ids(search::query(&connection, &words, None, 10).unwrap()),
        [(exact, Value::Null)]
    );
}

#[test]
fn stemmed_search_keeps_title_limit_and_literal_query_contracts() {
    let c = case();
    let _connection = built(&c);
    let dir = c.out.parent().unwrap();
    for (extra, expected) in [
        (vec!["researching", "--title", OTHER], 0),
        (vec!["widgets", "--limit", "1"], 1),
        (vec!["researching", "OR", "widgets"], 0),
    ] {
        let mut args = vec!["query", "index.sqlite", "--stem", "--json"];
        args.extend(extra);
        let (code, out, err) = cli(&args, dir);
        assert_eq!(code, 0, "{out}\n{err}");
        assert_eq!(out.lines().count(), expected, "{out}");
    }
}

#[test]
fn older_schema_indexes_require_an_explicit_rebuild() {
    for old_schema in ["3", "4"] {
        let c = case();
        drop(built(&c));
        let connection = rusqlite::Connection::open(&c.out).unwrap();
        connection
            .execute(
                "UPDATE meta SET value = ?1 WHERE key = 'schema'",
                [old_schema],
            )
            .unwrap();
        // Make the schema-4 fixture representative by removing schema-5 additions.
        connection
            .execute("DROP TABLE unmatched_citations", [])
            .unwrap();
        connection
            .execute(
                "DELETE FROM meta WHERE key = 'unmatched_citations_count'",
                [],
            )
            .unwrap();
        drop(connection);
        let before = std::fs::read(&c.out).unwrap();
        assert!(
            search::open_index(&s(&c.out))
                .unwrap_err()
                .to_string()
                .contains("different schema"),
            "schema {old_schema} must be refused"
        );
        assert_eq!(
            std::fs::read(&c.out).unwrap(),
            before,
            "schema {old_schema} index must stay byte-for-byte unchanged on refusal"
        );
        // Operational rebuild into a new file succeeds as schema 5.
        let rebuilt = c
            .out
            .parent()
            .unwrap()
            .join(format!("rebuilt-{old_schema}.sqlite"));
        search::build(&s(&c.root), &s(&rebuilt)).unwrap();
        let reopened = search::open_index(&s(&rebuilt)).unwrap();
        let schema: String = reopened
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(schema, "5");
    }
}

#[test]
fn hits_carry_provenance_and_respect_title_and_limit() {
    let c = case();
    let connection = built(&c);
    let hits = values(search::query(&connection, &["widget".into()], Some(OTHER), 10).unwrap());
    assert!(hits.iter().all(|h| h["register_id"] == OTHER));
    assert_eq!(hits[0]["authorised"], false);
    assert_eq!(hits[0]["version_is_current"], false);
    for field in [
        "act",
        "compilation_number",
        "compilation_date",
        "retrieved",
        "register_page",
        "source_url",
        "sections_sha256",
        "snippet",
        "text",
    ] {
        assert!(hits[0].get(field).is_some(), "{field}");
    }
    assert_eq!(
        search::query(&connection, &["widget".into()], None, 1)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn retrieval_reference_queries_match_handwritten_membership_and_provenance() {
    let reference: Value = serde_json::from_str(include_str!("fixtures/retrieval_reference.json"))
        .expect("fabricated retrieval reference");
    let c = case();
    let connection = built(&c);
    let queries = reference["queries"].as_array().expect("reference queries");
    assert_eq!(queries.len(), 4);
    for query in queries {
        let words: Vec<String> =
            serde_json::from_value(query["tokens"].clone()).expect("explicit lexical query tokens");
        let hits = values(
            search::query(&connection, &words, query["title"].as_str(), 10)
                .expect("available fabricated index"),
        );
        let mut actual: Vec<&str> = hits
            .iter()
            .map(|hit| hit["row_id"].as_str().expect("row id"))
            .collect();
        let mut expected: Vec<&str> = query["expected_row_ids"]
            .as_array()
            .expect("expected ids")
            .iter()
            .map(|id| id.as_str().expect("expected row id"))
            .collect();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected, "{}", query["question"]);
        for hit in hits {
            for (field, expected) in reference["provenance"].as_object().expect("provenance") {
                assert_eq!(&hit[field], expected, "{}: {field}", query["question"]);
            }
            if let Some(container) = query.get("container") {
                assert_eq!(&hit["container"], container);
            }
        }
    }
}

#[test]
fn retrieval_reference_snapshots_keep_terms_and_provenance_separate() {
    use sha2::Digest;
    let reference: Value = serde_json::from_str(include_str!("fixtures/retrieval_reference.json"))
        .expect("fabricated retrieval reference");
    let snapshots = reference["snapshots"]
        .as_array()
        .expect("reference snapshots");
    assert_eq!(snapshots.len(), 2);
    let mut digests = Vec::new();
    for snapshot in snapshots {
        let c = case();
        let mut titles = sample_titles();
        titles.retain(|rid, _| *rid == ACT);
        let rows = &mut titles.get_mut(ACT).expect("fabricated Act").1;
        for row in rows.iter_mut() {
            row["compilation_number"] = snapshot["compilation_number"].clone();
            row["compilation_date"] = snapshot["compilation_date"].clone();
        }
        rows[1]["text"] = json!(format!(
            "A {} attracts the fabricated sample levy.",
            snapshot["present_term"]
                .as_str()
                .expect("exclusive snapshot term")
        ));
        write_corpus(&c.root, &titles, &[]);
        let sources_path = c.root.join("sources.json");
        let mut sources: Value =
            serde_json::from_slice(&std::fs::read(&sources_path).expect("fabricated sources"))
                .expect("source metadata");
        sources["retrieved"] = snapshot["retrieved"].clone();
        for field in ["compilation_number", "compilation_date", "retrieved"] {
            sources["titles"][0][field] = snapshot[field].clone();
        }
        std::fs::write(&sources_path, sources.to_string()).expect("snapshot source metadata");
        build(&c);
        let connection = search::open_index(&s(&c.out)).expect("snapshot index");
        let present = snapshot["present_term"].as_str().expect("present term");
        let absent = snapshot["absent_term"].as_str().expect("absent term");
        let hits = values(
            search::query(&connection, &[present.into()], Some(ACT), 10).expect("snapshot query"),
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["row_id"], snapshot["expected_row_id"]);
        for field in ["compilation_number", "compilation_date", "retrieved"] {
            assert_eq!(hits[0][field], snapshot[field], "{present}: {field}");
        }
        assert_eq!(hits[0]["authorised"], false);
        assert!(
            search::query(&connection, &[absent.into()], Some(ACT), 10)
                .expect("negative snapshot query")
                .is_empty()
        );
        let sections = std::fs::read(c.root.join("markdown").join(ACT).join("sections.jsonl"))
            .expect("snapshot section bytes");
        let digest: String = sha2::Sha256::digest(sections)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(hits[0]["sections_sha256"], digest);
        digests.push(digest);
    }
    assert_ne!(
        digests[0], digests[1],
        "snapshot identity must change with its bytes"
    );
}

#[test]
fn definitions_split_on_their_opening_words() {
    let found = search::definitions(&dictionary());
    let terms: Vec<&str> = found.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        terms,
        [
            "widget",
            "approved gadget",
            "R&D entity",
            "lodgment day",
            "sample levy",
            "quoted term"
        ]
    );
    let approved = &found[1].1;
    assert_eq!(
        approved.split("\n\n").collect::<Vec<_>>(),
        [
            "approved gadget means a gadget that:",
            "- (a) is listed in the register; and",
            "- (b) is not a *widget.",
            "but does not include a toy."
        ]
    );
    assert!(found[3].1.starts_with("lodgment day: a day"));
    assert!(!found[5].1.contains("(2)"));
    assert_eq!(
        search::definitions(
            "In this Act:\n\n- (a) stray item\n\n\n\nplain text\n\nthing means an item."
        ),
        [("thing".to_string(), "thing means an item.".to_string())]
    );
    let lead = "In this Division, unless the contrary intention appears, thing means an item.";
    assert_eq!(
        search::definitions(lead),
        [("thing".to_string(), lead.to_string())]
    );
}

#[test]
fn definitions_read_dictionary_entries_without_a_defining_verb() {
    let text = "Definitions\n\nadjacent land has the meaning given by subsection 118-120(2).\n\n\
head company:\n\n- (a) of a *consolidated group—has the meaning given by section 703-15; and\n\n\
- (b) of a *MEC group—has the meaning given by section 719-75.\n\n\
IRU is an indefeasible *right to use a telecommunications cable system.\n\n\
market value has a meaning affected by Subdivision 960-S.\n\n\
personal services business has the meanings given by subsection 87-15(1) and section 87-55.\n\n\
in-house software is computer software that you acquire.\n\n\
GST inclusive market value of:\n\n- (a) a supply—means its price; and\n\n\
- (b) an acquisition—means its consideration;\n\nimplementing:\n\n- (c) the agreement.\n\n\
The same-asset roll-overs are listed in section 112-150.";
    let found = search::definitions(text);
    let terms: Vec<&str> = found.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        terms,
        [
            "adjacent land",
            "head company",
            "IRU",
            "market value",
            "personal services business",
            "in-house software",
            "GST inclusive market value"
        ]
    );
    assert_eq!(found[1].1.split("\n\n").count(), 3);
    assert!(found[6].1.contains("implementing:"));
    assert!(found[6].1.ends_with("section 112-150."));
    assert!(search::definitions("A trust is covered if:\n\n- (a) it is a trust.").is_empty());
}

/// Entries from the corpus-2026-11-18 snapshot (ITAA 1997 s 995-1, ITAA 1936 s 6)
/// whose term and qualifier run past 15 words.
#[test]
fn definitions_read_long_qualified_terms() {
    let debit = format!(
        "debit value, of a *superannuation interest that supports an income stream that is, \
         or was at any time, a *capped defined benefit income stream, has the meaning given by \
         section 294{NBH}145."
    );
    let trustee = "trustee in addition to every person appointed or constituted trustee by act \
                   of parties, by order, or declaration of a court, or by operation of law, includes:";
    let text = format!(
        "Definitions\n\n{debit}\n\nexternal indirect equity or loan interest in a *subsidiary \
         member of a *consolidated group or *MEC group has the meaning given by section \
         715{NBH}610 or 719{NBH}775.\n\n{trustee}\n\n- (a) an executor or administrator."
    );
    let found = search::definitions(&text);
    let words: Vec<usize> = found
        .iter()
        .map(|(term, _)| term.split_whitespace().count())
        .collect();
    assert_eq!(words, [24, 17, 26]);
    assert!(
        found[0]
            .0
            .starts_with("debit value, of a superannuation interest")
    );
    assert!(found[2].1.ends_with("an executor or administrator."));
    // A longer run before a defining verb is a sentence, not a term.
    let sentence = format!("{} means nothing.", ["w"; 31].join(" "));
    assert!(search::definitions(&sentence).is_empty());
}

#[test]
fn define_matches_folded_terms_and_prefixes() {
    let c = case();
    let connection = built(&c);
    let found = values(search::define(&connection, "WIDGET", None).unwrap());
    let places: Vec<(Value, Value)> = found
        .iter()
        .map(|d| (d["register_id"].clone(), d["section"].clone()))
        .collect();
    assert_eq!(
        places,
        [(json!(ACT), json!("4")), (json!(OTHER), json!("6"))]
    );
    assert_eq!(found[0]["term"], "widget");
    let terms = |t: &str, title: Option<&str>| -> Vec<Value> {
        values(search::define(&connection, t, title).unwrap())
            .into_iter()
            .map(|d| d["term"].clone())
            .collect()
    };
    assert_eq!(terms("r&d entity", None), [json!("R&D entity")]);
    assert_eq!(
        values(search::define(&connection, "widget", Some(OTHER)).unwrap()).len(),
        1
    );
    assert_eq!(terms("approved", None), [json!("approved gadget")]);
    assert!(terms("approved_", None).is_empty());
    assert!(terms("approved%", None).is_empty());
    assert!(terms("gadget", None).is_empty());
}

fn cited(text: &str) -> Vec<Cited> {
    search::citations(text)
        .into_iter()
        .map(|c| (c.0, c.1, c.2))
        .collect()
}

fn t(kind: &str, key: &str, act: Option<&str>) -> Cited {
    (kind.into(), key.into(), act.map(str::to_string))
}

#[test]
fn citations_name_the_section_and_any_other_instrument() {
    let text = format!(
        "section 8{NBH}1, paragraph 8-1(2)(a) of this Act, section 5 of the Other Sample Act 2099, subsection 995-1(1) of the *ITAA 1997 but includes \
         the rest, section 12-35 in Schedule 1 to the Taxation Administration Act 1953, section 2 of the A New Tax System (Goods and Services Tax) Act 1999, \
         section 3 of the Act (with changes), section 4 in Schedule 2 and subsection (3)."
    );
    let got: Vec<(String, Option<String>)> =
        cited(&text).into_iter().map(|(_, k, a)| (k, a)).collect();
    let expected: Vec<(String, Option<String>)> = [
        ("8-1", None),
        ("8-1", None),
        ("5", Some("Other Sample Act 2099")),
        ("995-1", Some("ITAA 1997")),
        ("12-35", Some("Taxation Administration Act 1953")),
        (
            "2",
            Some("A New Tax System (Goods and Services Tax) Act 1999"),
        ),
        ("3", Some("Act")),
        ("4", None),
    ]
    .into_iter()
    .map(|(k, a)| (k.to_string(), a.map(str::to_string)))
    .collect();
    assert_eq!(got, expected);
}

#[test]
fn a_title_named_after_a_list_binds_every_item() {
    let itaa = Some("Income Tax Assessment Act 1936");
    assert_eq!(
        cited(
            "subsections 6(1) and (4) and 6BA(5) and section 94L of the Income Tax Assessment Act 1936"
        ),
        [
            t("section", "6", itaa),
            t("section", "6BA", itaa),
            t("section", "94L", itaa)
        ]
    );
    assert_eq!(
        cited("paragraphs 8-1(2)(a) and (b) of the ITAA 1997"),
        [t("section", "8-1", Some("ITAA 1997"))]
    );
    let found = search::citations("subsection 6(1) or (2) of the ITAA 1936 applies");
    assert_eq!(found[0].3, "subsection 6(1) or (2) of the ITAA 1936");
    assert_eq!(found[0].4, "subsection 6(1) or (2) of the ITAA 1936".len());
    // A comma, with or without `and`, does not join a later citation to the list.
    assert_eq!(
        cited("It applies to section 6, and section 7 of the Other Sample Act 2099 applies."),
        [
            t("section", "6", None),
            t("section", "7", Some("Other Sample Act 2099"))
        ]
    );
    assert_eq!(
        cited("Subject to section 6, section 7 of the Other Sample Act 2099 applies."),
        [
            t("section", "6", None),
            t("section", "7", Some("Other Sample Act 2099"))
        ]
    );
    // A singular or modal verb after the title makes the last item a clause's subject;
    // a plural verb keeps the list whole.
    for sentence in [
        "It applies to section 6 and section 7 of the Other Sample Act 2099 applies.",
        "It applies to section 6 or section 7 of the Other Sample Act 2099 does not.",
        "It applies to section 6 and section 7 of the Other Sample Act 2099 may apply.",
    ] {
        assert_eq!(
            cited(sentence),
            [
                t("section", "6", None),
                t("section", "7", Some("Other Sample Act 2099"))
            ],
            "{sentence}"
        );
    }
    assert_eq!(
        cited("section 6 and section 7 of the Other Sample Act 2099 do not apply."),
        [
            t("section", "6", Some("Other Sample Act 2099")),
            t("section", "7", Some("Other Sample Act 2099"))
        ]
    );
    // Items numbered unlike the first belong to different titles.
    assert_eq!(
        cited("section 23AI or section 768-5 of the ITAA 1997"),
        [
            t("section", "23AI", None),
            t("section", "768-5", Some("ITAA 1997"))
        ]
    );
    assert_eq!(
        cited("section 5 of this Act and section 6 of the ITAA 1936"),
        [
            t("section", "5", None),
            t("section", "6", Some("ITAA 1936"))
        ]
    );
}

/// Sentences from the corpus-2026-11-18 snapshot whose earlier items now take
/// the trailing title; each was read and belongs to it.
#[test]
fn snapshot_lists_bind_their_earlier_items_to_the_named_title() {
    let itaa = Some("Income Tax Assessment Act 1997");
    assert_eq!(
        cited(&format!(
            "exempt from tax by virtue of the operation of Subdivision 50{NBH}A or section \
             51{NBH}5, 51{NBH}10 or 51{NBH}30 of the Income Tax Assessment Act 1997;"
        )),
        [
            t("subdivision", "50-A", itaa),
            t("section", "51-5", itaa),
            t("section", "51-10", itaa),
            t("section", "51-30", itaa)
        ]
    );
    assert_eq!(
        cited(&format!(
            "expenditure taken under sections 70{NBH}90 and 70{NBH}95 and subsection \
             70{NBH}100(3) of the Income Tax Assessment Act 1997 to have been incurred"
        )),
        [
            t("section", "70-90", itaa),
            t("section", "70-95", itaa),
            t("section", "70-100", itaa)
        ]
    );
    let small = Some("Small Superannuation Accounts Act 1995");
    assert_eq!(
        cited(
            "A payment to you under section 68 or subsection 76(7) of the Small Superannuation \
             Accounts Act 1995."
        ),
        [t("section", "68", small), t("section", "76", small)]
    );
}

#[test]
fn lists_and_lookalikes_are_read_as_python_read_them() {
    let cases: Vec<(String, Vec<Cited>)> = vec![
        (
            "sections 8-1 and 8-5 apply".into(),
            vec![t("section", "8-1", None), t("section", "8-5", None)],
        ),
        (
            format!("sections 8{NBH}1, 8{NBH}5 and 8{NBH}10 of the ITAA 1997."),
            vec![
                t("section", "8-1", Some("ITAA 1997")),
                t("section", "8-5", Some("ITAA 1997")),
                t("section", "8-10", Some("ITAA 1997")),
            ],
        ),
        (
            "subsections 6-5(2), 6-10(4), or 6-15(1)".into(),
            vec![
                t("section", "6-5", None),
                t("section", "6-10", None),
                t("section", "6-15", None),
            ],
        ),
        (
            "Section 23 and section 23AA".into(),
            vec![t("section", "23", None), t("section", "23AA", None)],
        ),
        (
            "Divisions 40, 43 or 83A of this Act".into(),
            vec![
                t("division", "40", None),
                t("division", "43", None),
                t("division", "83A", None),
            ],
        ),
        (
            format!("Subdivisions 20-A and 20{NBH}B"),
            vec![
                t("subdivision", "20-A", None),
                t("subdivision", "20-B", None),
            ],
        ),
        (
            "Division 40 and Subdivision 20-A".into(),
            vec![t("division", "40", None), t("subdivision", "20-A", None)],
        ),
        ("section 10.".into(), vec![t("section", "10", None)]),
        ("section 8-10.".into(), vec![t("section", "8-10", None)]),
        (
            "section 123 and Division 10A".into(),
            vec![t("section", "123", None), t("division", "10A", None)],
        ),
        (
            "sections 8-1 to 8-10".into(),
            vec![t("section", "8-1", None)],
        ),
        (
            "section 8-1 and 2 other provisions".into(),
            vec![t("section", "8-1", None)],
        ),
        (
            "section 23 and 2-1 apply".into(),
            vec![t("section", "23", None)],
        ),
        (
            "subsections 8-1(1) and (2)".into(),
            vec![t("section", "8-1", None)],
        ),
        (
            "section 8-1, the Commissioner".into(),
            vec![t("section", "8-1", None)],
        ),
        (
            "Subdivision B of Division 3".into(),
            vec![t("division", "3", None)],
        ),
        ("Division 6.1 applies".into(), vec![]),
        (
            "Division 8-1, Subdivision 40 and section 20-A".into(),
            vec![],
        ),
        ("this Division, the Subdivision and Part 3-1".into(), vec![]),
        ("the divisional manager 4 and subsectional 5".into(), vec![]),
    ];
    for (text, expected) in cases {
        assert_eq!(cited(&text), expected, "{text}");
    }
    for keyword in ["section", "Division"] {
        for label in ["10.1", "123.45", "10A.1"] {
            assert!(
                cited(&format!("{keyword} {label} applies.")).is_empty(),
                "{keyword} {label}"
            );
        }
    }
    for label in ["8-10.1".to_string(), format!("8{NBH}10.1")] {
        assert!(cited(&format!("section {label} applies.")).is_empty());
    }
}

#[test]
fn structure_follows_the_markdown_headings() {
    let c = case();
    let connection = built(&c);
    let places: Vec<(Option<String>, Option<String>)> = connection
        .prepare("SELECT division_key, subdivision_key FROM rows WHERE register_id = ? ORDER BY id")
        .unwrap()
        .query_map([ACT], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let o = |d: Option<&str>, s: Option<&str>| (d.map(str::to_string), s.map(str::to_string));
    assert_eq!(
        places,
        [
            o(None, None),
            o(Some("2"), Some("2-A")),
            o(Some("3"), None),
            o(None, None),
            o(None, None)
        ]
    );
    let rows: Vec<Json> = ["Introductory material", "1  Short\ntitle", "1 Short title"]
        .iter()
        .map(|h| loads_standard(&json!({"heading": h}).to_string()).unwrap())
        .collect();
    let (found, failure) =
        search::structure(&rows, "### Division 7A\u{2014}Loans\n##### 1 Short title\n");
    assert!(failure.is_none());
    assert_eq!(found, [o(None, None), o(Some("7A"), None), o(None, None)]);
}

#[test]
fn refs_resolve_within_and_across_titles() {
    let c = case();
    let connection = built(&c);
    let report = value(&search::refs(&connection, &format!("{ACT}:0002:2{NBH}1")).unwrap());
    assert_eq!(
        (report["division"].clone(), report["subdivision"].clone()),
        (json!("2"), json!("2-A"))
    );
    let cites: Vec<(Value, Vec<Value>)> = report["cites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["register_id"].clone(),
                c["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r["row_id"].clone())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        cites,
        [
            (json!(ACT), vec![json!(format!("{ACT}:0003:3{NBH}1"))]),
            (json!(OTHER), vec![json!(format!("{OTHER}:0001:5"))])
        ]
    );
    let mut cited_by: Vec<(String, String)> = report["cited_by"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["row_id"].as_str().unwrap().into(),
                c["kind"].as_str().unwrap().into(),
            )
        })
        .collect();
    cited_by.sort();
    cited_by.dedup();
    let pair = |r: String, k: &str| (r, k.to_string());
    assert_eq!(
        cited_by,
        [
            pair(format!("{ACT}:0001:1"), "division"),
            pair(format!("{ACT}:0001:1"), "subdivision"),
            pair(format!("{ACT}:0003:3{NBH}1"), "section"),
            pair(format!("{ACT}:0004:4"), "section"),
            pair(format!("{OTHER}:0001:5"), "section"),
            pair(format!("{OTHER}:0001:5"), "subdivision"),
        ]
    );
    let cites =
        value(&search::refs(&connection, &format!("{ACT}:0001:1")).unwrap())["cites"].clone();
    let got: Vec<(Value, Value, Vec<Value>)> = cites
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["kind"].clone(),
                c["key"].clone(),
                c["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r["row_id"].clone())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                json!("division"),
                json!("2"),
                vec![json!(format!("{ACT}:0002:2{NBH}1"))]
            ),
            (
                json!("division"),
                json!("3"),
                vec![json!(format!("{ACT}:0003:3{NBH}1"))]
            ),
            (
                json!("subdivision"),
                json!("2-A"),
                vec![json!(format!("{ACT}:0002:2{NBH}1"))]
            ),
        ]
    );
    let across = value(&search::refs(&connection, &format!("{OTHER}:0001:5")).unwrap());
    let got: Vec<(Value, Value, usize)> = across["cites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["kind"].clone(),
                c["register_id"].clone(),
                c["rows"].as_array().unwrap().len(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (json!("section"), json!(ACT), 1),
            (json!("subdivision"), json!(ACT), 1)
        ]
    );
    assert_eq!(
        across["cites"][0]["rows"][0]["row_id"],
        format!("{ACT}:0002:2{NBH}1")
    );
}

#[test]
fn unresolved_and_repeated_targets_are_reported_as_they_are() {
    let c = case();
    let connection = built(&c);
    let report = value(&search::refs(&connection, &format!("{ACT}:0003:3{NBH}1")).unwrap());
    let unresolved: Vec<(Value, Value)> = report["cites"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["register_id"].is_null())
        .map(|c| (c["cited_act"].clone(), c["rows"].clone()))
        .collect();
    assert_eq!(unresolved, [(json!("ITAA 1997"), json!([]))]);
    let rules = value(&search::refs(&connection, &format!("{INSTRUMENT}:0001:1")).unwrap());
    let acts: Vec<Value> = rules["cites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["cited_act"].clone())
        .collect();
    assert_eq!(acts, [json!("Act"), Value::Null]);
    assert_eq!(
        rules["cites"][1]["rows"][0]["row_id"],
        format!("{INSTRUMENT}:0001:1")
    );
    assert!(
        search::refs(&connection, "C2099A00001:0099:9")
            .unwrap_err()
            .to_string()
            .contains("not in the index")
    );
    assert_eq!(
        value(&search::refs(&connection, &format!("{ACT}:0001:1")).unwrap())["cited_by"],
        json!([])
    );
}

/// Each listed abbreviation, then the title it stands for as the committed manifest records it.
const ABBREVIATED: [(&str, &str, &str); 5] = [
    ("ITAA 1997", "C2004A05138", "Income Tax Assessment Act 1997"),
    ("ITAA 1936", "C1936A00027", "Income Tax Assessment Act 1936"),
    (
        "TAA 1953",
        "C1953A00001",
        "Taxation Administration Act 1953",
    ),
    (
        "GST Act",
        "C2004A00446",
        "A New Tax System (Goods and Services Tax) Act 1999",
    ),
    (
        "FBTAA 1986",
        "C2004A03280",
        "Fringe Benefits Tax Assessment Act 1986",
    ),
];

/// (cited name, register id, target row count) for each citation in a `refs` report.
fn cited_names(report: &Value) -> Vec<(Value, Value, usize)> {
    report["cites"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["cited_act"].clone(),
                c["register_id"].clone(),
                c["rows"].as_array().unwrap().len(),
            )
        })
        .collect()
}

#[test]
fn listed_abbreviations_resolve_and_any_other_name_stays_as_cited() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fadden")
        .join("manifest_md.json");
    let manifest: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let c = case();
    let mut titles = Titles::new();
    for (_, rid, name) in ABBREVIATED {
        let held: Vec<&Value> = manifest
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["name"] == name)
            .collect();
        assert_eq!(held.len(), 1, "{name}");
        assert_eq!(held[0]["id"], rid, "{name}");
        let text = row(rid, 1, Some("1"), "Fabricated text.", "1 Text", None);
        titles.insert(rid, (name, vec![text]));
    }
    let text = "section 1 of the ITAA 1997, section 1 of the ITAA 1936, section 1 in Schedule 1 to the TAA 1953, \
        section 1 of the *GST Act, section 1 of the FBTAA 1986, section 1 of ITAA\n1997, section 1 of the ITAA  1936, \
        section 1 of the TAA\u{a0}1953, section 1 of the Itaa 1997, section 1 of the ITAA 2097, \
        section 1 of the Income Tax Assessment Act, section 1 of the GST Act 1999.";
    let citing = row(OTHER, 1, Some("5"), text, "5 Citations", None);
    titles.insert(OTHER, ("Other Sample Act 2099", vec![citing]));
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let got = cited_names(&value(
        &search::refs(&connection, &format!("{OTHER}:0001:5")).unwrap(),
    ));
    let mut expected: Vec<(Value, Value, usize)> = ABBREVIATED
        .iter()
        .map(|(abbreviation, rid, _)| (json!(abbreviation), json!(rid), 1))
        .collect();
    for (variant, rid) in [
        ("ITAA 1997", "C2004A05138"),
        ("ITAA 1936", "C1936A00027"),
        ("TAA 1953", "C1953A00001"),
    ] {
        expected.push((json!(variant), json!(rid), 1));
    }
    for unlisted in [
        "Itaa 1997",
        "ITAA 2097",
        "Income Tax Assessment Act",
        "GST Act 1999",
    ] {
        expected.push((json!(unlisted), Value::Null, 0));
    }
    assert_eq!(got, expected);
}

#[test]
fn an_abbreviation_resolves_only_before_what_ends_a_name() {
    let c = case();
    let mut titles = Titles::new();
    for (_, rid, name) in [ABBREVIATED[0], ABBREVIATED[1], ABBREVIATED[3]] {
        let text = row(rid, 1, Some("1"), "Fabricated text.", "1 Text", None);
        titles.insert(rid, (name, vec![text]));
    }
    let text = "section 1 of the ITAA 1997 Amendment Act 2025, section 1 of the GST Act Amendment Act 2025, \
        section 1 of the GST Act Transitional Amendment Act 2025, section 1 of the ITAA 1997\nAmendment Act 2025, \
        section 1 of the ITAA 1997 and Other Legislation Amendment Act 2025, \
        section 1 of the ITAA 1997\n\nThe next paragraph, section 1 of the ITAA 1997 and the GST Act, \
        section 1 of the GST Act and the ITAA 1997, section 1 of the ITAA 1997 and Division 7A, \
        section 1 of the ITAA 1997 (No. 2) Amendment Act 2025, section 1 of the ITAA 1997 2025 Amendment Act 2025, \
        section 1 of the ITAA 1997-2, section 1 of the ITAA 1997 and ITAA 1936 Amendment Act 2025, \
        section 1 of the ITAA 1997 and Income Tax Assessment Act 1936 Amendment Act 2025, \
        section 1 of the ITAA 1997 and GST Act Transitional Amendment Act 2025, \
        section 1 of the ITAA 1997 (Cth) Amendment Act 2025, section 1 of the ITAA 1997 (Cth), \
        section 1 of the GST Act (other than paragraph (a)) applies, \
        section 1 of the ITAA 1997 and section 2 of the GST Act, section 1 of the ITAA 1997 s 8-1, \
        section 1 of the ITAA 1997";
    let citing = row(OTHER, 1, Some("5"), text, "5 Citations", None);
    titles.insert(OTHER, ("Other Sample Act 2099", vec![citing]));
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let report = value(&search::refs(&connection, &format!("{OTHER}:0001:5")).unwrap());
    let blocked = |name: &str| (json!(name), Value::Null, 0);
    let itaa = (json!("ITAA 1997"), json!("C2004A05138"), 1);
    let gst = |rows| (json!("GST Act"), json!("C2004A00446"), rows);
    assert_eq!(
        cited_names(&report),
        [
            blocked("ITAA 1997"),
            blocked("GST Act Amendment Act 2025"),
            blocked("GST Act"),
            blocked("ITAA 1997"),
            blocked("ITAA 1997"),
            // A citation ending a paragraph before one that opens with a capital: the accepted cost.
            blocked("ITAA 1997"),
            itaa.clone(),
            gst(1),
            itaa.clone(),
            (Value::Null, json!(OTHER), 0),
            // `(No. 2)`, a year, `-2`, 3 names after `and` that run on, `(Cth) Amendment Act 2025`.
            blocked("ITAA 1997"),
            blocked("ITAA 1997"),
            blocked("ITAA 1997"),
            blocked("ITAA 1997"),
            blocked("ITAA 1997"),
            blocked("ITAA 1997"),
            blocked("ITAA 1997"),
            // `(Cth)`, a parenthesised note, then `and` before a lower-case word.
            itaa.clone(),
            gst(1),
            itaa.clone(),
            gst(0),
            itaa.clone(),
            itaa,
        ]
    );
}

fn rows_with_division(c: &Case, rows: Vec<Value>, heading_at: usize, division: &str) {
    let mut titles = Titles::new();
    titles.insert(ACT, ("Sample Levy Act 2099", rows.clone()));
    write_corpus(&c.root, &titles, &[]);
    let structure = BTreeMap::from([(
        heading_at,
        vec![format!("### Division {division}\u{2014}Items")],
    )]);
    std::fs::write(
        c.root.join("markdown").join(ACT).join(format!("{ACT}.md")),
        markdown("Sample Levy Act 2099", &rows, &structure),
    )
    .unwrap();
}

#[test]
fn decimal_divisions_create_no_references() {
    let c = case();
    rows_with_division(
        &c,
        vec![
            row(ACT, 1, Some("1"), "Division 10.1 applies.", "1 Scope", None),
            row(ACT, 2, Some("2"), "Text.", "2 Item", None),
        ],
        2,
        "1",
    );
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    assert_eq!(
        value(&search::refs(&connection, &format!("{ACT}:0001:1")).unwrap())["cites"],
        json!([])
    );
    assert_eq!(
        value(&search::refs(&connection, &format!("{ACT}:0002:2")).unwrap())["cited_by"],
        json!([])
    );
}

fn cli(args: &[&str], cwd: &Path) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_fadden"))
        .arg("search")
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    (
        out.status.code().unwrap(),
        text(&out.stdout),
        text(&out.stderr),
    )
}

#[test]
fn text_output_shortens_a_long_target_list() {
    let c = case();
    let mut rows = vec![row(
        ACT,
        1,
        Some("1"),
        "Division 5 applies.",
        "1 Scope",
        None,
    )];
    for n in 2..9 {
        rows.push(row(
            ACT,
            n,
            Some(&format!("5-{n}")),
            "Text.",
            &format!("5-{n} Item"),
            None,
        ));
    }
    rows_with_division(&c, rows, 2, "5");
    build(&c);
    let dir = c.out.parent().unwrap();
    let (code, out, _) = cli(&["refs", "index.sqlite", &format!("{ACT}:0001:1")], dir);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("cites division 5 (Division 5): {ACT}:0002:5-2, ")));
    assert!(out.contains("and 2 more"));
    let (_, out, _) = cli(&["refs", "index.sqlite", &format!("{ACT}:0002:5-2")], dir);
    assert!(out.contains(&format!("cited by {ACT}:0001:1 (1 Scope): Division 5")));
}

#[test]
fn commands_print_provenance_and_the_notice() {
    let c = case();
    write_corpus(&c.root, &sample_titles(), &[]);
    let dir = c.out.parent().unwrap().to_path_buf();
    let (code, out, _) = cli(&["build", "corpus", "--out", "index.sqlite"], &dir);
    assert_eq!(
        (code, out.as_str()),
        (
            0,
            "indexed 3 titles, 8 rows, 7 definitions and 13 section references\n"
        )
    );
    for argv in [
        vec!["query", "index.sqlite", "widget"],
        vec!["define", "index.sqlite", "approved", "gadget"],
        vec!["refs", "index.sqlite", &format!("{ACT}:0002:2{NBH}1")],
    ] {
        let (code, out, _) = cli(&argv, &dir);
        assert_eq!(code, 0);
        assert!(out.contains(search::NOTICE));
        assert!(out.contains("2099-08-01"));
    }
    let (_, out, _) = cli(&["define", "index.sqlite", "gadget"], &dir);
    assert!(out.contains("not a finding that it has its ordinary meaning"));
    let (_, out, _) = cli(&["--help"], &dir);
    assert!(out.contains("{build,query,define,refs}"));
}

#[test]
fn json_output_is_one_object_per_line() {
    let c = case();
    built(&c);
    let dir = c.out.parent().unwrap();
    let (code, out, _) = cli(&["query", "index.sqlite", "widget", "--json"], dir);
    assert_eq!(code, 0);
    let hits: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(!hits.is_empty() && hits.iter().all(|h| h["authorised"] == false));
    let (_, out, _) = cli(
        &["refs", "index.sqlite", &format!("{ACT}:0001:1"), "--json"],
        dir,
    );
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap()["cited_by"],
        json!([])
    );
    let (_, out, _) = cli(&["define", "index.sqlite", "widget", "--json"], dir);
    let rids: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["register_id"].clone())
        .collect();
    assert_eq!(rids, [json!(ACT), json!(OTHER)]);
    assert_eq!(
        cli(&["define", "index.sqlite", "*"], dir),
        (1, String::new(), "error: the term is empty\n".into())
    );
}

#[test]
fn define_follow_resolves_a_definition_to_the_provision_it_names() {
    let c = case();
    let _connection = built(&c);
    let dir = c.out.parent().unwrap();
    let args = ["define", "index.sqlite", "widget", "--title", ACT, "--json"];
    let (code, out, err) = cli(&args, dir);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("refers_to"), "{out}");
    let (code, out, err) = cli(&[&args[..], &["--follow"]].concat(), dir);
    assert_eq!(code, 0, "{err}");
    let hit: Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    let cited = &hit["refers_to"];
    assert_eq!(cited.as_array().unwrap().len(), 1, "{out}");
    assert_eq!(cited[0]["key"], "2-1");
    assert_eq!(cited[0]["register_id"], ACT);
    assert_eq!(cited[0]["rows"][0]["row_id"], format!("{ACT}:0002:2{NBH}1"));
    let (code, out, err) = cli(
        &[
            "define",
            "index.sqlite",
            "widget",
            "--title",
            ACT,
            "--follow",
        ],
        dir,
    );
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!(
            "cites section 2-1 (section 2{NBH}1): {ACT}:0002:2{NBH}1"
        )),
        "{out}"
    );
    // A definition citing nothing lists nothing.
    let (_, out, _) = cli(
        &[
            "define",
            "index.sqlite",
            "lodgment",
            "day",
            "--follow",
            "--json",
        ],
        dir,
    );
    let hit: Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    assert_eq!(hit["refers_to"], json!([]));
}

#[test]
fn refs_terms_reads_where_each_asterisked_term_ends() {
    let c = case();
    let mut titles = sample_titles();
    let rows = &mut titles.get_mut(ACT).unwrap().1;
    rows.push(row(
        ACT,
        6,
        Some("6"),
        "cost base of a widget has the meaning given by section 2\u{2011}1.",
        "6 Definitions",
        None,
    ));
    rows.push(row(
        ACT,
        7,
        Some("7"),
        "Each *approved gadgets list, every *widget, the *R&D entity, the *cost base of \
         the old widget and an *unheard of thing; then a * star and *widget again.",
        "7 Uses",
        None,
    ));
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let (terms, unresolved) = search::defined_terms(&connection, &format!("{ACT}:0007:7")).unwrap();
    let terms = values(terms);
    let found: Vec<(&str, &str)> = terms
        .iter()
        .map(|t| (t["term"].as_str().unwrap(), t["match"].as_str().unwrap()))
        .collect();
    assert_eq!(
        found,
        [
            ("approved gadgets", "singular"),
            ("widget", "term"),
            ("R&D entity", "term"),
            ("cost base", "without qualifier"),
        ]
    );
    assert_eq!(unresolved, 1);
    assert_eq!(
        terms[1]["definitions"][0]["row_id"],
        format!("{ACT}:0004:4")
    );
    assert_eq!(terms[1]["definitions"][0]["term"], "widget");
    assert_eq!(
        terms[3]["definitions"][0]["row_id"],
        format!("{ACT}:0006:6")
    );
    let dir = c.out.parent().unwrap();
    let row_id = format!("{ACT}:0007:7");
    let (code, out, err) = cli(&["refs", "index.sqlite", &row_id], dir);
    assert_eq!(code, 0, "{err}");
    assert!(!out.contains("uses *"), "{out}");
    let (code, out, err) = cli(&["refs", "index.sqlite", &row_id, "--terms"], dir);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(&format!(
            "  uses *widget: defined in {ACT}:0004:4 (4 Definitions)"
        )),
        "{out}"
    );
    assert!(
        out.contains("*cost base, matched without its qualifier"),
        "{out}"
    );
    assert!(
        out.contains("  1 asterisked terms matched no definition"),
        "{out}"
    );
    let (_, out, _) = cli(&["refs", "index.sqlite", &row_id, "--terms", "--json"], dir);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["terms"].as_array().unwrap().len(), 4);
    assert_eq!(report["unresolved_terms"], 1);
}

#[test]
fn a_plural_term_prefers_dropping_s_and_says_it_was_read_as_singular() {
    let c = case();
    let mut titles = sample_titles();
    let rows = &mut titles.get_mut(ACT).unwrap().1;
    rows.push(row(
        ACT,
        6,
        Some("6"),
        &format!(
            "rat means a rodent.\n\nrate means a percentage.\n\n\
             levy has the meaning given by sections 2{NBH}1 and 3{NBH}1."
        ),
        "6 Definitions",
        None,
    ));
    rows.push(row(ACT, 7, Some("7"), "The *rates apply.", "7 Rates", None));
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let (terms, _) = search::defined_terms(&connection, &format!("{ACT}:0007:7")).unwrap();
    let terms = values(terms);
    assert_eq!(terms[0]["match"], "singular");
    assert_eq!(terms[0]["definitions"][0]["term"], "rate");
    // A definition naming a list of sections reaches each of them.
    let args = ["define", "index.sqlite", "levy", "--follow", "--json"];
    let (code, out, err) = cli(&args, c.out.parent().unwrap());
    assert_eq!(code, 0, "{err}");
    let hit: Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    let reached: Vec<&Value> = hit["refers_to"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["rows"][0]["row_id"])
        .collect();
    assert_eq!(
        reached,
        [
            &json!(format!("{ACT}:0002:2{NBH}1")),
            &json!(format!("{ACT}:0003:3{NBH}1"))
        ]
    );
}

#[test]
fn schedule_1_terms_fall_back_to_the_itaa_1997_dictionary() {
    const TAA: &str = "C1953A00001";
    let c = case();
    let mut titles = Titles::new();
    titles.insert(
        ITAA,
        (
            "Income Tax Assessment Act 1997",
            vec![row(
                ITAA,
                1,
                Some(&format!("995{NBH}1")),
                "In this Act:\n\nentity has the meaning given by section 960\u{2011}100.",
                &format!("995{NBH}1 Definitions"),
                None,
            )],
        ),
    );
    titles.insert(
        TAA,
        (
            "Taxation Administration Act 1953",
            vec![
                row(
                    TAA,
                    1,
                    Some(&format!("8{NBH}1")),
                    "An *entity must keep records.",
                    "8\u{2011}1 Records",
                    None,
                ),
                row(
                    TAA,
                    2,
                    Some("8AA"),
                    "An *entity outside Schedule 1.",
                    "8AA Other",
                    None,
                ),
            ],
        ),
    );
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let (terms, unresolved) =
        search::defined_terms(&connection, &format!("{TAA}:0001:8{NBH}1")).unwrap();
    let terms = values(terms);
    assert_eq!(unresolved, 0);
    assert_eq!(terms[0]["term"], "entity");
    assert_eq!(terms[0]["definitions"][0]["register_id"], ITAA);
    // Only Schedule 1 borrows the ITAA 1997's meanings (TAA 1953 s 3AA(2)).
    let outside = search::defined_terms(&connection, &format!("{TAA}:0002:8AA")).unwrap();
    assert_eq!(outside, (vec![], 1));
    // The ITAA 1997 itself does not borrow from the TAA.
    assert!(search::defined_terms(&connection, &format!("{ITAA}:0001:995{NBH}1")).is_ok());
    assert!(search::defined_terms(&connection, "C2099A09999:0001:1").is_err());
}

#[test]
fn errors_exit_one_without_a_traceback() {
    let c = case();
    std::fs::write(&c.out, b"not sqlite").unwrap();
    let dir = c.out.parent().unwrap();
    for argv in [
        vec!["query", "index.sqlite", "widget"],
        vec!["query", "absent.sqlite", "widget"],
        vec!["build", "corpus", "--out", "index.sqlite"],
    ] {
        let (code, out, err) = cli(&argv, dir);
        assert_eq!((code, out.as_str()), (1, ""), "{argv:?}");
        assert!(err.starts_with("error: "));
    }
}

#[test]
fn an_index_from_another_schema_is_refused() {
    let c = case();
    built(&c);
    let connection = rusqlite::Connection::open(&c.out).unwrap();
    connection
        .execute("UPDATE meta SET value = '0' WHERE key = 'schema'", [])
        .unwrap();
    drop(connection);
    assert!(
        search::open_index(&s(&c.out))
            .unwrap_err()
            .to_string()
            .contains("different schema")
    );
}

#[test]
fn a_failed_write_leaves_no_staging_file() {
    // The Python test made os.link fail; here a value SQLite cannot bind fails
    // the write after the staging file exists, which takes the same cleanup.
    let c = case();
    write_corpus(&c.root, &sample_titles(), &[]);
    let path = c.root.join("sources.json");
    let mut sources: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    sources["titles"][0]["collection"] = json!([]);
    std::fs::write(&path, sources.to_string()).unwrap();
    refused(&c, "type 'list' is not supported");
}

/// (line, key, outcome, row ids) for each citation in `draft`.
fn checked(
    connection: &rusqlite::Connection,
    draft: &str,
    title: Option<&str>,
) -> Vec<(u64, String, String, Vec<String>)> {
    values(search::cite_check(connection, draft, title).unwrap())
        .iter()
        .map(|item| {
            (
                item["line"].as_u64().unwrap(),
                item["key"].as_str().unwrap().to_string(),
                item["outcome"].as_str().unwrap().to_string(),
                item["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|row| row.as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn cite_check_gives_each_citation_one_outcome_against_the_build() {
    let c = case();
    let connection = built(&c);
    let draft = [
        "See section 2-1 of the Sample Levy Act 2099.",
        "See section 1 of the Sample Levy Act 2099.",
        "See Division 2 of the Sample Levy Act 2099.",
        "See section 5 of the Other Sample Act 2099.",
        "See section 9 of the Sample Levy Act 2099.",
        "See section 9 of the Fabricated Missing Act 2099.",
        "See section 2-1.",
        "See sections 2-1 to 3-1 of the Sample Levy Act 2099.",
        "See sections 2-1 and 3-1 of the Sample Levy Act 2099.",
    ]
    .join("\n");
    let report = checked(&connection, &draft, None);
    let outcomes: Vec<(u64, &str, &str)> = report
        .iter()
        .map(|(line, key, outcome, _)| (*line, key.as_str(), outcome.as_str()))
        .collect();
    assert_eq!(
        outcomes,
        [
            (1, "2-1", "resolved"),
            (2, "1", "ambiguous"),
            (3, "2", "container_level"),
            (4, "5", "superseded"),
            (5, "9", "not_held"),
            (6, "9", "not_held"),
            (7, "2-1", "ambiguous"),
            (8, "2-1", "multi_section"),
            (9, "2-1", "resolved"),
            (9, "3-1", "resolved"),
        ]
    );
    assert_eq!(report[0].3, [format!("{ACT}:0002:2{NBH}1")]);
    assert_eq!(report[1].3.len(), 2);
    assert!(report[4].3.is_empty());
    let scoped = checked(&connection, "See section 2-1 and section 5.", Some(ACT));
    assert_eq!(scoped[0].2, "assumed");
    assert_eq!(scoped[1].2, "not_held");
}

#[test]
fn cite_check_reads_each_citation_in_its_own_sentence_and_line() {
    let c = case();
    let connection = built(&c);
    let draft = "See section 2-1.\nThe Other Sample Act 2099 applies to section 2-1.\n\n\
See section 2-1.\nAnd see section 2-1";
    let report = values(search::cite_check(&connection, draft, Some(ACT)).unwrap());
    let found: Vec<(u64, &str, &str)> = report
        .iter()
        .map(|item| {
            let reason = item["reason"].as_str().unwrap_or("");
            (
                item["line"].as_u64().unwrap(),
                item["outcome"].as_str().unwrap(),
                reason,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (1, "assumed", ""),
            (2, "ambiguous", "its sentence may name another source"),
            (4, "assumed", ""),
            (5, "assumed", ""),
        ]
    );
}

#[test]
fn cite_check_pins_each_result_to_the_build() {
    let c = case();
    let connection = built(&c);
    let report = search::cite_check(&connection, "See section 2-1 of the ITAA 1997 Act.", None);
    assert_eq!(values(report.unwrap())[0]["outcome"], "not_held");
    let report = search::cite_check(
        &connection,
        "See section 2-1 of the Sample Levy Act 2099.",
        None,
    );
    let item = &values(report.unwrap())[0];
    assert_eq!(item["register_id"], ACT);
    assert_eq!(item["compilation_number"], "1");
    assert_eq!(item["compilation_date"], "2099-07-01");
    assert_eq!(item["retrieved"], "2099-08-01");
    let digest = |sql: &str| -> String { connection.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(
        item["sources_sha256"],
        digest("SELECT value FROM meta WHERE key = 'sources_sha256'")
    );
    assert_eq!(
        item["sections_sha256"],
        digest("SELECT sections_sha256 FROM titles WHERE register_id = 'C2099A00001'")
    );
}

#[test]
fn cite_check_exits_1_on_anything_unresolved_and_refuses_bad_input() {
    let c = case();
    built(&c);
    let dir = c.out.parent().unwrap();
    let clean =
        "See section 2-1 of the Sample Levy Act 2099 and Division 2 of the Sample Levy Act 2099.";
    std::fs::write(dir.join("clean.md"), clean).unwrap();
    std::fs::write(dir.join("empty.md"), "No citations here.").unwrap();
    std::fs::write(dir.join("bad.md"), "See section 9.").unwrap();
    std::fs::write(dir.join("binary.md"), [0xff, 0xfe, 0x00]).unwrap();
    let check = |args: &[&str]| {
        let mut argv = vec!["cite-check", "index.sqlite"];
        argv.extend(args);
        cli(&argv, dir)
    };
    let (code, out, _) = check(&["clean.md"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("line 1: resolved: "));
    assert!(out.contains("2 citations: 1 resolved, 1 container_level."));
    assert!(out.contains("Neither shows"), "{out}");
    assert!(out.contains("not a check today"));
    assert!(out.contains(search::NOTICE));
    let (code, out, _) = check(&["empty.md"]);
    assert_eq!(code, 3);
    assert!(out.contains("0 citations: no citations read."));
    let (code, out, _) = check(&["bad.md", "--title", ACT, "--json"]);
    assert_eq!(code, 1);
    let item: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(item["outcome"], "not_held");
    for (args, message) in [
        (vec!["binary.md"], "not UTF-8"),
        (vec!["missing.md"], "cannot read the draft"),
        (
            vec!["clean.md", "--title", "F2099L00099"],
            "not in the index",
        ),
    ] {
        let (code, out, err) = check(&args);
        assert_eq!(code, 1, "{args:?}");
        assert_eq!(out, "");
        assert!(err.contains(message), "{err}");
    }
    let (code, _, err) = cli(&["cite-check"], dir);
    assert_eq!(code, 2);
    assert!(err.contains("python -m fadden search cite-check"));
}

#[test]
fn cite_check_calls_a_name_two_titles_share_ambiguous_not_absent() {
    let c = case();
    let mut titles = sample_titles();
    titles.get_mut(OTHER).unwrap().0 = "Sample Levy Act 2099";
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let draft =
        "See section 2-1 of the Sample Levy Act 2099.\nSee section 9 of the Missing Act 2099.";
    for title in [None, Some(ACT)] {
        let report = values(search::cite_check(&connection, draft, title).unwrap());
        assert_eq!(report[0]["outcome"], "ambiguous");
        assert_eq!(report[0]["register_id"], Value::Null);
        assert_eq!(report[1]["outcome"], "not_held");
    }
}

#[test]
fn cite_check_does_not_give_a_name_it_cannot_read_to_the_title_flag() {
    let c = case();
    let connection = built(&c);
    let draft = [
        "See section 2-1 of the Sample Levy Ordinance.",
        "See section 2-1 under the Fabricated Code.",
        "See section 2-1 of that Act.",
        "See section 2-1 of the regulations.",
        "See section 2-1 of this Act.",
        "See section 2-1.",
    ]
    .join("\n");
    let outcomes: Vec<String> = checked(&connection, &draft, Some(ACT))
        .into_iter()
        .map(|(_, _, outcome, _)| outcome)
        .collect();
    assert_eq!(
        outcomes,
        [
            "ambiguous",
            "ambiguous",
            "ambiguous",
            "ambiguous",
            "assumed",
            "assumed"
        ]
    );
    let inside = checked(&connection, "See section 2-1 in Division 2.", Some(ACT));
    assert_eq!(inside[0].2, "assumed");
}

#[test]
fn cite_check_fails_closed_on_any_source_after_a_citation() {
    let c = case();
    let connection = built(&c);
    for draft in [
        "See section 2-1 in the regulations.",
        "See section 2-1 under the regulations.",
        "See section 2-1 to the regulations.",
        "See section 2-1 made under the Sample Levy Ordinance.",
        "See section 2-1 for the purposes of the regulations.",
        "See section 2-1 within the rules.",
        "See section 2-1 by the Fabricated Determination.",
        "See section 2-1 from the Fabricated Code.",
        "See section 2-1 pursuant to the rules.",
        "See section 2-1, in the regulations.",
        "See section 2-1 (in the regulations).",
        "See section 2-1, Sample Levy Ordinance.",
        "See section 2-1 Fabricated Code.",
        "See section 1 in Schedule 1 to the regulations.",
    ] {
        let report = checked(&connection, draft, Some(ACT));
        assert_eq!(report[0].2, "ambiguous", "{draft}");
        assert!(report[0].3.is_empty(), "{draft}");
    }
    for draft in [
        "Section 2-1 allows a deduction.",
        "See section 2-1 under this Act.",
        "See section 2-1 of Part 2.",
        "See section 2-1, Division 2.",
    ] {
        assert_eq!(
            checked(&connection, draft, Some(ACT))[0].2,
            "assumed",
            "{draft}"
        );
    }
}

#[test]
fn cite_check_gives_the_title_flag_only_this_act_or_its_provisions() {
    let c = case();
    let connection = built(&c);
    for draft in [
        "See section 2-1 of this Regulation.",
        "See section 2-1 in this Instrument.",
        "See section 2-1 under this Regulation.",
    ] {
        assert_eq!(
            checked(&connection, draft, Some(ACT))[0].2,
            "ambiguous",
            "{draft}"
        );
    }
    for draft in [
        "See section 2-1 of this Act.",
        "See section 2-1 under this Act.",
        "See section 2-1 of this Part.",
        "See section 2-1 under this Division.",
    ] {
        assert_eq!(
            checked(&connection, draft, Some(ACT))[0].2,
            "assumed",
            "{draft}"
        );
    }
}

#[test]
fn cite_check_keeps_a_purpose_phrase_with_the_title_flag() {
    let c = case();
    let connection = built(&c);
    for draft in [
        "See section 2-1 for this purpose.",
        "See section 2-1 for the purposes of this Act.",
        "See section 2-1 for the purposes of this Part.",
        "See section 2-1 for the purposes of this section.",
        "See section 2-1 for the purposes of Division 2.",
    ] {
        assert_eq!(
            checked(&connection, draft, Some(ACT))[0].2,
            "assumed",
            "{draft}"
        );
    }
    for draft in [
        "See section 2-1 for this Regulation.",
        "See section 2-1 for the purposes of this Regulation.",
        "See section 2-1 for the purposes of the regulations.",
        "See section 2-1 for the purposes of the Sample Levy Ordinance.",
    ] {
        assert_eq!(
            checked(&connection, draft, Some(ACT))[0].2,
            "ambiguous",
            "{draft}"
        );
    }
}

#[test]
fn cite_check_reads_the_whole_sentence_before_trusting_the_title_flag() {
    let c = case();
    let connection = built(&c);
    let ambiguous = [
        // Names the citation pattern does not read.
        "See section 2-1 of the Sample Levy Ordinance.",
        "See section 2-1 under the Fabricated Code.",
        "See section 2-1 of that Act.",
        "See section 2-1 of the regulations.",
        "See section 2-1 in the regulations.",
        "See section 2-1 under the regulations.",
        "See section 2-1 to the regulations.",
        "See section 2-1 made under the Sample Levy Ordinance.",
        "See section 2-1 for the purposes of the regulations.",
        "See section 2-1 for the purposes of the Sample Levy Ordinance.",
        "See section 2-1 within the rules.",
        "See section 2-1 by the Fabricated Determination.",
        "See section 2-1 from the Fabricated Code.",
        "See section 2-1 pursuant to the rules.",
        "See section 2-1, in the regulations.",
        "See section 2-1 (in the regulations).",
        "See section 2-1, Sample Levy Ordinance.",
        "See section 2-1 Fabricated Code.",
        "See section 1 in Schedule 1 to the regulations.",
        // `this` of something other than the title.
        "See section 2-1 of this Regulation.",
        "See section 2-1 in this Instrument.",
        "See section 2-1 under this Regulation.",
        "See section 2-1 for this Regulation.",
        "See section 2-1 for the purposes of this Regulation.",
        // A harmless phrase before or after a source.
        "See section 2-1 for this purpose under the Sample Levy Ordinance.",
        "See section 2-1 for this purpose in the regulations.",
        "See section 2-1 under the regulations for this purpose.",
        "See section 2-1 in this section of the Sample Levy Ordinance.",
        "See section 2-1 for the purposes of this Act and the Sample Levy Rules.",
        // More than one clause, and a wrapped line.
        "See section 2-1, which for this purpose applies, as the regulations provide.",
        "See section 2-1 and, for this purpose, the Fabricated Determination.",
        "See section 2-1 for this purpose\nunder the rules.",
        "See section 2-1 (No. 3 of the rules).",
        // Lower-case instrument words.
        "See section 2-1 of the ordinance.",
        "See section 2-1 under the determination.",
        "See section 2-1 in the instrument.",
        "See section 2-1 under the order.",
        "See section 2-1 in the code.",
        "See section 2-1 in the schedule.",
        "See section 2-1 of the other act.",
        "See section 2-1 under the tax laws.",
        "See section 2-1 under the by-law.",
        // Harmless, and ambiguous all the same: the safe failure.
        "See section 2-1 as the Commissioner allows.",
        "See section 2-1 in order to deduct.",
        "See section 2-1, the general rule.",
    ];
    let assumed = [
        "See section 2-1 and Section 3-1.",
        "Section 2-1 allows a deduction.",
        "See section 2-1.",
        "See section 2-1 of this Act.",
        "See section 2-1 under this Act.",
        "See section 2-1 of this Part.",
        "See section 2-1 under this Division.",
        "See section 2-1 in this section.",
        "See section 2-1 for this purpose.",
        "See section 2-1 for the purposes of this Act.",
        "See section 2-1 for the purposes of this Part.",
        "See section 2-1 for the purposes of this section.",
        "See section 2-1 for the purposes of Division 2.",
        "See section 2-1 in Division 2.",
        "See section 2-1, Division 2.",
        "See section 2-1 to deduct a cost.",
        "See section 2-1. The Sample Levy Ordinance differs.",
        "See section 2-1\n\nSample Levy Ordinance",
    ];
    let wrong: Vec<(&str, String)> = ambiguous
        .iter()
        .map(|draft| (*draft, "ambiguous"))
        .chain(assumed.iter().map(|draft| (*draft, "assumed")))
        .filter_map(|(draft, want)| {
            let got = checked(&connection, draft, Some(ACT)).remove(0).2;
            (got != want).then_some((draft, got))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `sample_titles` plus a title the reference abbreviations reach.
fn cited_corpus(c: &Case) -> rusqlite::Connection {
    let mut titles = sample_titles();
    let section = format!("2{NBH}1");
    let rows = vec![row(
        ITAA,
        1,
        Some(&section),
        "A sample.",
        "2-1 Sample",
        None,
    )];
    titles.insert(ITAA, ("Income Tax Assessment Act 1997", rows));
    write_corpus(&c.root, &titles, &[]);
    build(c);
    search::open_index(&s(&c.out)).unwrap()
}

#[test]
fn cite_check_never_resolves_a_citation_that_names_no_act() {
    let c = case();
    let connection = cited_corpus(&c);
    let ambiguous = [
        "See section 2-1 of the regs.",
        "See section 2-1 of the bill.",
        "See section 2-1 of the constitution.",
        "See section 2-1 of this report.",
        "See section 2-1 of this agreement.",
        "Paragraph 2-1 of the judgment.",
        "See Division 2 of the regs.",
        "See section 2-1; cf. Sample Levy Ordinance 2000.",
        "See section 2-1 (cf. Smith v Jones).",
        "See section 2-1, e.g. Sample Levy Ordinance 2000.",
        "See section 2-1, i.e. Sample Levy Ordinance 2000.",
        "See section 2-1, viz. Sample Levy Ordinance 2000.",
        "See section 2-1, etc. Sample Levy Ordinance 2000.",
        "See section 2-1 at reg. Sample Levy Ordinance 2000.",
        "Corporations Act 2001 section 2-1.",
        "See section 5 of the Other Sample Act 2099 and section 2-1.",
        "See section 2-1 of the ITAA 1997 and section 3-1.",
        "See section 2-1 of the _ITAA 1936_.",
        "See section 2-1 of the _Regulations_.",
        "See section 2-1 of the _Income Tax Assessment Act 1997_ regulations.",
        "See section 2-1 of the _ITAA 1997_ bill.",
        "Section 2-1 allows a deduction for GST.",
    ];
    let assumed = [
        "See section 2-1.",
        "See section 2-1 of this Act.",
        "See Division 2.",
        "- See section 2-1.",
        "See section 2-1 of no. 38 of 1936.",
        "See section 2-1 of \u{c9}ire.",
        "See section 2-1\n\nof the regulations.",
    ];
    let not_held = [
        "See section 2-1 of the Income Tax Assessment Act 1997 Regulations.",
        "See section 2-1 of the Income Tax Assessment Act 1997 Amendment Act 2100.",
        "See section 2-1 of the Sample Levy Act 2099 Rules.",
        "See section 2-1 of the ITAA 1997 regulations.",
        "See section 2-1 of the ITAA 1997 bill.",
        "See section 2-1 of the *Income Tax Assessment Act 1997* regulations.",
        "See section 2-1 of the *ITAA 1997* bill.",
        "See section 2-1 of the *Income Tax Assessment Act 1997* Regulations.",
        "See section 2-1 of the Income Tax Assessment Act 1997 bill.",
        "See section 2-1 of the Sample Levy Act 2099 ruling.",
        "ITAA 1936 section 2-1.",
    ];
    let named = [
        "See section 2-1 of the Sample Levy Act 2099.",
        "See section 2-1 of the Income Tax Assessment Act 1997.",
        "See section 2-1 of the ITAA 1997.",
        "See section 2-1 of the *Income Tax Assessment Act 1997*.",
    ];
    let wrong: Vec<(&str, String)> = [
        (&ambiguous[..], "ambiguous"),
        (&assumed[..], "assumed"),
        (&not_held[..], "not_held"),
        (&named[..], "resolved"),
    ]
    .into_iter()
    .flat_map(|(drafts, want)| drafts.iter().map(move |draft| (*draft, want)))
    .filter_map(|(draft, want)| {
        let got = checked(&connection, draft, Some(ACT)).pop().unwrap().2;
        (got != want).then_some((draft, got))
    })
    .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let report = values(search::cite_check(&connection, ambiguous[8], Some(ACT)).unwrap());
    assert_eq!(report[0]["reason"], "its sentence may name another source");
    let report = values(search::cite_check(&connection, "See section 2-1.", None).unwrap());
    assert_eq!(report[0]["outcome"], "ambiguous");
    assert_eq!(report[0]["reason"], "no title is named");
    let draft = "See section 1 of the Sample Levy Act 2099.";
    let report = values(search::cite_check(&connection, draft, None).unwrap());
    assert_eq!(report[0]["outcome"], "ambiguous");
    assert_eq!(report[0]["reason"], "several rows share this number");
}

#[test]
fn cite_check_counts_assumed_and_exits_0_on_it() {
    let c = case();
    built(&c);
    let dir = c.out.parent().unwrap();
    std::fs::write(dir.join("bare.md"), "See section 2-1.").unwrap();
    let (code, out, _) = cli(
        &["cite-check", "index.sqlite", "bare.md", "--title", ACT],
        dir,
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("line 1: assumed: "), "{out}");
    assert!(out.contains("1 citations: 1 assumed."), "{out}");
    assert!(!out.contains(": resolved: "), "{out}");
}

/// Query, Register ID, section, class, date and expected outcome.
fn reference_questions() -> Vec<[&'static str; 6]> {
    include_str!("fixtures/retrieval_real_law.tsv")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            <[&str; 6]>::try_from(fields).unwrap_or_else(|_| panic!("6 fields: {line}"))
        })
        .collect()
}

#[test]
fn the_real_law_question_set_is_well_formed() {
    let questions = reference_questions();
    assert_eq!(questions.len(), 100);
    let unique: std::collections::BTreeSet<&str> = questions.iter().map(|q| q[0]).collect();
    assert_eq!(unique.len(), questions.len());
    let register_id_form = regex::Regex::new(r"^[CF]\d{4}[AL]\d{5}$").unwrap();
    for [query, register_id, section, class, date, expected] in questions {
        assert!(!query.trim().is_empty());
        assert!(register_id_form.is_match(register_id));
        assert!(!section.is_empty());
        assert!(
            [
                "base",
                "inflected",
                "additional",
                "amendment",
                "version",
                "missing_compilation"
            ]
            .contains(&class),
            "{class}"
        );
        assert!(
            [
                "hit",
                "before_compilation",
                "after_retrieval",
                "missing_source"
            ]
            .contains(&expected),
            "{expected}"
        );
        assert!(date == "-" || tax_radar_au::fadden::as_at::is_date(date));
        assert_eq!(date == "-", ["hit", "missing_source"].contains(&expected));
    }
}

struct ReferenceResult {
    rank: Option<usize>,
    rows: usize,
    missing_source: bool,
    refused_correctly: bool,
}

const MODES: [&str; 3] = ["exact", "stemmed", "word_forms"];

fn reference_result(
    connection: &rusqlite::Connection,
    question: [&str; 6],
    mode: &str,
) -> ReferenceResult {
    let [query, rid, section, _, date, expected] = question;
    let present: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM rows WHERE register_id = ? AND section_key = ?)",
            rusqlite::params![rid, search::section_key(section)],
            |row| row.get(0),
        )
        .unwrap();
    if !present {
        return ReferenceResult {
            rank: None,
            rows: 0,
            missing_source: true,
            refused_correctly: false,
        };
    }
    assert_ne!(
        expected, "missing_source",
        "the pinned corpus unexpectedly holds {rid}:{section}"
    );
    let words: Vec<String> = query.split_whitespace().map(str::to_string).collect();
    if date != "-" {
        let query = match mode {
            "stemmed" => search::query_stemmed_as_at,
            "word_forms" => search::query_word_forms_as_at,
            _ => search::query_as_at,
        };
        let report = query(connection, &words, Some(rid), 10, date).unwrap();
        let refusal = report
            .refusals
            .iter()
            .map(value)
            .find(|r| r["register_id"] == rid);
        let refused_correctly = refusal
            .as_ref()
            .is_some_and(|r| r["as_at"]["status"] == expected);
        assert!(
            refusal
                .as_ref()
                .is_some_and(|r| r["matching_rows"].as_u64().unwrap() > 0),
            "boundary query must match held text: {question:?}"
        );
        return ReferenceResult {
            rank: None,
            rows: report.hits.len(),
            missing_source: false,
            refused_correctly,
        };
    }
    let query = match mode {
        "stemmed" => search::query_stemmed,
        "word_forms" => search::query_word_forms,
        _ => search::query,
    };
    let hits = values(query(connection, &words, None, 10).unwrap());
    let rank = hits.iter().position(|hit| {
        hit["register_id"] == rid
            && hit["section"]
                .as_str()
                .is_some_and(|found| search::section_key(found) == section)
    });
    ReferenceResult {
        rank,
        rows: hits.len(),
        missing_source: false,
        refused_correctly: false,
    }
}

#[test]
fn reference_scoring_separates_retrieval_failure_from_missing_source() {
    let c = case();
    let mut titles = sample_titles();
    titles.retain(|rid, _| *rid == ACT);
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let found = reference_result(
        &connection,
        ["research", ACT, "3-1", "base", "-", "hit"],
        "exact",
    );
    assert_eq!(found.rank, Some(0));
    assert!(!found.missing_source);
    let failed = reference_result(
        &connection,
        ["absentword", ACT, "3-1", "base", "-", "hit"],
        "exact",
    );
    assert_eq!(failed.rank, None);
    assert!(!failed.missing_source);
    let missing = reference_result(
        &connection,
        [
            "research",
            ACT,
            "999",
            "missing_compilation",
            "-",
            "missing_source",
        ],
        "exact",
    );
    assert!(missing.missing_source);
    for mode in MODES {
        let refused = reference_result(
            &connection,
            [
                "research",
                ACT,
                "3-1",
                "amendment",
                "2099-06-30",
                "before_compilation",
            ],
            mode,
        );
        assert!(refused.refused_correctly);
        assert_eq!(refused.rows, 0);
    }
}

/// Counts only. Point `FADDEN_REFERENCE_INDEX` at an index of the set's titles; the
/// baseline and the corpus it came from are in docs/build-evidence.md.
#[test]
#[ignore = "requires FADDEN_REFERENCE_INDEX naming an index built from real titles"]
fn reference_questions_on_a_real_index() {
    let index = std::env::var("FADDEN_REFERENCE_INDEX").expect("set FADDEN_REFERENCE_INDEX");
    let connection = search::open_index(&index).unwrap();
    let source_digest: String = connection
        .query_row(
            "SELECT value FROM meta WHERE key = 'sources_sha256'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    println!("REFERENCE_SOURCES {source_digest}");
    for mode in MODES {
        let mut results = BTreeMap::<&str, Vec<([&str; 6], ReferenceResult)>>::new();
        for question in reference_questions() {
            let result = reference_result(&connection, question, mode);
            println!(
                "REFERENCE_CASE {}",
                json!({"mode": mode, "query": question[0], "class": question[3], "expected": question[5], "rank": result.rank.map(|r| r + 1), "rows": result.rows, "missing_source": result.missing_source, "refused_correctly": result.refused_correctly})
            );
            results
                .entry(question[3])
                .or_default()
                .push((question, result));
        }
        for (class, records) in results {
            let retrieval: Vec<&ReferenceResult> = records
                .iter()
                .filter(|(q, r)| q[5] == "hit" && !r.missing_source)
                .map(|(_, r)| r)
                .collect();
            let dated: Vec<&ReferenceResult> = records
                .iter()
                .filter(|(q, r)| q[4] != "-" && !r.missing_source)
                .map(|(_, r)| r)
                .collect();
            let hit = |n| {
                retrieval
                    .iter()
                    .filter(|r| r.rank.is_some_and(|rank| rank < n))
                    .count()
            };
            let reciprocal: f64 = retrieval
                .iter()
                .filter_map(|r| r.rank.map(|rank| 1.0 / (rank + 1) as f64))
                .sum();
            let false_matches: usize = dated.iter().map(|r| r.rows).sum();
            let wrong_refusals = dated.iter().filter(|r| !r.refused_correctly).count();
            println!(
                "REFERENCE_SUMMARY {}",
                json!({"mode": mode, "class": class, "cases": records.len(), "retrieval_denominator": retrieval.len(), "hit_at_1": hit(1), "hit_at_5": hit(5), "hit_at_10": hit(10), "mrr_at_10": (!retrieval.is_empty()).then(|| reciprocal / retrieval.len() as f64), "retrieval_failures": retrieval.iter().filter(|r| r.rank.is_none()).count(), "no_results": retrieval.iter().filter(|r| r.rows == 0).count(), "missing_sources": records.iter().filter(|(_, r)| r.missing_source).count(), "dated_denominator": dated.len(), "dated_false_matches": false_matches, "wrong_refusals": wrong_refusals})
            );
            assert_eq!(false_matches, 0, "{class}: uncaptured text returned");
            assert_eq!(wrong_refusals, 0, "{class}: expected refusal missing");
        }
    }
}

/// Fabricated text for the quotation tests, in section 7-1 of the sample Act, shaped
/// like a Register row: a defined-term asterisk, list marks and a non-breaking hyphen.
const QUOTED: &str = "(1) You may claim the *sample offset for a year\u{2019}s widget levy if:\n\n- (a) the widget costs less than $1.50; or\n\n- (b) the taxpayers\u{2019} widgets are nondeductible.\n\nThe \u{fb01}nal amount is worked out under non\u{2011}widget rules. The cap is $18,200 a year. The rate is 10% for the 2019\u{2013}20 year, or 1/2 of it. Apply a factor of 5*3 for the purposes of this Act.";
const AT: &str = "Section 7-1 of the Sample Levy Act 2099";

fn quoted_case() -> (Case, rusqlite::Connection) {
    let c = case();
    let mut titles = sample_titles();
    let quoted = row(ACT, 6, Some("7-1"), QUOTED, "7-1 Offset", None);
    titles.get_mut(ACT).unwrap().1.push(quoted);
    let stock = format!(
        "A gizmo counts for the purposes of this Act and is non{NBH}widget stock. The cap is $18,200 a year. The rate is 10% for the 2019\u{2013}20 year."
    );
    let stock = row(ACT, 7, Some("7-2"), &stock, "7-2 Gizmos", None);
    titles.get_mut(ACT).unwrap().1.push(stock);
    let other_case = "For the purposes of this act, widgets count.";
    let other_case = row(ACT, 8, Some("7-3"), other_case, "7-3 Registers", None);
    titles.get_mut(ACT).unwrap().1.push(other_case);
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    (c, connection)
}

/// (citation key, outcome, quotation, grade) for each quotation beside a citation.
fn graded(
    connection: &rusqlite::Connection,
    draft: &str,
    title: Option<&str>,
) -> Vec<(String, String, String, Value)> {
    let mut out = Vec::new();
    for item in values(search::cite_check(connection, draft, title).unwrap()) {
        for q in item["quotations"].as_array().unwrap() {
            out.push((
                item["key"].as_str().unwrap().to_string(),
                item["outcome"].as_str().unwrap().to_string(),
                q["quote"].as_str().unwrap().to_string(),
                q["grade"].clone(),
            ));
        }
    }
    out
}

fn grade_of(connection: &rusqlite::Connection, draft: &str) -> Value {
    let found = graded(connection, draft, None);
    assert_eq!(found.len(), 1, "{draft}: {found:?}");
    found[0].3.clone()
}

#[test]
fn stemmed_retrieval_does_not_make_a_word_form_a_quotation_match() {
    let (_c, connection) = quoted_case();
    let hits = search::query_stemmed(&connection, &["claiming".into()], Some(ACT), 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(
        grade_of(
            &connection,
            &format!("{AT} says \"claiming the sample offset\".")
        ),
        "none"
    );
    assert_eq!(
        grade_of(
            &connection,
            &format!("{AT} says \"the widget costs less than\".")
        ),
        "exact"
    );
}

#[test]
fn cite_check_json_grades_quotations_exact_normalised_partial_and_none() {
    let (c, _connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let draft = [
        format!("{AT} says \"the widget costs less than\"."),
        format!("{AT} says \"The final amount is worked out\"."),
        format!("{AT} says \"amount is worked out under some other rules\"."),
        format!("{AT} says \"no offset applies to a gadget\"."),
    ]
    .join("\n");
    std::fs::write(dir.join("draft.md"), draft).unwrap();
    let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md", "--json"], dir);
    let items: Vec<Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let grades: Vec<&Value> = items.iter().map(|i| &i["quotations"][0]["grade"]).collect();
    assert_eq!(grades, ["exact", "normalised", "partial", "none"]);
    assert_eq!(items[2]["quotations"][0]["matched_words"], 5);
    assert_eq!(items[2]["quotations"][0]["quote_words"], 8);
    assert!(items[0]["quotations"][0]["matched_words"].is_null());
    assert!(items.iter().all(|i| i["outcome"] == "resolved"));
    assert_eq!(code, 1);
}

#[test]
fn a_quotation_is_normalised_only_over_forms_that_do_not_change_its_words() {
    let (_c, connection) = quoted_case();
    for quote in [
        "\"the sample offset for a year's widget levy\"",
        "\u{201c}the sample offset\u{201d}",
        "\u{2018}a year's widget levy\u{2019}",
        "'the widget costs\n   less than'",
        "\"levy if: (a) the widget costs less than $1.50; or (b) the\"",
        "\"worked out under non-widget rules\"",
    ] {
        let draft = format!("{AT} says {quote}.");
        assert_eq!(grade_of(&connection, &draft), "normalised", "{quote}");
    }
}

#[test]
fn a_quotation_that_differs_in_case_or_stops_inside_a_word_or_number_is_not_matched() {
    let (_c, connection) = quoted_case();
    for (quote, grade) in [
        ("the widget costs less than", "exact"),
        ("The widget costs", "none"),
        ("deductible", "none"),
        ("costs less than $1", "none"),
        ("50; or", "none"),
        ("for a year", "none"),
        ("widget rules", "none"),
        ("the widget costs more", "none"),
        ("the widget costs less than $1.05", "partial"),
    ] {
        let draft = format!("{AT} says \"{quote}\".");
        assert_eq!(grade_of(&connection, &draft), grade, "{quote}");
    }
}

#[test]
fn an_apostrophe_never_cuts_a_single_quotation_down_to_a_fragment_that_matches() {
    let (_c, connection) = quoted_case();
    // `the taxpayers` is in the row, and would be `exact` if the apostrophe closed it.
    for (draft, mark) in [
        (
            format!("{AT} says 'the taxpayers' widgets are always exempt'."),
            '\'',
        ),
        (
            format!("{AT} says \u{2018}the taxpayers\u{2019} widgets are always exempt\u{2019}."),
            '\u{2019}',
        ),
    ] {
        let found = graded(&connection, &draft, None);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            found[0].2,
            format!("the taxpayers{mark} widgets are always exempt")
        );
        assert_eq!(found[0].3, "partial");
    }
    let two = format!("{AT} says 'the widget costs' and 'an invented phrase'.");
    let quotes: Vec<_> = graded(&connection, &two, None)
        .into_iter()
        .map(|(_, _, quote, grade)| (quote, grade))
        .collect();
    assert_eq!(
        quotes,
        [
            ("the widget costs".to_string(), json!("exact")),
            ("an invented phrase".to_string(), json!("none")),
        ]
    );
    // An apostrophe is no opening mark, and a nested straight mark no closing one.
    let plain = format!("{AT} applies to the taxpayers' widgets.");
    assert!(graded(&connection, &plain, None).is_empty());
    let nested = format!("{AT} says \"the widget \"costs less\" than a gadget\".");
    let found = graded(&connection, &nested, None);
    assert!(found.iter().all(|f| f.3 != "exact"), "{found:?}");
}

#[test]
fn a_quotation_is_compared_only_with_one_section_the_citation_reached() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let widget = "\"widget attracts the sample levy\"";
    for (citation, verb, outcome) in [
        ("Section 9 of the Sample Levy Act 2099", "says", "not_held"),
        (
            "Section 9 of the Fabricated Missing Act 2099",
            "says",
            "not_held",
        ),
        ("Section 1 of the Sample Levy Act 2099", "says", "ambiguous"),
        (
            "Section 5 of the Other Sample Act 2099",
            "says",
            "superseded",
        ),
        (
            "Sections 2-1 to 3-1 of the Sample Levy Act 2099",
            "say",
            "multi_section",
        ),
        (
            "Division 2 of the Sample Levy Act 2099",
            "says",
            "container_level",
        ),
    ] {
        let draft = format!("{citation} {verb} {widget}.");
        let found = graded(&connection, &draft, None);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].1, outcome, "{draft}");
        assert!(found[0].3.is_null(), "{draft}: {found:?}");
        std::fs::write(dir.join("draft.md"), &draft).unwrap();
        let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md"], dir);
        assert_eq!(code, 1, "{draft}");
        let line = "quotation not compared, the citation reached no one section: ";
        assert!(out.contains(line), "{out}");
    }
    // A Division of the --title title is `assumed` and spans rows: no one section.
    let draft = format!("See Division 2, which says {widget}.");
    let found = graded(&connection, &draft, Some(ACT));
    assert_eq!(found[0].1, "assumed");
    assert!(found[0].3.is_null());
    // A bare section under --title has one row, so it is compared.
    let draft = format!("See section 2-1, which says {widget}.");
    let found = graded(&connection, &draft, Some(ACT));
    assert_eq!(found[0].1, "assumed");
    assert_eq!(found[0].3, "exact");
}

#[test]
fn a_quotation_with_no_closing_mark_is_reported_and_not_compared() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let draft = format!("{AT} says \"the widget costs less than.\n\nNext paragraph.\"");
    let found = graded(&connection, &draft, None);
    assert_eq!(found[0].2, "the widget costs less than.");
    assert!(found[0].3.is_null());
    std::fs::write(dir.join("draft.md"), &draft).unwrap();
    let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md"], dir);
    assert_eq!(code, 1);
    let line = "quotation not compared, it has no closing mark: ";
    assert!(out.contains(line), "{out}");
}

#[test]
fn a_quotation_is_read_only_beside_its_citation() {
    let (_c, connection) = quoted_case();
    let quote = "\"the widget costs less than\"";
    let elsewhere = format!("{AT} applies. It says {quote}.");
    assert!(graded(&connection, &elsewhere, None).is_empty());
    let other_paragraph = format!("{AT} applies:\n\n{quote}");
    assert!(graded(&connection, &other_paragraph, None).is_empty());
    // Before the citation in its sentence, and a quotation running over 2 sentences.
    let before = format!("{quote} is what section 7-1 of the Sample Levy Act 2099 says.");
    assert_eq!(grade_of(&connection, &before), "exact");
    let long = "Section 2-1 of the Sample Levy Act 2099 says \"A widget attracts the sample levy. The rest is invented text.\"";
    assert_eq!(grade_of(&connection, long), "partial");
    // A citation inside a quotation is quoted, not the quotation's source.
    let inner = format!("Section 2-1 of the Sample Levy Act 2099 is cited in \"{AT} applies\".");
    let found = graded(&connection, &inner, None);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "2-1");
    assert_eq!(found[0].3, "none");
}

#[test]
fn every_citation_in_a_sentence_answers_for_its_quotation() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let draft =
        "Sections 2-1 and 7-1 of the Sample Levy Act 2099 say \"widget attracts the sample levy\".";
    let found = graded(&connection, draft, None);
    let grades: Vec<_> = found.iter().map(|f| (f.0.as_str(), f.3.clone())).collect();
    assert_eq!(grades, [("2-1", json!("exact")), ("7-1", json!("none"))]);
    std::fs::write(dir.join("draft.md"), draft).unwrap();
    assert_eq!(cli(&["cite-check", "index.sqlite", "draft.md"], dir).0, 1);
}

#[test]
fn cite_check_exits_0_only_on_exact_and_normalised_quotations_and_prints_each() {
    let (c, _connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let check = |draft: String| {
        std::fs::write(dir.join("draft.md"), draft).unwrap();
        cli(&["cite-check", "index.sqlite", "draft.md"], dir)
    };
    let (code, out, _) = check(format!(
        "{AT} says \"the widget costs\" and \"the sample offset\"."
    ));
    assert_eq!(code, 0, "{out}");
    let line = "  quotation exact, not distinct, 0 other rows hold it: the widget costs\n";
    assert!(out.contains(line), "{out}");
    let line = "  quotation normalised, not distinct, 0 other rows hold it: the sample offset\n";
    assert!(out.contains(line), "{out}");
    let line = "2 quotations, 2 comparisons with citations: 1 exact, 1 normalised.\n";
    assert!(out.contains(line), "{out}");
    assert!(out.contains("not that they are fairly quoted"), "{out}");
    let (code, out, _) = check(format!("{AT} says \"an invented phrase\"."));
    assert_eq!(code, 1);
    let line = "  quotation none: an invented phrase\n";
    assert!(out.contains(line), "{out}");
    let (code, out, _) = check(format!(
        "{AT} says \"amount is worked out under some other rules\"."
    ));
    assert_eq!(code, 1);
    let line = "  quotation partial, longest run 5 of 8 words: amount";
    assert!(out.contains(line), "{out}");
    let line = "1 quotations, 1 comparisons with citations: 1 partial.\n";
    assert!(out.contains(line), "{out}");
}

/// One citation's quotations as JSON.
fn quotations_at(connection: &rusqlite::Connection, draft: &str) -> Vec<Value> {
    let report = values(search::cite_check(connection, draft, None).unwrap());
    report[0]["quotations"].as_array().unwrap().clone()
}

#[test]
fn a_quotation_stopping_on_punctuation_inside_a_number_is_not_matched() {
    let (_c, connection) = quoted_case();
    for (quote, grade) in [
        ("the widget costs less than $1.50", "exact"),
        ("the widget costs less than $1.", "partial"),
        ("cap is $18,200", "exact"),
        ("cap is $18,", "none"),
        // Each of these reaches `normalised` if the number's edge is not checked there.
        ("cap\u{a0}is $18,", "none"),
        ("the widget costs\u{a0}less than $1.", "partial"),
        (".50; or", "none"),
    ] {
        let draft = format!("{AT} says \"{quote}\".");
        assert_eq!(grade_of(&connection, &draft), grade, "{quote}");
    }
}

#[test]
fn a_quotation_stopping_before_a_percentage_year_or_fraction_is_not_matched() {
    let (_c, connection) = quoted_case();
    for (quote, grade) in [
        ("The rate is 10%", "exact"),
        ("The rate is 10", "none"),
        ("for the 2019\u{2013}20 year", "exact"),
        ("for the 2019", "none"),
        ("20 year, or 1/2 of it", "partial"),
        ("or 1/2 of it", "exact"),
        ("or 1", "none"),
    ] {
        let draft = format!("{AT} says \"{quote}\".");
        assert_eq!(grade_of(&connection, &draft), grade, "{quote}");
    }
}

#[test]
fn a_possessive_after_the_citation_does_not_lose_a_single_quotation() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    for draft in [
        "'no widget is ever levied' is what section 7-1 of the Sample Levy Act 2099 says about the taxpayers' widgets.",
        "'no widget is ever levied' is what section 7-1 of the Sample Levy Act 2099 says. The taxpayers' widgets differ.",
    ] {
        let found = graded(&connection, draft, None);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].1, "resolved");
        assert_eq!(found[0].3, "none");
        std::fs::write(dir.join("draft.md"), draft).unwrap();
        assert_eq!(cli(&["cite-check", "index.sqlite", "draft.md"], dir).0, 1);
    }
}

#[test]
fn a_markdown_mark_counts_only_in_the_row() {
    let (_c, connection) = quoted_case();
    for quote in ["> $1.50", "- $1.50", "> - $1.50"] {
        let draft = format!("{AT} says \"{quote}\".");
        assert_eq!(grade_of(&connection, &draft), "none", "{quote}");
    }
}

#[test]
fn only_an_asterisk_opening_a_word_is_set_aside() {
    let (_c, connection) = quoted_case();
    let draft = format!("{AT} says \"Apply a factor of 53 for\".");
    assert_eq!(grade_of(&connection, &draft), "partial");
    let draft = format!("{AT} says \"Apply a factor of 5*3 for\".");
    assert_eq!(grade_of(&connection, &draft), "exact");
}

#[test]
fn a_quotation_with_only_its_own_citation_inside_is_listed_uncompared() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let draft = format!("\"{AT} applies\", the note says.");
    let found = quotations_at(&connection, &draft);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0]["grade"].is_null());
    assert_eq!(found[0]["reason"], "the citation is inside this quotation");
    std::fs::write(dir.join("draft.md"), &draft).unwrap();
    assert_eq!(cli(&["cite-check", "index.sqlite", "draft.md"], dir).0, 1);
    // With a citation outside it, that one answers and the inner one lists nothing.
    let draft = format!("Section 2-1 of the Sample Levy Act 2099 is cited in \"{AT} applies\".");
    let report = values(search::cite_check(&connection, &draft, None).unwrap());
    assert_eq!(report[0]["quotations"].as_array().unwrap().len(), 1);
    assert_eq!(report[1]["quotations"].as_array().unwrap().len(), 0);
}

#[test]
fn the_summary_counts_a_quotation_once_and_prints_it_on_one_line() {
    let (c, _connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let draft = "Sections 2-1 and 7-1 of the Sample Levy Act 2099 say \"widget attracts\nthe sample levy\".";
    std::fs::write(dir.join("draft.md"), draft).unwrap();
    let (_, out, _) = cli(&["cite-check", "index.sqlite", "draft.md"], dir);
    let line = "1 quotations, 2 comparisons with citations: 1 normalised, 1 none.\n";
    assert!(out.contains(line), "{out}");
    assert!(out.contains(": widget attracts the sample levy\n"), "{out}");
}

#[test]
fn a_flood_of_opening_marks_reports_a_bounded_text_for_each() {
    let (_c, connection) = quoted_case();
    let draft = format!("{AT} says {}", "\"a ".repeat(3000));
    let found = quotations_at(&connection, &draft);
    assert_eq!(found.len(), 3000);
    let longest = found.iter().map(|q| q["quote"].as_str().unwrap().len());
    assert_eq!(longest.max(), Some(200));
    assert!(found.iter().all(|q| q["grade"].is_null()));
}

#[test]
fn a_held_quotation_reports_how_many_other_rows_hold_it() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    // A stock phrase: rows 7-1 and 7-2 hold it. Row 7-3 has its words in another case,
    // which the full-text index matches and the grade does not.
    let stock = quotations_at(
        &connection,
        &format!("{AT} says \"for the purposes of this Act\"."),
    );
    assert_eq!(stock[0]["grade"], "exact");
    assert_eq!(stock[0]["other_rows"], 1);
    assert_eq!(stock[0]["distinct"], false);
    // A fold counts in another row as it does in the row reached.
    let folded = quotations_at(&connection, &format!("{AT} says \"non-widget\"."));
    assert_eq!(folded[0]["grade"], "normalised");
    assert_eq!(folded[0]["other_rows"], 1);
    // At the floor, but another row holds it.
    let repeated = "The cap is $18,200 a year. The rate is 10% for the";
    let found = quotations_at(&connection, &format!("{AT} says \"{repeated}\"."));
    assert_eq!(found[0]["quote_words"], 12);
    assert_eq!(found[0]["other_rows"], 1);
    assert_eq!(found[0]["distinct"], false);
    // No other row, but under the floor.
    let short = quotations_at(&connection, &format!("{AT} says \"the widget costs\"."));
    assert_eq!(short[0]["other_rows"], 0);
    assert_eq!(short[0]["quote_words"], 3);
    assert_eq!(short[0]["distinct"], false);
    // No other row, and at the floor of 10 words.
    let ten = "for a year\u{2019}s widget levy if: (a) the widget costs";
    let long = quotations_at(&connection, &format!("{AT} says \"{ten}\"."));
    assert_eq!(long[0]["quote_words"], 10);
    assert_eq!(long[0]["other_rows"], 0);
    assert_eq!(long[0]["distinct"], true, "{long:?}");
    let nine = "a year\u{2019}s widget levy if: (a) the widget costs";
    let draft = format!("{AT} says \"{nine}\".");
    assert_eq!(quotations_at(&connection, &draft)[0]["quote_words"], 9);
    assert_eq!(quotations_at(&connection, &draft)[0]["distinct"], false);
    // Neither is reported without a held quotation, and neither changes the exit status.
    for quote in [
        "amount is worked out under some other rules",
        "an invented phrase",
    ] {
        let found = quotations_at(&connection, &format!("{AT} says \"{quote}\"."));
        assert!(found[0]["other_rows"].is_null(), "{found:?}");
        assert!(found[0]["distinct"].is_null(), "{found:?}");
    }
    let draft = format!("{AT} says \"for the purposes of this Act\".");
    std::fs::write(dir.join("draft.md"), draft).unwrap();
    let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md"], dir);
    assert_eq!(code, 0, "{out}");
    let line = "  quotation exact, not distinct, 1 other rows hold it: for the purposes";
    assert!(out.contains(line), "{out}");
}

/// Prints, for each length of word run, how many runs in the rows of a real index only
/// one row holds. The floor and the build it came from are in docs/build-evidence.md.
#[test]
#[ignore = "requires FADDEN_REFERENCE_INDEX naming an index built from real titles"]
fn distinct_floor_on_a_real_index() {
    use std::collections::HashMap;
    use std::hash::{DefaultHasher, Hash, Hasher};
    let index = std::env::var("FADDEN_REFERENCE_INDEX").expect("set FADDEN_REFERENCE_INDEX");
    let connection = search::open_index(&index).unwrap();
    let mut statement = connection
        .prepare("SELECT text FROM rows ORDER BY id")
        .unwrap();
    let rows: Vec<String> = statement
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|text| tax_radar_au::fadden::quotes::folded_row(&text.unwrap()))
        .collect();
    let rows: Vec<Vec<&str>> = rows.iter().map(|r| r.split(' ').collect()).collect();
    for length in [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 20, 24, 30, 40] {
        let mut seen = HashMap::<u64, (usize, usize, bool)>::new();
        let mut total = 0;
        for (number, words) in rows.iter().enumerate() {
            for run in words.windows(length) {
                total += 1;
                let mut hasher = DefaultHasher::new();
                run.hash(&mut hasher);
                let entry = seen.entry(hasher.finish()).or_insert((number, 0, false));
                entry.1 += 1;
                entry.2 |= entry.0 != number;
            }
        }
        let alone: usize = seen.values().filter(|e| !e.2).map(|e| e.1).sum();
        let share = 100.0 * alone as f64 / total as f64;
        println!("{length} words: {total} runs, {alone} in one row only, {share:.2}%");
    }
}

#[test]
fn a_space_after_an_opening_mark_does_not_hide_a_quotation() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    let draft = |quote: &str| format!("{AT} says {quote}.");
    for quote in [
        "\" invented words\"",
        "\"\ninvented words\"",
        "\u{201c} invented words\u{201d}",
        "\u{2018} invented words\u{2019}",
        "' invented words'",
    ] {
        std::fs::write(dir.join("draft.md"), draft(quote)).unwrap();
        let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md"], dir);
        assert_eq!(code, 1, "{quote}: {out}");
        assert!(out.contains("  quotation none: invented words\n"), "{out}");
    }
    // The comparison ignores the space, and the offset is still the mark's.
    let found = quotations_at(&connection, &draft("\" the widget costs\""));
    assert_eq!(found[0]["grade"], "exact");
    assert_eq!(found[0]["quote"], "the widget costs");
    assert_eq!(found[0]["start"], AT.len() + 6);
    // Such a mark also bounds a single quotation already open.
    for lead in [" ", " ("] {
        let quote = format!("' the widget costs' and{lead}' less than'");
        let found = quotations_at(&connection, &draft(&quote));
        assert_eq!(found[0]["quote"], "the widget costs", "{quote}");
        assert_eq!(found[1]["quote"], "less than", "{quote}");
    }
    // The mark can touch the punctuation that introduces it, or stand a space after it.
    let invented = "Section 7-1 of the Sample Levy Act 2099 says:' invented words'.";
    let introduced = ["' ", "\" ", "\u{2018} ", "\u{201c} "].map(|open| {
        let close = match open {
            "\u{2018} " => '\u{2019}',
            "\u{201c} " => '\u{201d}',
            _ => open.chars().next().unwrap(),
        };
        [":", ",", ": ", ", "].map(|lead| format!("{AT} says{lead}{open}invented words{close}."))
    });
    for draft in std::iter::once(invented.to_string()).chain(introduced.into_iter().flatten()) {
        std::fs::write(dir.join("draft.md"), &draft).unwrap();
        let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md"], dir);
        assert_eq!(code, 1, "{draft}: {out}");
        assert_eq!(
            quotations_at(&connection, &draft)[0]["grade"],
            "none",
            "{draft}"
        );
    }
    // A mark closing before a space, or standing alone, is not lost either.
    for quote in [
        "\"invented words \"",
        "\" invented words \"",
        "\"\n\ninvented words\"",
    ] {
        std::fs::write(dir.join("draft.md"), draft(quote)).unwrap();
        let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md"], dir);
        assert_eq!(code, 1, "{quote}: {out}");
        assert!(out.contains("it has no closing mark"), "{quote}: {out}");
    }
}

#[test]
fn a_closing_or_possessive_mark_does_not_open_a_quotation() {
    let (c, connection) = quoted_case();
    let dir = c.out.parent().unwrap();
    for draft in [
        format!("{AT} applies to the taxpayers' widgets."),
        format!("{AT} applies to the taxpayers\u{2019} widgets."),
        format!("{AT} applies to the widgets of the taxpayers'."),
    ] {
        assert!(graded(&connection, &draft, None).is_empty(), "{draft}");
        std::fs::write(dir.join("draft.md"), &draft).unwrap();
        assert_eq!(cli(&["cite-check", "index.sqlite", "draft.md"], dir).0, 0);
    }
    // Punctuation before a closing mark and a space after it leaves it a closing mark.
    for stop in [",", ".", ":"] {
        let draft = format!("{AT} says 'the widget costs{stop}' and 'less than'.");
        let quotes: Vec<String> = graded(&connection, &draft, None)
            .into_iter()
            .map(|found| found.2)
            .collect();
        assert_eq!(
            quotes,
            [format!("the widget costs{stop}"), "less than".into()]
        );
    }
}

#[test]
fn other_rows_finds_a_row_whatever_form_it_holds_the_words_in() {
    let c = case();
    let mut titles = sample_titles();
    let rows = &mut titles.get_mut(ACT).unwrap().1;
    let plain = "The final widget amount for this year is worked out by the fabricated method.";
    let bullet = "Pay the levy \u{f0b7} then lodge the return by the fabricated due date now.";
    for (ordinal, section, text) in [
        (6, "8-1", plain.to_string()),
        (7, "8-2", plain.replace("final", "\u{fb01}nal")),
        (8, "8-3", bullet.to_string()),
        (9, "8-4", bullet.to_string()),
    ] {
        rows.push(row(ACT, ordinal, Some(section), &text, section, None));
    }
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let cited = |section: &str, quote: &str| {
        let draft = format!("Section {section} of the Sample Levy Act 2099 says \"{quote}\".");
        quotations_at(&connection, &draft).remove(0)
    };
    for (section, quote) in [
        ("8-1", plain.trim_end_matches('.').to_string()),
        (
            "8-2",
            plain
                .replace("final", "\u{fb01}nal")
                .trim_end_matches('.')
                .to_string(),
        ),
        ("8-3", bullet.trim_end_matches('.').to_string()),
    ] {
        let found = cited(section, &quote);
        assert_eq!(found["grade"], "exact", "{quote}");
        assert!(found["quote_words"].as_u64().unwrap() >= 10);
        assert_eq!(found["other_rows"], 1, "{quote}");
        assert_eq!(found["distinct"], false, "{quote}");
    }
}

#[test]
fn other_rows_reads_a_quotation_holding_a_double_mark() {
    let c = case();
    let mut titles = sample_titles();
    let rows = &mut titles.get_mut(ACT).unwrap().1;
    let text = "The 5\" widget is the approved fabricated form for each reporting entity.";
    for (ordinal, section) in [(6, "8-1"), (7, "8-2")] {
        rows.push(row(ACT, ordinal, Some(section), text, section, None));
    }
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let quote = text.trim_end_matches('.');
    let draft = format!("Section 8-1 of the Sample Levy Act 2099 says '{quote}'.");
    let found = quotations_at(&connection, &draft).remove(0);
    assert_eq!(found["grade"], "exact");
    assert_eq!(found["other_rows"], 1);
}

/// Rows in the forms `other_rows` and `quotes::grade` might read differently.
const FORMS: [&str; 18] = [
    "the final non-widget amount",
    "the \u{fb01}nal non\u{2011}widget amount",
    "the\u{a0}final  non\u{2010}widget\namount",
    "the \u{ff46}inal non-widget amount",
    "the final *non-widget amount",
    "The Final Non-Widget Amount",
    "the f\u{ed}nal non-widget amount",
    "levy \u{f0b7} then the return",
    "levy \u{f0b7} then the return",
    "levy then the return",
    "the taxpayer's \"widget\" rate",
    "the taxpayer\u{2019}s \u{201c}widget\u{201d} rate",
    "a 5\" widget (see NEAR AND OR NOT) ^ rate",
    "a 5\" widget (see NEAR AND OR NOT) ^ rate",
    "$1.50 at 10% of 5*3: rate",
    "$1.50 at 10% of 53: rate",
    "- (a) the first thing\n> Note: a rule",
    "(a) the first thing Note: a rule",
];

#[test]
fn other_rows_agrees_with_grading_every_indexed_row() {
    let c = case();
    let mut titles = sample_titles();
    let rows = &mut titles.get_mut(ACT).unwrap().1;
    for (ordinal, text) in (6..).zip(FORMS) {
        let section = format!("8-{ordinal}");
        rows.push(row(ACT, ordinal, Some(&section), text, &section, None));
    }
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();
    let mut statement = connection.prepare("SELECT row_id, text FROM rows").unwrap();
    let read = |row: &rusqlite::Row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?));
    let indexed: Vec<(String, String)> = statement
        .query_map([], read)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let (mut compared, mut repeated) = (0, 0);
    for quote in FORMS {
        let (open, close) = [('"', '"'), ('\u{201c}', '\u{201d}')]
            .into_iter()
            .find(|(open, close)| !quote.contains([*open, *close]))
            .unwrap();
        for (ordinal, text) in (6..).zip(FORMS) {
            if !quotes::grade(quote, text).held() {
                continue;
            }
            let id = format!("{ACT}:{ordinal:04}:8-{ordinal}");
            let holds = |(other, text): &&(String, String)| {
                *other != id && quotes::grade(quote, text).held()
            };
            let draft = format!(
                "Section 8-{ordinal} of the Sample Levy Act 2099 says {open}{quote}{close}."
            );
            let found = quotations_at(&connection, &draft).remove(0);
            assert_eq!(found["quote"], quote);
            let expected = indexed.iter().filter(holds).count();
            assert_eq!(found["other_rows"], expected, "{quote} in 8-{ordinal}");
            compared += 1;
            repeated += usize::from(expected > 0);
        }
    }
    // Each form must have reached the comparison, or the test proves nothing.
    assert!(compared >= FORMS.len(), "{compared} compared");
    assert!(repeated >= 8, "{repeated} repeated");
}

/// Each line of a `--json` run that exits 0.
fn json_lines(args: &[&str], dir: &Path) -> Vec<Value> {
    let (code, out, err) = cli(args, dir);
    assert_eq!(code, 0, "{err}");
    out.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn max_chars_withholds_the_hits_past_the_budget_and_says_so() {
    let c = case();
    built(&c);
    let dir = c.out.parent().unwrap();
    let (code, out, err) = cli(&["query", "index.sqlite", "widget", "--json"], dir);
    assert_eq!(code, 0, "{err}");
    let all: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(all.len() >= 3 && all.iter().all(|h| h.get("truncated").is_none()));
    // A budget that holds the first 2 lines and not the third.
    let sizes: Vec<usize> = out.lines().map(|l| l.chars().count()).collect();
    let budget = 1000.max(sizes[0] + sizes[1]);
    assert!(sizes[0] + sizes[1] + sizes[2] > budget);
    let max = budget.to_string();
    let capped = json_lines(
        &[
            "query",
            "index.sqlite",
            "widget",
            "--json",
            "--max-chars",
            &max,
        ],
        dir,
    );
    let (marker, shown) = capped.split_last().unwrap();
    assert_eq!(shown, &all[..2]);
    assert_eq!(
        *marker,
        json!({"truncated": true, "list": "rows", "shown": 2, "withheld": all.len() - 2,
               "limit": 10, "max_chars": budget})
    );
    let (code, text, _) = cli(
        &["query", "index.sqlite", "widget", "--max-chars", &max],
        dir,
    );
    assert_eq!(code, 0);
    assert!(text.contains(&format!(
        "[truncated] 2 rows shown, {} withheld: past --limit 10 or --max-chars {budget}\n",
        all.len() - 2
    )));
    assert!(text.contains("\n2 rows. "));
    let (_, text, _) = cli(&["query", "index.sqlite", "widget"], dir);
    assert!(!text.contains("[truncated]"));
}

#[test]
fn define_and_refs_take_a_limit_and_mark_what_they_withhold() {
    let c = case();
    built(&c);
    let dir = c.out.parent().unwrap();
    let all = json_lines(&["define", "index.sqlite", "widget", "--json"], dir);
    assert_eq!(all.len(), 2);
    let capped = json_lines(
        &["define", "index.sqlite", "widget", "--json", "--limit", "1"],
        dir,
    );
    assert_eq!(capped[0], all[0]);
    assert_eq!(
        capped[1],
        json!({"truncated": true, "list": "rows", "shown": 1, "withheld": 1, "limit": 1, "max_chars": 20000})
    );
    let (_, text, _) = cli(&["define", "index.sqlite", "widget", "--limit", "1"], dir);
    assert!(
        text.contains(
            "[truncated] 1 rows shown, 1 withheld: past --limit 1 or --max-chars 20000\n"
        )
    );

    let row = format!("{ACT}:0002:2{NBH}1");
    let full = &json_lines(&["refs", "index.sqlite", &row, "--json"], dir)[0];
    let count = |report: &Value, key: &str| report[key].as_array().unwrap().len();
    assert!(count(full, "cites") >= 2 && count(full, "cited_by") >= 2);
    assert!(full.get("truncated").is_none());
    let capped = &json_lines(
        &["refs", "index.sqlite", &row, "--json", "--limit", "1"],
        dir,
    )[0];
    assert_eq!(capped["cites"], json!([full["cites"][0]]));
    assert_eq!(capped["cited_by"], json!([full["cited_by"][0]]));
    assert_eq!(
        capped["truncated"],
        json!({"withheld": {"cites": count(full, "cites") - 1,
                            "cited_by": count(full, "cited_by") - 1},
               "limit": 1, "max_chars": 20000})
    );
    let (_, text, _) = cli(&["refs", "index.sqlite", &row, "--limit", "1"], dir);
    assert!(text.contains(&format!(
        "  [truncated] withheld {} cites, {} cited_by: past --limit 1 or --max-chars 20000\n",
        count(full, "cites") - 1,
        count(full, "cited_by") - 1
    )));
    for bad in ["999", "100001"] {
        assert_eq!(
            cli(
                &["query", "index.sqlite", "widget", "--max-chars", bad],
                dir
            ),
            (
                1,
                String::new(),
                "error: --max-chars must be from 1000 to 100000\n".into()
            )
        );
    }
}

#[test]
fn the_character_budget_is_shared_by_refs_lists_in_order() {
    let c = case();
    built(&c);
    let dir = c.out.parent().unwrap();
    let row = format!("{ACT}:0002:2{NBH}1");
    let entries = |report: &Value| -> Vec<Value> {
        ["cites", "cited_by"]
            .iter()
            .flat_map(|key| report[*key].as_array().unwrap().clone())
            .collect()
    };
    let full = &json_lines(&["refs", "index.sqlite", &row, "--json"], dir)[0];
    let cites = full["cites"].as_array().unwrap().len();
    let all = entries(full);
    let mut kept_counts = Vec::new();
    for budget in (1000..=6000).step_by(50) {
        let max = budget.to_string();
        let capped = &json_lines(
            &["refs", "index.sqlite", &row, "--json", "--max-chars", &max],
            dir,
        )[0];
        let kept = entries(capped);
        // Whatever the budget, the rows kept are the first rows of the lists in order.
        assert_eq!(kept, all[..kept.len()], "budget {budget}");
        let withheld: u64 = match capped.get("truncated") {
            Some(t) => t["withheld"]
                .as_object()
                .unwrap()
                .values()
                .map(|n| n.as_u64().unwrap())
                .sum(),
            None => 0,
        };
        assert_eq!(kept.len() + usize::try_from(withheld).unwrap(), all.len());
        kept_counts.push(kept.len());
    }
    // The budget cut inside cited_by after keeping every cite, and also let all through.
    assert!(
        kept_counts.iter().any(|&n| n > cites && n < all.len()),
        "{kept_counts:?}"
    );
    assert_eq!(kept_counts.last(), Some(&all.len()));
}

#[test]
fn define_json_says_when_the_term_itself_is_not_defined() {
    let c = case();
    built(&c);
    let dir = c.out.parent().unwrap();
    let note = "No definition paragraph found. The term may be defined another way, in a \
                title this index does not hold or in a row it does not read as definitions; \
                this is not a finding that it has its ordinary meaning.";
    let status = |term: &str, title: Value, longer: usize| {
        json!({"term": term, "defined": false, "register_id": title,
               "longer_terms": longer, "note": note})
    };
    assert_eq!(
        json_lines(&["define", "index.sqlite", "gizmo", "--json"], dir),
        [status("gizmo", Value::Null, 0)]
    );
    assert_eq!(
        json_lines(
            &[
                "define",
                "index.sqlite",
                "gizmo",
                "--title",
                OTHER,
                "--json"
            ],
            dir
        ),
        [status("gizmo", json!(OTHER), 0)]
    );
    // A term defined only as the start of longer terms is not itself defined.
    let found = json_lines(&["define", "index.sqlite", "approved", "--json"], dir);
    assert_eq!(found[0], status("approved", Value::Null, 1));
    assert_eq!(found[1]["term"], "approved gadget");
    assert_eq!(found.len(), 2);
    let (_, text, _) = cli(&["define", "index.sqlite", "approved"], dir);
    assert!(text.starts_with(
        "approved has no definition of its own here; the defined terms below begin with it.\n"
    ));
    // A defined term has no status line, in any case.
    let found = json_lines(&["define", "index.sqlite", "WIDGET", "--json"], dir);
    assert!(found.iter().all(|item| item.get("defined").is_none()));
    assert_eq!(found.len(), 2);
}

#[test]
fn the_undefined_line_counts_every_longer_term_before_the_caps() {
    let c = case();
    let mut titles = sample_titles();
    let other = &mut titles.get_mut(OTHER).unwrap().1[1];
    other["text"] =
        json!("widget means a small device.\n\napproved widget means a widget on the list.");
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let dir = c.out.parent().unwrap();
    let args = [
        "define",
        "index.sqlite",
        "approved",
        "--json",
        "--follow",
        "--limit",
        "1",
    ];
    let lines = json_lines(&args, dir);
    assert_eq!(lines.len(), 3);
    assert_eq!(
        (&lines[0]["defined"], &lines[0]["longer_terms"]),
        (&json!(false), &json!(2))
    );
    assert_eq!(lines[1]["term"], "approved gadget");
    assert!(lines[1]["refers_to"].is_array());
    assert_eq!(
        (&lines[2]["shown"], &lines[2]["withheld"]),
        (&json!(1), &json!(1))
    );
}

/// Every tool that answers with a provision gives its verbatim text and the register's
/// page and source for its title, so a reader can check the text there.
#[test]
fn every_tool_gives_the_provision_text_and_its_register_links() {
    let (_c, connection) = quoted_case();
    let linked = |v: &Value, what: &str| {
        for key in ["register_page", "source_url"] {
            let url = v[key].as_str().unwrap_or_default();
            assert!(url.starts_with("https://"), "{what} {key}: {v}");
        }
    };
    let texted = |v: &Value, key: &str, what: &str| {
        let text = v[key].as_str().unwrap_or_default();
        assert!(!text.is_empty(), "{what} {key}: {v}");
    };
    let hits = values(search::query(&connection, &["widget".into()], None, 10).unwrap());
    assert!(!hits.is_empty());
    for hit in &hits {
        linked(hit, "query");
        texted(hit, "text", "query");
    }
    let found = search::define(&connection, "widget", None).unwrap();
    let followed = values(search::follow_definitions(&connection, found).unwrap());
    assert!(!followed.is_empty());
    let mut reached = 0;
    for hit in &followed {
        linked(hit, "define");
        texted(hit, "definition", "define");
        for cited in hit["refers_to"].as_array().unwrap() {
            for target in cited["rows"].as_array().unwrap() {
                linked(target, "define --follow");
                texted(target, "text", "define --follow");
                reached += 1;
            }
        }
    }
    assert!(reached > 0, "no definition reached a row");
    let report = value(&search::refs(&connection, &format!("{ACT}:0002:2{NBH}1")).unwrap());
    linked(&report, "refs");
    texted(&report, "text", "refs");
    let targets: Vec<&Value> = report["cites"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|cited| cited["rows"].as_array().unwrap())
        .collect();
    let citing = report["cited_by"].as_array().unwrap();
    assert!(!targets.is_empty() && !citing.is_empty());
    for row in targets.into_iter().chain(citing) {
        linked(row, "refs row");
        texted(row, "text", "refs row");
    }
    let draft = format!("{AT} says \"the widget costs less than\".");
    let checked = values(search::cite_check(&connection, &draft, None).unwrap());
    assert_eq!(checked[0]["outcome"], "resolved");
    linked(&checked[0], "cite-check");
    texted(&checked[0], "text", "cite-check");
    let row = format!("{ACT}:0006:7-1");
    let held = value(&search::refs(&connection, &row).unwrap());
    assert_eq!(checked[0]["rows"], json!([row]));
    assert_eq!(checked[0]["text"], held["text"]);
    // A citation that reaches no row has no text, but keeps its title's links.
    let draft = AT.replace("7-1", "7-99");
    let unheld = values(search::cite_check(&connection, &draft, None).unwrap());
    assert_eq!(unheld[0]["outcome"], "not_held");
    assert_eq!(unheld[0]["text"], Value::Null);
    linked(&unheld[0], "cite-check not_held");
    let quoted = value(&search::quote(&connection, &row, "the widget costs less than").unwrap());
    linked(&quoted, "quote");
    texted(&quoted, "text", "quote");
}

fn sweep_text_budgets(dir: &Path, base: &[&str]) -> Vec<String> {
    (1000..=8000)
        .step_by(250)
        .map(|budget| {
            let max = budget.to_string();
            let mut args = base.to_vec();
            args.extend(["--max-chars", &max]);
            let (code, out, err) = cli(&args, dir);
            assert_eq!(code, 0, "{args:?}: {err}");
            out
        })
        .collect()
}

fn assert_crosses_truncation_boundary(label: &str, outputs: &[String], marker: &str) {
    let first = outputs.first().expect("non-empty budget sweep");
    let last = outputs.last().expect("non-empty budget sweep");
    assert!(
        first.contains("[truncated]") && first.contains(marker),
        "{label}: expected smallest budget to truncate with {marker:?}:\n{first}"
    );
    assert!(
        !last.contains("[truncated]"),
        "{label}: expected largest budget not to truncate:\n{last}"
    );
}

fn is_json_truncated(dir: &Path, base: &[&str], max_chars: &str) -> bool {
    let mut args = base.to_vec();
    args.extend(["--json", "--max-chars", max_chars]);
    json_lines(&args, dir)
        .iter()
        .any(|v| v.get("truncated").is_some())
}

/// Text output prints no provision text, so lengthening every row's text in the
/// index changes no line `refs` or `define --follow` prints, whatever `--max-chars`.
#[test]
fn text_output_is_capped_without_the_provision_text() {
    let (c, connection) = quoted_case();
    drop(connection);
    let dir = c.out.parent().unwrap();
    let row = format!("{ACT}:0002:2{NBH}1");
    let refs_args = ["refs", "index.sqlite", row.as_str()];
    let define_args = ["define", "index.sqlite", "widget", "--follow"];

    let refs_before = sweep_text_budgets(dir, &refs_args);
    let define_before = sweep_text_budgets(dir, &define_args);
    assert_crosses_truncation_boundary("refs", &refs_before, "  [truncated] withheld ");
    assert_crosses_truncation_boundary(
        "define --follow",
        &define_before,
        " withheld: past --limit ",
    );
    assert!(!is_json_truncated(dir, &refs_args, "8000"));
    assert!(!is_json_truncated(dir, &define_args, "4000"));

    let index = rusqlite::Connection::open(&c.out).unwrap();
    let pad = " x".repeat(1500);
    index
        .execute("UPDATE rows SET text = text || ?1", [&pad])
        .unwrap();
    drop(index);

    // Padded provision text overflows the matching JSON budget for both commands,
    // proving text mode stripped the padded fields across every budget.
    assert!(is_json_truncated(dir, &refs_args, "8000"));
    assert!(is_json_truncated(dir, &define_args, "4000"));
    assert_eq!(sweep_text_budgets(dir, &refs_args), refs_before);
    assert_eq!(sweep_text_budgets(dir, &define_args), define_before);
}

#[test]
fn a_definition_citing_another_act_looks_that_act_up() {
    let (_c, connection) = quoted_case();
    let hit = loads_standard(
        r#"{"definition": "has the meaning given by section 5 of the Other Sample Act 2099.", "register_id": "C2099A00001"}"#,
    )
    .unwrap();
    let followed = values(search::follow_definitions(&connection, vec![hit]).unwrap());
    assert_eq!(
        followed[0]["refers_to"].as_array().unwrap().len(),
        1,
        "{followed:?}"
    );
}

#[test]
fn refs_accepts_citations_in_prose_authorities_and_act_first_forms() {
    const TAA: &str = "C1953A00001";
    const GST: &str = "C2004A00446";
    const COMMA_ACT: &str = "C1974A00001";
    const NO2_ACT: &str = "C2099A00003";
    const REG1997: &str = "F2021L00206";
    const AASB: &str = "F2021L00963";
    const ORDERS: &str = "F2004B00108";
    const DET: &str = "F2099L00099";
    const GST_FREE: &str = "F2025L00029";
    const NO1_DET: &str = "F2017L00001";
    let c = case();
    let mut titles = sample_titles();
    titles.insert(
        ITAA,
        (
            "Income Tax Assessment Act 1997",
            vec![
                row(
                    ITAA,
                    1,
                    Some("104-10"),
                    "A *widget is a CGT asset. See section 2\u{2011}1 of the Sample Levy Act 2099.",
                    "104-10 Disposal of a CGT asset: CGT event A1",
                    None,
                ),
                row(
                    ITAA,
                    2,
                    Some("995-1"),
                    "widget means a sample asset.",
                    "995-1 Definitions",
                    None,
                ),
            ],
        ),
    );
    titles.insert(
        TAA,
        (
            "Taxation Administration Act 1953",
            vec![row(
                TAA,
                1,
                Some("12-35"),
                "Pay an amount under section 104-10 of the ITAA 1997.",
                "12-35 Payment",
                Some("Schedule 1"),
            )],
        ),
    );
    titles.insert(
        GST,
        (
            "A New Tax System (Goods and Services Tax) Act 1999",
            vec![row(
                GST,
                1,
                Some("9-5"),
                "A taxable supply is made.",
                "9-5 Taxable supplies",
                None,
            )],
        ),
    );
    titles.insert(
        COMMA_ACT,
        (
            "Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974",
            vec![row(
                COMMA_ACT,
                1,
                Some("5"),
                "Rate is 10%.",
                "5 Rate",
                Some("Schedule 1"),
            )],
        ),
    );
    titles.insert(
        NO2_ACT,
        (
            "Sample Levy Act (No. 2) 2099",
            vec![row(
                NO2_ACT,
                1,
                Some("3"),
                "Supplemental levy.",
                "3 Supplemental",
                None,
            )],
        ),
    );
    titles.insert(
        REG1997,
        (
            "Income Tax Assessment (1997 Act) Regulations 2021",
            vec![row(
                REG1997,
                1,
                Some("1"),
                "Name of regulations.",
                "1 Name",
                None,
            )],
        ),
    );
    titles.insert(
        AASB,
        (
            "Accounting Standard AASB 2021-5 Leases",
            vec![row(AASB, 1, Some("1"), "Scope.", "1 Scope", None)],
        ),
    );
    titles.insert(
        ORDERS,
        (
            "Superannuation (Family Law \u{2014} Parliamentary Contributory Superannuation Act 1948) Orders 2004",
            vec![row(ORDERS, 1, Some("1"), "Citation.", "1 Citation", None)],
        ),
    );
    titles.insert(
        DET,
        (
            "Sample Levy Determination 2099",
            vec![row(
                DET,
                1,
                Some("1"),
                "Instrument rate.",
                "1 Instrument",
                Some("Schedule 1"),
            )],
        ),
    );
    titles.insert(
        GST_FREE,
        (
            "A New Tax System (Goods and Services Tax) (GST\u{2011}free Food) Determination 2025",
            vec![row(
                GST_FREE,
                1,
                Some("1"),
                "GST-free item.",
                "1 Item",
                None,
            )],
        ),
    );
    titles.insert(
        NO1_DET,
        (
            "Sample Incidental Determination 2017 (No. 1)",
            vec![row(
                NO1_DET,
                1,
                Some("1"),
                "Incidental item.",
                "1 Incidental",
                None,
            )],
        ),
    );
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let connection = search::open_index(&s(&c.out)).unwrap();

    let itaa_row = format!("{ITAA}:0001:104-10");
    let taa_row = format!("{TAA}:0001:12-35");
    let gst_row = format!("{GST}:0001:9-5");
    let act_row = format!("{ACT}:0002:2{NBH}1");
    let other_row = format!("{OTHER}:0001:5");
    let rules_row = format!("{INSTRUMENT}:0001:1");
    let comma_row = format!("{COMMA_ACT}:0001:5");
    let no2_row = format!("{NO2_ACT}:0001:3");
    let reg_row = format!("{REG1997}:0001:1");
    let aasb_row = format!("{AASB}:0001:1");
    let orders_row = format!("{ORDERS}:0001:1");
    let det_row = format!("{DET}:0001:1");
    let gst_free_row = format!("{GST_FREE}:0001:1");
    let no1_det_row = format!("{NO1_DET}:0001:1");

    let cases: &[(&str, &str)] = &[
        ("ITAA 1997 s 104-10", &itaa_row),
        ("ITAA 1997 s. 104-10", &itaa_row),
        ("ITAA 1997 s.104-10", &itaa_row),
        ("ITAA 1997, s 104-10", &itaa_row),
        ("ITAA 1997 section 104-10", &itaa_row),
        ("ITAA 1997 subsection 104-10(1)", &itaa_row),
        ("ITAA 1997 paragraph 104-10(1)(a)", &itaa_row),
        ("ITAA 1997 subs 104-10(1)", &itaa_row),
        ("ITAA 1997 subsec. 104-10(1)", &itaa_row),
        ("ITAA 1997 para 104-10(1)(a)", &itaa_row),
        ("ITAA 1997 subpara 104-10(1)(a)(i)", &itaa_row),
        ("ITAA 1997 (Cth) s 104-10", &itaa_row),
        ("section 104-10 of the ITAA 1997", &itaa_row),
        ("s 104-10 of the ITAA 1997", &itaa_row),
        ("s 104-10 of the Income Tax Assessment Act 1997", &itaa_row),
        ("Income Tax Assessment Act 1997 s 104-10", &itaa_row),
        ("section 104-10 of the ITAA 1997 (Cth)", &itaa_row),
        ("GST Act s 9-5", &gst_row),
        ("TAA 1953 s 12-35 in Schedule 1", &taa_row),
        ("TAA 1953 Schedule 1 s 12-35", &taa_row),
        ("s 12-35 in Schedule 1 to the TAA 1953", &taa_row),
        ("Sample Levy Act 2099 s 2-1", &act_row),
        ("Sample Levy Act 2099 s 2-1.", &act_row),
        ("subsection 2-1(1) of the Sample Levy Act 2099", &act_row),
        ("Sample Levy Rules 2099 s 1", &rules_row),
        ("Other Sample Act 2099 s 5", &other_row),
        (
            "Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974 s 5",
            &comma_row,
        ),
        (
            "section 5 of the Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974",
            &comma_row,
        ),
        ("Sample Levy Act (No. 2) 2099 s 3", &no2_row),
        ("section 3 of the Sample Levy Act (No. 2) 2099", &no2_row),
        ("Sample Levy Act (No. 2) 2099 (Cth) s 3", &no2_row),
        (
            "Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974 (Cth) s 5",
            &comma_row,
        ),
        ("section 104-10 of the *ITAA 1997*", &itaa_row),
        ("section 104-10 of the *ITAA 1997* (Cth)", &itaa_row),
        ("TAA 1953 s 12-35 in Schedule 1 (Cth)", &taa_row),
        ("TAA 1953 Schedule 1 (Cth) s 12-35", &taa_row),
        ("s 12-35 in Schedule 1 of the TAA 1953", &taa_row),
        (
            "Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974 Schedule 1 s 5",
            &comma_row,
        ),
        (
            "section 5 in Schedule 1 to the Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974",
            &comma_row,
        ),
        (
            "section 1 in Schedule 1 to the Sample Levy Determination 2099",
            &det_row,
        ),
        (
            "Sample Incidental Determination 2017 (No. 1) s 1",
            &no1_det_row,
        ),
        (
            "Sample Incidental Determination 2017 (No. 1) (Cth) s 1",
            &no1_det_row,
        ),
        (
            "section 1 of the Sample Incidental Determination 2017 (No. 1) (Cth)",
            &no1_det_row,
        ),
        (
            "Income Tax Assessment (1997 Act) Regulations 2021 s 1",
            &reg_row,
        ),
        (
            "section 1 of the Income Tax Assessment (1997 Act) Regulations 2021",
            &reg_row,
        ),
        ("Accounting Standard AASB 2021-5 Leases s 1", &aasb_row),
        (
            "section 1 of the Accounting Standard AASB 2021-5 Leases",
            &aasb_row,
        ),
        (
            "Superannuation (Family Law \u{2014} Parliamentary Contributory Superannuation Act 1948) Orders 2004 s 1",
            &orders_row,
        ),
        (
            "section 1 of the Superannuation (Family Law \u{2014} Parliamentary Contributory Superannuation Act 1948) Orders 2004",
            &orders_row,
        ),
        (
            "A New Tax System (Goods and Services Tax) (GST\u{2011}free Food) Determination 2025 s 1",
            &gst_free_row,
        ),
        (
            "A New Tax System (Goods and Services Tax) (GST\u{2010}free Food) Determination 2025 s 1",
            &gst_free_row,
        ),
        (
            "section 1 of the A New Tax System (Goods and Services Tax) (GST\u{2011}free Food) Determination 2025",
            &gst_free_row,
        ),
    ];

    for (citation, row_id) in cases {
        let expected = value(&search::refs(&connection, row_id).unwrap());
        let got = value(&search::refs(&connection, citation).unwrap());
        assert_eq!(got, expected, "{citation}");
    }

    // Held `ITAA 1997` must not resolve a longer unheld Amendment Act title.
    let error = search::refs(&connection, "ITAA 1997 Amendment Act 2025 s 1")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("not in the index") && !error.contains("nearest held"),
        "{error}"
    );

    let dir = c.out.parent().unwrap();
    let (code, help_out, help_err) = cli(&["refs", "--help"], dir);
    assert_eq!((code, help_err.as_str()), (0, ""));
    assert!(
        help_out.contains("TARGET") && help_out.contains("ITAA 1997 s 104-10"),
        "{help_out}"
    );
    let (code, out, err) = cli(
        &[
            "refs",
            "index.sqlite",
            "ITAA 1997 s 104-10",
            "--terms",
            "--json",
        ],
        dir,
    );
    assert_eq!(code, 0, "{err}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["row_id"], itaa_row);
    assert_eq!(report["terms"][0]["term"], "widget");
    assert_eq!(
        report["terms"][0]["definitions"][0]["row_id"],
        format!("{ITAA}:0002:995-1")
    );
    assert_eq!(report["cites"][0]["rows"][0]["row_id"], act_row);

    let (code, text_out, err) = cli(&["refs", "index.sqlite", "Sample Levy Act 2099 s 2-1"], dir);
    assert_eq!(code, 0, "{err}");
    let (_, row_text_out, _) = cli(&["refs", "index.sqlite", &act_row], dir);
    assert_eq!(text_out, row_text_out);
}

#[test]
fn refs_refuses_invalid_ambiguous_container_range_and_missing_citations() {
    let c = case();
    let connection = built(&c);
    let dir = c.out.parent().unwrap();

    for (input, fragment) in [
        ("C2099A00001:0099:9", "not in the index"),
        ("", "not in the index"),
        ("x", "not in the index"),
        ("section 2-1", "no title is named"),
        ("s 104-10", "no title is named"),
        ("section 2-1 of this Act", "no title is named"),
        ("Sample Levy Act 2099 s 1", "several rows share this number"),
        (
            "section 1 of the Sample Levy Act 2099",
            "several rows share this number",
        ),
        ("Division 2 of the Sample Levy Act 2099", "division"),
        ("Sample Levy Act 2099 Div 2", "division"),
        ("Sample Levy Act 2099 Subdiv 2-A", "subdivision"),
        ("sections 2-1 to 3-1 of the Sample Levy Act 2099", "range"),
        ("Sample Levy Act 2099 s 2-1 to 3-1", "range"),
        ("Sample Levy Act 2099 s 2-1 to s 3-1", "range"),
        (
            "sections 2-1 and 3-1 of the Sample Levy Act 2099",
            "multiple",
        ),
        ("Sample Levy Act 2099 ss 2-1 and 3-1", "multiple"),
        ("sections 2-1 and 4 of the Sample Levy Act 2099", "multiple"),
        ("Sample Levy Act 2099 ss 2-1 and 4", "multiple"),
        ("sections 1 and 2-1 of the Sample Levy Act 2099", "multiple"),
        ("Sample Levy Act 2099 s 2-1 and s 4", "multiple"),
        ("Sample Levy Act 2099 s 9", "nearest held sections: 4"),
        ("Missing Act 2099 s 9", "not in the index"),
        ("ITAA 1997 s 104-10", "not in the index"),
        (
            "Sample Levy Act 2099 Amendment Act 2025 s 1",
            "not in the index",
        ),
        ("Itaa 1997 s 104-10", "not in the index"),
        ("section 1 of the ITAA 1997 s 8-1", "not in the index"),
        ("Sample Levy Act 2099 s 2-1 extra", "not in the index"),
        ("foo Sample Levy Act 2099 s 2-1", "not in the index"),
        (
            "section 6.1 of the Sample Levy Act 2099",
            "not in the index",
        ),
        (
            "Subdivision B of the Sample Levy Act 2099",
            "not in the index",
        ),
        ("Sample Levy Act 2099 Div 99", "not in the index"),
        (
            "section 5 of the Missing Ordinance 2099",
            "not in the index",
        ),
        ("section 2-1 (Cth)", "not in the index"),
        (
            "section 2-1 of the Sample Levy Act 2099 (Cth) extra",
            "not in the index",
        ),
        ("Sample Levy Act 2099 (NSW) s 2-1", "not in the index"),
        ("Sample Levy Act 2099 (Tas) s 2-1", "not in the index"),
        ("Sample Levy Act 2099 (No. 2) s 2-1", "not in the index"),
        (
            "d\u{0131}v 2 of the Sample Levy Act 2099",
            "not in the index",
        ),
        ("Sample Levy Act 2099 subd\u{0131}v 2-A", "not in the index"),
        (
            "section 6.1 and section 2-1 of the Sample Levy Act 2099",
            "not in the index",
        ),
        (
            "Division 6.1 and section 2-1 of the Sample Levy Act 2099",
            "not in the index",
        ),
    ] {
        let error = search::refs(&connection, input).unwrap_err().to_string();
        assert!(error.contains(fragment), "{input:?}: {error:?}");
        if fragment == "not in the index" {
            assert!(!error.contains("nearest held"), "{input:?}: {error:?}");
        }
        let (code, out, err) = cli(&["refs", "index.sqlite", input], dir);
        assert_eq!((code, out.as_str()), (1, ""), "{input:?}");
        assert!(err.contains(fragment), "{input:?}: {err:?}");
        if fragment == "not in the index" {
            assert!(!err.contains("nearest held"), "{input:?}: {err:?}");
        }
    }

    // Ambiguous section lists both matching row IDs.
    let error = search::refs(&connection, "Sample Levy Act 2099 s 1")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(&format!("{ACT}:0001:1")) && error.contains(&format!("{ACT}:0005:1")),
        "{error}"
    );

    // Duplicate title name is refused as ambiguous rather than picked arbitrarily.
    let dup = case();
    let mut titles = sample_titles();
    titles.get_mut(OTHER).unwrap().0 = "Sample Levy Act 2099";
    titles.insert(
        "C1974A00001",
        (
            "Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974",
            vec![row("C1974A00001", 1, Some("5"), "Rate.", "5 Rate", None)],
        ),
    );
    titles.insert(
        "C1974A00002",
        (
            "Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974",
            vec![row("C1974A00002", 1, Some("5"), "Rate.", "5 Rate", None)],
        ),
    );
    write_corpus(&dup.root, &titles, &[]);
    build(&dup);
    let dup_conn = search::open_index(&s(&dup.out)).unwrap();
    for citation in [
        "Sample Levy Act 2099 s 2-1",
        "Income Tax (Dividends, Interest and Royalties Withholding Tax) Act 1974 s 5",
    ] {
        let error = search::refs(&dup_conn, citation).unwrap_err().to_string();
        assert!(
            error.contains("2 titles share this name"),
            "{citation}: {error}"
        );
    }

    // A held title whose rows carry no section numbers omits nearest sections.
    let bare = case();
    let mut bare_titles = Titles::new();
    bare_titles.insert(
        ACT,
        (
            "Bare Act 2099",
            vec![row(ACT, 1, None, "Intro.", "Introductory", None)],
        ),
    );
    write_corpus(&bare.root, &bare_titles, &[]);
    build(&bare);
    let bare_conn = search::open_index(&s(&bare.out)).unwrap();
    let error = search::refs(&bare_conn, "Bare Act 2099 s 1")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("not in the index") && !error.contains("nearest held"),
        "{error}"
    );

    // Non-ASCII long keywords (such as dotless `ı` under case-insensitive matching)
    // must refuse even when both Division 4 and section 4 exist.
    let div = case();
    write_corpus(&div.root, &sample_titles(), &[]);
    let md_path = div
        .root
        .join("markdown")
        .join(ACT)
        .join(format!("{ACT}.md"));
    let md = std::fs::read_to_string(&md_path).unwrap().replace(
        "### Division 6.1\u{2014}Decimal",
        "### Division 4\u{2014}Definitions",
    );
    std::fs::write(&md_path, md).unwrap();
    build(&div);
    let div_conn = search::open_index(&s(&div.out)).unwrap();
    let div_err = search::refs(&div_conn, "Division 4 of the Sample Levy Act 2099")
        .unwrap_err()
        .to_string();
    assert!(div_err.contains("division"), "{div_err}");
    let sec4 = value(&search::refs(&div_conn, "Sample Levy Act 2099 s 4").unwrap());
    assert_eq!(sec4["row_id"], format!("{ACT}:0004:4"));
    for bad in [
        "d\u{0131}vision 4 of the Sample Levy Act 2099",
        "Sample Levy Act 2099 d\u{0131}vision 4",
        "sect\u{0131}on 2-1 of the Sample Levy Act 2099",
        "Sample Levy Act 2099 sect\u{0131}on 2-1",
    ] {
        let error = search::refs(&div_conn, bad).unwrap_err().to_string();
        assert!(
            error.contains("not in the index") && !error.contains("nearest held"),
            "{bad:?}: {error}"
        );
    }
}

type AuditRow = (
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    String,
    String,
);

fn read_unmatched_audit(connection: &rusqlite::Connection) -> (usize, usize, Vec<AuditRow>) {
    let meta_count: usize = connection
        .query_row(
            "SELECT value FROM meta WHERE key = 'unmatched_citations_count'",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap()
        .parse()
        .unwrap();
    let refs_count: usize = usize::try_from(
        connection
            .query_row("SELECT COUNT(*) FROM refs", [], |r| r.get::<_, i64>(0))
            .unwrap(),
    )
    .unwrap();
    let mut stmt = connection
        .prepare(
            "SELECT from_row_id, kind, to_register_id, to_key, cited_act, citation, reason \
             FROM unmatched_citations \
             ORDER BY rowid",
        )
        .unwrap();
    let rows: Vec<AuditRow> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(meta_count, rows.len());
    assert!(rows.len() <= refs_count);
    (meta_count, refs_count, rows)
}

#[test]
fn unmatched_citations_audit_classifies_all_edge_cases_deterministically() {
    let dup1 = "C2099A00010";
    let dup2 = "C2099A00011";
    let write_fixture = |root: &Path| {
        let mut null_heading_row = row(ACT, 9, Some("19"), "", "", None);
        null_heading_row["heading"] = Value::Null;

        let act_rows = vec![
            // Row 1: exercises all classification categories + negative controls + duplicates + NBH.
            row(
                ACT,
                1,
                Some("1"),
                &format!(
                    "Resolved: section 2{NBH}1, section 6 of the Other Sample Act 2099, \
                     section 15, section 16, section 17, section 19, section 20, \
                     Division 10, Division 20. \
                     Missing: section 99, Division 99, Subdivision 99-A, Division 50, section 6. \
                     Repealed: section 12, section 13, section 14, Division 30. \
                     Unheld: section 7 of the Ghost Tax Act 2099. \
                     Ambiguous: section 8 of the Shared Name Act 2099. \
                     Duplicate unmatched: section 99."
                ),
                "1 Audit driver",
                None,
            ),
            // Row 2: NBH section key (resolved)
            row(
                ACT,
                2,
                Some(&format!("2{NBH}1")),
                "Substantive widgets.",
                &format!("2{NBH}1 Widgets"),
                None,
            ),
            // Row 3: explicit repealed heading with empty text -> repealed_or_omitted
            row(ACT, 3, Some("12"), "", "12 [Repealed]", None),
            // Row 4: explicit omitted body (Tas-style) -> repealed_or_omitted
            row(ACT, 4, Some("13"), "  [omitted]\n", "13 Old levy", None),
            // Row 5: standalone Repealed body -> repealed_or_omitted
            row(
                ACT,
                5,
                Some("14"),
                "\u{00a0}Repealed ",
                "14 Older levy",
                None,
            ),
            // Row 6: substantive prose mentioning "repealed" -> resolved
            row(
                ACT,
                6,
                Some("15"),
                "Section 15 was repealed on 1 July.",
                "15 Transitional",
                None,
            ),
            // Row 7: substantive heading mentioning "repealed" -> resolved
            row(
                ACT,
                7,
                Some("16"),
                "Applies to legacy schemes.",
                "16 Application of repealed provisions",
                None,
            ),
            // Row 8: substantive prose mentioning "omitted" -> resolved
            row(
                ACT,
                8,
                Some("17"),
                "This provision must not be omitted from the calculation.",
                "17 Calculation",
                None,
            ),
            // Row 9: NULL heading and empty text -> NOT sufficient evidence of repeal -> resolved
            null_heading_row,
            // Rows 10 & 11: duplicate section key 20 with mixed statuses (1 repealed + 1 substantive) -> resolved
            row(ACT, 10, Some("20"), "[Repealed]", "20 First", None),
            row(
                ACT,
                11,
                Some("20"),
                "Substantive schedule item.",
                "20 Second",
                Some("Schedule 1"),
            ),
            // Rows 12 & 13: Division 10 has multiple substantive rows -> resolved
            row(ACT, 12, Some("10-1"), "Substantive A.", "10-1 A", None),
            row(ACT, 13, Some("10-2"), "Substantive B.", "10-2 B", None),
            // Rows 14 & 15: Division 20 has 1 substantive + 1 repealed row -> resolved
            row(ACT, 14, Some("20-1"), "Substantive C.", "20-1 C", None),
            row(ACT, 15, Some("20-2"), "[Repealed]", "20-2 D", None),
            // Rows 16 & 17: Division 30 has ONLY placeholder rows -> ONE repealed_or_omitted entry
            row(ACT, 16, Some("30-1"), "[Repealed]", "30-1 E", None),
            row(ACT, 17, Some("30-2"), "[Omitted]", "30-2 F", None),
            // Row 18: section 50 exists as section only, NOT Division 50 -> citing Division 50 is missing_provision
            row(ACT, 18, Some("50"), "Substantive fifty.", "50 Fifty", None),
        ];

        let act_struct = BTreeMap::from([
            (
                12,
                vec!["### Division 10\u{2014}All substantive".to_string()],
            ),
            (14, vec!["### Division 20\u{2014}Mixed".to_string()]),
            (16, vec!["### Division 30\u{2014}All repealed".to_string()]),
            (18, vec!["## Part 9\u{2014}Standalone".to_string()]),
        ]);

        let mut titles = BTreeMap::new();
        titles.insert(ACT, ("Sample Levy Act 2099", act_rows, act_struct));
        titles.insert(
            OTHER,
            (
                "Other Sample Act 2099",
                vec![row(
                    OTHER,
                    1,
                    Some("6"),
                    "Section 6 exists only in Other Sample Act.",
                    "6 Other",
                    None,
                )],
                BTreeMap::new(),
            ),
        );
        // Two held titles sharing the same name -> ambiguous title -> unheld_act.
        titles.insert(
            dup1,
            (
                "Shared Name Act 2099",
                vec![row(dup1, 1, Some("8"), "First shared.", "8 First", None)],
                BTreeMap::new(),
            ),
        );
        titles.insert(
            dup2,
            (
                "Shared Name Act 2099",
                vec![row(dup2, 1, Some("8"), "Second shared.", "8 Second", None)],
                BTreeMap::new(),
            ),
        );

        let mut listed = Vec::new();
        for (rid, (name, rows, structure)) in &titles {
            let directory = root.join("markdown").join(rid);
            std::fs::create_dir_all(&directory).unwrap();
            let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
            std::fs::write(directory.join("sections.jsonl"), text).unwrap();
            let mut md_lines = vec![format!("# {name}")];
            for (ordinal, entry) in rows.iter().enumerate().map(|(i, r)| (i + 1, r)) {
                md_lines.extend(structure.get(&ordinal).cloned().unwrap_or_default());
                let heading = entry["heading"].as_str().unwrap_or("");
                md_lines.push(format!("##### {heading}"));
                md_lines.push(entry["text"].as_str().unwrap().to_string());
            }
            std::fs::write(
                directory.join(format!("{rid}.md")),
                md_lines.join("\n\n") + "\n",
            )
            .unwrap();
            listed.push(json!({
                "register_id": rid, "name": name, "collection": "Act",
                "compilation_number": "1", "compilation_date": "2099-07-01",
                "version_is_current": true, "retrieved": "2099-08-01",
                "jsonl_rows": rows.len(),
                "register_page": format!("https://example.invalid/{rid}"),
                "source_url": format!("https://example.invalid/{rid}.epub"),
            }));
        }
        std::fs::write(
            root.join("sources.json"),
            json!({"retrieved": "2099-08-01", "titles": listed}).to_string(),
        )
        .unwrap();
    };

    let c1 = case();
    write_fixture(&c1.root);
    build(&c1);
    let conn1 = search::open_index(&s(&c1.out)).unwrap();
    let (count1, _, rows1) = read_unmatched_audit(&conn1);

    let from = format!("{ACT}:0001:1");
    let expected: Vec<AuditRow> = vec![
        (
            from.clone(),
            "section".into(),
            Some(ACT.into()),
            "99".into(),
            None,
            "section 99".into(),
            "missing_provision".into(),
        ),
        (
            from.clone(),
            "division".into(),
            Some(ACT.into()),
            "99".into(),
            None,
            "Division 99".into(),
            "missing_provision".into(),
        ),
        (
            from.clone(),
            "subdivision".into(),
            Some(ACT.into()),
            "99-A".into(),
            None,
            "Subdivision 99-A".into(),
            "missing_provision".into(),
        ),
        (
            from.clone(),
            "division".into(),
            Some(ACT.into()),
            "50".into(),
            None,
            "Division 50".into(),
            "missing_provision".into(),
        ),
        (
            from.clone(),
            "section".into(),
            Some(ACT.into()),
            "6".into(),
            None,
            "section 6".into(),
            "missing_provision".into(),
        ),
        (
            from.clone(),
            "section".into(),
            Some(ACT.into()),
            "12".into(),
            None,
            "section 12".into(),
            "repealed_or_omitted".into(),
        ),
        (
            from.clone(),
            "section".into(),
            Some(ACT.into()),
            "13".into(),
            None,
            "section 13".into(),
            "repealed_or_omitted".into(),
        ),
        (
            from.clone(),
            "section".into(),
            Some(ACT.into()),
            "14".into(),
            None,
            "section 14".into(),
            "repealed_or_omitted".into(),
        ),
        (
            from.clone(),
            "division".into(),
            Some(ACT.into()),
            "30".into(),
            None,
            "Division 30".into(),
            "repealed_or_omitted".into(),
        ),
        (
            from.clone(),
            "section".into(),
            None,
            "7".into(),
            Some("Ghost Tax Act 2099".into()),
            "section 7 of the Ghost Tax Act 2099".into(),
            "unheld_act".into(),
        ),
        (
            from.clone(),
            "section".into(),
            None,
            "8".into(),
            Some("Shared Name Act 2099".into()),
            "section 8 of the Shared Name Act 2099".into(),
            "unheld_act".into(),
        ),
        // Multiplicity preserved for duplicate unmatched source reference.
        (
            from,
            "section".into(),
            Some(ACT.into()),
            "99".into(),
            None,
            "section 99".into(),
            "missing_provision".into(),
        ),
    ];
    assert_eq!(rows1, expected);
    assert_eq!(count1, expected.len());

    // Two builds of the same fixture produce identical logical audit contents.
    let c2 = case();
    write_fixture(&c2.root);
    build(&c2);
    let conn2 = search::open_index(&s(&c2.out)).unwrap();
    let (count2, _, rows2) = read_unmatched_audit(&conn2);
    assert_eq!(count1, count2);
    assert_eq!(rows1, rows2);
    drop(conn1);
    drop(conn2);

    // CHECK constraint rejects unknown reasons.
    let rw = rusqlite::Connection::open(&c1.out).unwrap();
    assert!(
        rw.execute(
            "INSERT INTO unmatched_citations VALUES (?1, 'section', ?2, '1', NULL, 'section 1', 'invalid_reason')",
            [format!("{ACT}:0001:1"), ACT.to_string()],
        )
        .is_err()
    );
}

#[test]
fn unmatched_citations_audit_is_empty_when_every_citation_resolves() {
    let c = case();
    let mut titles = BTreeMap::new();
    titles.insert(
        ACT,
        (
            "Sample Levy Act 2099",
            vec![
                row(ACT, 1, Some("1"), "See section 2.", "1 Start", None),
                row(ACT, 2, Some("2"), "Substantive target.", "2 Target", None),
            ],
        ),
    );
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let conn = search::open_index(&s(&c.out)).unwrap();
    let (count, refs_count, rows) = read_unmatched_audit(&conn);
    assert_eq!(refs_count, 1);
    assert_eq!(count, 0);
    assert!(rows.is_empty());
}

#[test]
fn cite_check_reads_short_forms_act_first_unread_and_exit_codes() {
    let c = case();
    let mut titles = BTreeMap::new();
    titles.insert(
        ITAA,
        (
            "Income Tax Assessment Act 1997",
            vec![
                row(
                    ITAA,
                    1,
                    Some("8-1"),
                    "You can deduct losses.",
                    "8-1 General deductions",
                    None,
                ),
                row(
                    ITAA,
                    2,
                    Some("8-5"),
                    "Specific deductions.",
                    "8-5 Specific deductions",
                    None,
                ),
                row(
                    ITAA,
                    3,
                    Some("100A"),
                    "Reimbursement agreements.",
                    "100A Reimbursement agreements",
                    None,
                ),
                row(
                    ITAA,
                    4,
                    Some("104-10"),
                    "Disposal of a CGT asset.",
                    "104-10 CGT event A1",
                    None,
                ),
            ],
        ),
    );
    write_corpus(&c.root, &titles, &[]);
    build(&c);
    let dir = c.out.parent().unwrap();
    let run = |name: &str, text: &str, extra: &[&str]| {
        std::fs::write(dir.join(name), text).unwrap();
        let mut argv = vec!["cite-check", "index.sqlite", name];
        argv.extend(extra);
        cli(&argv, dir)
    };

    // Held short-form, pinpoint, Act-first, list and sec forms exit 0.
    let clean_forms = [
        (
            "s_held.md",
            "Under s 8-1 of the ITAA 1997 a loss is deductible.",
            &[][..],
        ),
        (
            "s_dot.md",
            "Under s. 8-1 of the ITAA 1997 a loss is deductible.",
            &[][..],
        ),
        ("s_cap_dot.md", "S. 8-1 of the ITAA 1997 applies.", &[][..]),
        (
            "sec.md",
            "Under sec 8-1 of the ITAA 1997 a loss is deductible.",
            &[][..],
        ),
        (
            "sec_dot.md",
            "Under sec. 8-1 of the ITAA 1997 a loss is deductible.",
            &[][..],
        ),
        (
            "ss_list.md",
            "Under ss 8-1 and 8-5 of the Income Tax Assessment Act 1997 (Cth).",
            &[][..],
        ),
        ("pinpoint.md", "See s 100A(1)(a) of the ITAA 1997.", &[][..]),
        ("act_first.md", "See ITAA 1997 s 8-1.", &[][..]),
        (
            "act_first_cth.md",
            "Income Tax Assessment Act 1997 (Cth) s 8-1 allows it.",
            &[][..],
        ),
        ("subs.md", "See subs 8-1(1) of the ITAA 1997.", &[][..]),
        (
            "subsec_dot.md",
            "See subsec. 104-10(1) of the ITAA 1997.",
            &[][..],
        ),
        ("para.md", "See para 8-1(2)(a) of the ITAA 1997.", &[][..]),
        (
            "subpara.md",
            "See subpara 8-1(2)(a)(i) of the ITAA 1997.",
            &[][..],
        ),
        (
            "bare_title.md",
            "Under s 8-1 a loss is deductible.",
            &["--title", ITAA][..],
        ),
    ];
    for (name, text, extra) in clean_forms {
        let mut args = extra.to_vec();
        args.push("--json");
        let (code, out, err) = run(name, text, &args);
        assert_eq!(code, 0, "{name}: {out} {err}");
        let items: Vec<Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert!(!items.is_empty(), "{name}: empty json");
        let expected_outcome = if extra.contains(&"--title") {
            "assumed"
        } else {
            "resolved"
        };
        assert!(
            items.iter().all(|i| i["outcome"] == expected_outcome),
            "{name}: {items:?}"
        );
    }

    // Missing sections exit 1 with not_held in JSON and text.
    let missing_forms = [
        (
            "m_of.md",
            "Under s 999-99 of the ITAA 1997 a claim fails.",
            &[][..],
        ),
        (
            "m_cth.md",
            "Income Tax Assessment Act 1997 (Cth) s 999-99 allows it.",
            &[][..],
        ),
        (
            "m_ss.md",
            "Under ss 999-99 and 8-1 of the Income Tax Assessment Act 1997 (Cth).",
            &[][..],
        ),
        ("m_first.md", "See ITAA 1997 s 999-99.", &[][..]),
        (
            "m_bare.md",
            "Under s 999-99 a claim fails.",
            &["--title", ITAA][..],
        ),
    ];
    for (name, text, extra) in missing_forms {
        let mut args = extra.to_vec();
        args.push("--json");
        let (code, out, _) = run(name, text, &args);
        assert_eq!(code, 1, "{name}: {out}");
        let items: Vec<Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert!(
            items.iter().any(|i| i["outcome"] == "not_held"),
            "{name}: {items:?}"
        );
    }

    // Ranges exit 1 as multi_section.
    let (code, out, _) = run(
        "range.md",
        "See ss 8-1 to 8-5 of the ITAA 1997.",
        &["--json"],
    );
    assert_eq!(code, 1, "{out}");
    let item: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(item["outcome"], "multi_section");

    // Unread citation forms exit 4 with outcome unread in JSON and text.
    for (name, text) in [
        ("u_itaa36.md", "Under s. 109ZZZ ITAA36 an amount applies."),
        (
            "u_reg.md",
            "Regulation 999.13 of the SIS Regulations 1994 applies.",
        ),
        ("u_tr.md", "As TR 9999/1 says."),
        ("u_pcg.md", "See PCG 2022/2 for the guideline."),
    ] {
        let (code, out, _) = run(name, text, &["--json"]);
        assert_eq!(code, 4, "{name}: {out}");
        let item: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(item["outcome"], "unread", "{name}: {item}");
        let (tcode, tout, _) = run(name, text, &[]);
        assert_eq!(tcode, 4, "{name}: {tout}");
        assert!(tout.contains("unread:"), "{name}: {tout}");
    }

    // Exit code precedence: 1 (not_held + unread) > 4 (resolved + unread) > 3 (none).
    let (code, _, _) = run(
        "mix_1.md",
        "See s 999-99 of the ITAA 1997 and TR 9999/1.",
        &[],
    );
    assert_eq!(code, 1);
    let (code, _, _) = run(
        "mix_4.md",
        "See s 8-1 of the ITAA 1997. TR 9999/1 agrees.",
        &[],
    );
    assert_eq!(code, 4);

    // Non-matching prose (lease, ship name, plurals, dates, U.S.) exits 3.
    let prose = "Under s 8 of the lease and s 4 of the contract, the SS Titanic and SS 396 \
        carried the cat's 2 lives, items 5 and the 1990s 3 percent rule on 23 December 2026 \
        under U.S. 100 and it 2026.";
    let (code, out, _) = run("prose.md", prose, &[]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("0 citations: no citations read."), "{out}");

    // Year prefix does not steal `s 8-1 of the ITAA 1997`.
    let (code, out, _) = run(
        "year.md",
        "In 2026 s 8-1 of the ITAA 1997 applied.",
        &["--json"],
    );
    assert_eq!(code, 0, "{out}");
    let item: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(item["key"], "8-1");
    assert_eq!(item["outcome"], "resolved");
}

/// The exit code of a check, each item's outcome and key, and the text output.
type Checked = (i32, Vec<(String, String)>, String);

fn check_draft(c: &Case, draft: &str, extra: &[&str]) -> Checked {
    let dir = c.out.parent().unwrap();
    std::fs::write(dir.join("draft.md"), draft).unwrap();
    let mut argv = vec!["cite-check", "index.sqlite", "draft.md"];
    argv.extend(extra);
    let (text_code, text, _) = cli(&argv, dir);
    argv.push("--json");
    let (code, out, _) = cli(&argv, dir);
    assert_eq!(code, text_code, "{draft}");
    let items = out
        .lines()
        .map(|line| {
            let item: Value = serde_json::from_str(line).unwrap();
            let field = |name: &str| item[name].as_str().unwrap().to_string();
            assert!(text.contains(&field("citation")), "{draft}: {text}");
            (field("outcome"), field("key"))
        })
        .collect();
    (code, items, text)
}

/// An index of `titles` (id, name and section numbers) with fabricated text.
fn numbered_corpus(c: &Case, titles: &[(&'static str, &'static str, &[&str])]) {
    let titles = titles.iter().map(|&(rid, name, sections)| {
        let rows = sections.iter().zip(1..);
        let rows = rows.map(|(s, n)| row(rid, n, Some(s), "Fabricated text.", s, None));
        (rid, (name, rows.collect()))
    });
    write_corpus(&c.root, &titles.collect(), &[]);
    build(c);
}

const TAA: &str = "C2099A00009";

/// An index of 2 titles under real names, with fabricated text.
fn short_form_corpus(c: &Case) {
    let itaa: &[&str] = &["8-1", "8-5", "100A", "999"];
    let taa: &[&str] = &["8AAB", "8-1", "284-75"];
    numbered_corpus(
        c,
        &[
            (ITAA, "Income Tax Assessment Act 1997", itaa),
            (TAA, "Taxation Administration Act 1953", taa),
        ],
    );
}

const ITAA36: &str = "C2099A00010";
const CORPORATIONS: &str = "C2099A00011";

/// An index of 3 titles that all hold sections 5, 8 and 10.
fn shared_numbers_corpus(c: &Case) {
    let itaa: &[&str] = &["5", "8", "8-1", "8-5", "10"];
    let others: &[&str] = &["5", "8", "10"];
    numbered_corpus(
        c,
        &[
            (ITAA, "Income Tax Assessment Act 1997", itaa),
            (ITAA36, "Income Tax Assessment Act 1936", others),
            (CORPORATIONS, "Corporations Act 2001", others),
        ],
    );
}

/// The exit code of a check and each item's outcome, key and title.
fn sources_of(c: &Case, draft: &str) -> (i32, Vec<(String, String, String)>) {
    let dir = c.out.parent().unwrap();
    std::fs::write(dir.join("draft.md"), draft).unwrap();
    let (code, out, _) = cli(&["cite-check", "index.sqlite", "draft.md", "--json"], dir);
    let items = out.lines().map(|line| {
        let item: Value = serde_json::from_str(line).unwrap();
        let field = |name: &str| item[name].as_str().unwrap_or_default().to_string();
        (field("outcome"), field("key"), field("register_id"))
    });
    (code, items.collect())
}

fn assert_sources(c: &Case, draft: &str, code: i32, want: &[(&str, &str, &str)]) {
    let (got, items) = sources_of(c, draft);
    let items: Vec<_> = items.iter().map(|(o, k, t)| (&**o, &**k, &**t)).collect();
    assert_eq!((got, &items[..]), (code, want), "{draft}");
}

#[test]
fn cite_check_gives_an_act_named_first_only_its_own_provisions() {
    let c = case();
    shared_numbers_corpus(&c);
    let ambiguous = &[("ambiguous", "8", "")][..];
    let unread = &[("unread", "", "")][..];
    let itaa36 = &[("resolved", "8", ITAA36)][..];
    let corporations = &[("resolved", "8", CORPORATIONS)][..];
    let itaa = &[("resolved", "8", ITAA)][..];
    let both = &[
        ("resolved", "5", CORPORATIONS),
        ("resolved", "8", CORPORATIONS),
    ][..];
    let last = &[("ambiguous", "5", ""), ("resolved", "8", CORPORATIONS)][..];
    let each = &[("resolved", "5", ITAA), ("resolved", "8", CORPORATIONS)][..];
    for (draft, code, want) in [
        // The text after the number names the source.
        ("Unlike the ITAA 1997, s 8 ITAA 1936 applies.", 0, itaa36),
        (
            "Unlike the ITAA 1997, s 8 Corporations Act 2001 applies.",
            0,
            corporations,
        ),
        ("The ITAA 1997 s 8 (ITAA 1936) applies.", 0, itaa36),
        ("Unlike the ITAA 1997, s 8 of the SISA applies.", 4, unread),
        (
            "Unlike the ITAA 1997, s 8 of the 1936 Act applies.",
            1,
            ambiguous,
        ),
        (
            "Unlike the ITAA 1997, s 8 of that Act applies.",
            1,
            ambiguous,
        ),
        (
            "Under the ITAA 1997, s 8 of that Act applies.",
            1,
            ambiguous,
        ),
        (
            "Under the ITAA 1997, s 8, Corporations Act 2001 applies.",
            1,
            ambiguous,
        ),
        (
            "The ITAA 1997 s 8 under the trust deed applies.",
            1,
            ambiguous,
        ),
        (
            "Unlike the ITAA 1997, section 8 of the lease applies.",
            1,
            ambiguous,
        ),
        (
            "The ITAA 1997 section 8 of the trust deed applies.",
            1,
            ambiguous,
        ),
        ("The ITAA 1997 section 8 of this Act applies.", 1, ambiguous),
        (
            "Unlike the ITAA 1997, section 8 ITAA 1936 applies.",
            1,
            ambiguous,
        ),
        (
            "Unlike the ITAA 1997, section 8 of the SISA applies.",
            1,
            ambiguous,
        ),
        // The words before the Act part it from the provision.
        ("Unlike the ITAA 1997, s 8 applies.", 1, ambiguous),
        ("The ITAA 1997 s 8 _ITAA 1936_ applies.", 1, ambiguous),
        (
            "Under the ITAA 1997, s 8, _ITAA 1936_ applies.",
            1,
            ambiguous,
        ),
        (
            "Under the ITAA 1997, s 8 \u{2013} Corporations Act 2001 \u{2013} applies.",
            1,
            ambiguous,
        ),
        (
            "Under the ITAA 1997, s 8 [Corporations Act 2001] applies.",
            1,
            ambiguous,
        ),
        ("**Unlike** the ITAA 1997, s 8 applies.", 1, ambiguous),
        ("As in the ITAA 1997, section 8 applies.", 1, ambiguous),
        ("As amended by the ITAA 1997, s 8 applies.", 1, ambiguous),
        // A list whose Act comes at the end.
        (
            "As amended by the ITAA 1997, s 5 and s 8 of the Corporations Act 2001 apply.",
            0,
            both,
        ),
        (
            "As amended by the ITAA 1997, section 5 and section 8 of the Corporations Act 2001 apply.",
            0,
            both,
        ),
        (
            "As amended by the ITAA 1997, section 5, and section 8 of the Corporations Act 2001 apply.",
            1,
            last,
        ),
        (
            "Under the ITAA 1997, s 5, and s 8 of the Corporations Act 2001 apply.",
            1,
            last,
        ),
        (
            "Under the ITAA 1997 s 5 and s 8 of the Corporations Act 2001 apply.",
            0,
            each,
        ),
        // A paragraph of a document about the Act.
        (
            "Explanatory Memorandum to the ITAA 1997, para 8.",
            4,
            unread,
        ),
        ("Guide to the ITAA 1997, para 8.", 4, unread),
        (
            "On the ITAA 1997, para 8 in Smith v Jones is clear.",
            4,
            unread,
        ),
        ("On the ITAA 1997, para 8 above is clear.", 4, unread),
        ("Memorandum to the Imaginary Act 2001, para 8.", 4, unread),
        (
            "The Explanatory Memorandum to the ITAA 1997, paragraph 8, says so.",
            1,
            ambiguous,
        ),
        // The Act named first is still the source.
        ("Under the ITAA 1997, s 8 applies.", 0, itaa),
        ("In accordance with the ITAA 1997, s 8 applies.", 0, itaa),
        (
            "For the purposes of the ITAA 1997, section 8 applies.",
            0,
            itaa,
        ),
        ("We rely on ITAA 1997 s 8 in this case, of course.", 0, itaa),
        (
            "ITAA 1997 s 8 (TR 2022/1) applies.",
            4,
            &[itaa[0], unread[0]],
        ),
        (
            "ITAA 1997 s 5, Corporations Act 2001 s 8 and others.",
            0,
            each,
        ),
        (
            "Sources:\n\n* ITAA 1997, s 5\n* Corporations Act 2001, s 8\n",
            0,
            each,
        ),
        ("ITAA 1997 s 8\n\nCorporations Act 2001 cases", 0, itaa),
    ] {
        assert_sources(&c, draft, code, want);
    }
}

#[test]
fn cite_check_never_cuts_a_range_or_takes_a_count_for_a_section() {
    let c = case();
    shared_numbers_corpus(&c);
    for draft in [
        "ITAA 1997 ss 5 \u{2013} 8 apply.",
        "ITAA 1997 ss 5 - 8 apply.",
        "ITAA 1997 ss 5 through 8 apply.",
        "ITAA 1997 ss 5 to 8 apply.",
        "ITAA 1997 s 5/10 applies.",
        "ITAA 1997 s 5\u{2212}1 applies.",
        "ITAA 1997 s 5 \u{2013} 1 applies.",
        "ITAA 1997 ss 5 ff apply.",
        "ITAA 1997 ss 5 and following apply.",
        "ITAA 1997 ss 5 until 8 apply.",
        "ITAA 1997 ss 5..8 apply.",
        "ITAA 1997 s 5 -1 applies.",
        "ITAA 1997 s 5 .1 applies.",
        "ITAA 1997 sections 5 - 8 apply.",
        "ITAA 1997 section 5\u{2212}1 applies.",
        "See ss 5 \u{2013} 8 of the ITAA 1997.",
        "See sections 5 \u{2013} 8 of the ITAA 1997.",
    ] {
        let (code, items) = sources_of(&c, draft);
        let items: Vec<_> = items.iter().map(|(o, k, _)| (&**o, &**k)).collect();
        assert_eq!(
            (code, &items[..]),
            (1, &[("multi_section", "5")][..]),
            "{draft}"
        );
    }
    let one = &[("resolved", "8", ITAA36)][..];
    for draft in [
        "Under ITAA 1936 s 8, 10 May 2026 is the due date.",
        "ITAA 1936 s 8 and 5 clients asked.",
        "We applied ITAA 1936 s 8 to 5 clients.",
        "ITAA 1936 s 8 \u{2013} 10 May 2026",
        "ITAA 1936 s 8 \u{2013} 2026 update",
    ] {
        assert_sources(&c, draft, 0, one);
    }
    // The long form reports what it cannot part from the date.
    let doubtful = &[("ambiguous", "8", ""), ("ambiguous", "10", "")][..];
    let draft = "Under ITAA 1936 section 8, 10 May 2026 is the due date.";
    assert_sources(&c, draft, 1, doubtful);
}

#[test]
fn cite_check_reports_every_invented_section_beside_one_that_resolves() {
    let c = case();
    short_form_corpus(&c);
    let missing = [("resolved", "8-1"), ("not_held", "999-99")];
    let bare = [("resolved", "8-1"), ("ambiguous", "999-99")];
    let unread = [("resolved", "8-1"), ("unread", "")];
    for (text, code, want) in [
        ("ITAA 1997 S 999-99.", 1, missing),
        (
            "ITAA 1997 S 77.",
            1,
            [("resolved", "8-1"), ("not_held", "77")],
        ),
        ("ITAA 1997 SS 999-99.", 1, missing),
        ("SS 999-99 of the ITAA 1997 too.", 1, missing),
        ("\u{a7} 999-99 of the ITAA 1997 too.", 1, missing),
        ("\u{a7}\u{a7}999-99 of the ITAA 1997 too.", 1, missing),
        ("See sect 999-99 of the ITAA 1997.", 1, missing),
        ("SEC 999-99 of the ITAA 1997.", 1, missing),
        ("See **s 999-99** of the ITAA 1997.", 1, missing),
        ("See _s 999-99 of the ITAA 1997_.", 1, missing),
        ("_Section 999-99 of the ITAA 1997_ too.", 1, missing),
        ("See **section 999-99** of the *ITAA 1997*.", 1, missing),
        ("See _s 999-99_ too.", 1, bare),
        (
            "S 77 applies.",
            1,
            [("resolved", "8-1"), ("ambiguous", "77")],
        ),
        (
            "S 77 of that Act too.",
            1,
            [("resolved", "8-1"), ("ambiguous", "77")],
        ),
        ("See s 999a too.", 4, unread),
        ("See ITAA 1997 s 4.2 too.", 4, unread),
        ("See ITAA 1997 ss 8-1-8-5 too.", 4, unread),
        ("See ITAA36 s 4.2 too.", 4, unread),
        ("See Imaginary Act 2001 s 4.2 too.", 4, unread),
    ] {
        let draft = format!("Section 8-1 of the ITAA 1997 applies. {text}");
        let (got, items, out) = check_draft(&c, &draft, &[]);
        let items: Vec<_> = items.iter().map(|(o, k)| (&**o, &**k)).collect();
        assert_eq!((got, &items[..]), (code, &want[..]), "{draft}: {out}");
    }
    let both = "SS 8-1 and 8-5 of the ITAA 1997 apply.";
    let (code, items, _) = check_draft(&c, both, &[]);
    assert_eq!((code, items.len()), (0, 2));
    let marked = "_It turns on section 8-1 of the ITAA 1997_ alone.";
    assert_eq!(check_draft(&c, marked, &[]).0, 0);
    // The report quotes the draft as it is written.
    let (_, _, out) = check_draft(&c, "See _s 8-1_ of the ITAA 1997.", &[]);
    assert!(out.contains("resolved: s 8-1_ of the ITAA 1997"), "{out}");
}

#[test]
fn cite_check_reads_each_citation_form_with_a_held_and_an_invented_section() {
    let c = case();
    short_form_corpus(&c);
    let forms = [
        "Under s {} of the ITAA 1997 a loss is deductible.",
        "Under s{} of the ITAA 1997 a loss is deductible.",
        "Under s. {} of the ITAA 1997 a loss is deductible.",
        "S {} of the ITAA 1997 applies.",
        "Under sec {} of the ITAA 1997 a loss is deductible.",
        "Under Sec. {} of the ITAA 1997 a loss is deductible.",
        "See subs {}(1) of the ITAA 1997.",
        "See subsec. {}(1) of the ITAA 1997.",
        "See para {}(1)(a) of the ITAA 1997.",
        "See paras {}(1)(a) and (b) of the ITAA 1997.",
        "See subpara {}(1)(a)(i) of the ITAA 1997.",
        "See section {} of the ITAA 1997.",
        "See s {}(1)(a) of the Income Tax Assessment Act 1997 (Cth).",
        "See s {} ITAA 1997.",
        "See s {} (ITAA 1997).",
        "See ITAA 1997 s {}.",
        "See ITAA 1997, s {}, for losses.",
        "See ITAA 1997 section {}.",
        "In June we met. ITAA 1997 s {} in June 2026 was new.",
        "Income Tax Assessment Act 1997 (Cth) s {} allows it.",
        "The *Income Tax Assessment Act 1997* (Cth) s {} allows it.",
        "See Income Tax\nAssessment Act 1997 s {}.",
        "In 2026 s {} of the ITAA 1997 applied.",
        "Unlike the TAA 1953, s {} of the ITAA 1997 applies.",
        "See s {} in Schedule 1 to the TAA 1953.",
        "See s {} of Sch 1 to the TAA 1953.",
        "See TAA 1953 Sch 1 s {}.",
    ];
    for form in forms {
        for (section, outcome, code) in [("8-1", "resolved", 0), ("999-99", "not_held", 1)] {
            let (got, items, text) = check_draft(&c, &form.replace("{}", section), &[]);
            let want = vec![(outcome.to_string(), section.to_string())];
            assert_eq!((got, items), (code, want), "{form}: {text}");
        }
    }
    // The text looked back over can start inside a character.
    let accented = format!("{} and ITAA 1997 s 8-1.", "\u{e9}".repeat(200));
    assert_eq!(check_draft(&c, &accented, &[]).0, 0);
    let bare = "Under s 8-1 a loss is deductible.";
    assert_eq!(check_draft(&c, bare, &["--title", ITAA]).0, 0);
    assert_eq!(check_draft(&c, bare, &[]).0, 1);
}

#[test]
fn cite_check_reads_lists_and_ranges_and_lists_what_it_leaves_out() {
    let c = case();
    short_form_corpus(&c);
    let both = &[("resolved", "8-1"), ("resolved", "8-5")][..];
    let range = &[("multi_section", "8-1")][..];
    let ambiguous = &[("ambiguous", "8-1")][..];
    let cut_short = &[("resolved", "8AAB"), ("unread", "")][..];
    for (draft, code, want) in [
        ("See ss 8-1 and 8-5 of the ITAA 1997.", 0, both),
        ("Ss 8-1 and 8-5 of the ITAA 1997 apply.", 0, both),
        ("See ss 8-1(1) and (2) and 8-5 of the ITAA 1997.", 0, both),
        ("See ss 8-1 & 8-5 of the ITAA 1997.", 0, both),
        ("See s 8-1 and s 8-5 of the ITAA 1997.", 0, both),
        ("See ITAA 1997 ss 8-1, 8-5.", 0, both),
        ("See ss 8-1 to 8-5 of the ITAA 1997.", 1, range),
        ("See ss 8-1–8-5 of the ITAA 1997.", 1, range),
        ("See s 8-1 to s 8-5 of the ITAA 1997.", 1, range),
        ("See ITAA 1997 ss 8-1 to 8-5.", 1, range),
        ("See ss 8AAB and 284-75 of the TAA 1953.", 4, cut_short),
        // The list may not be one: the last item can be the subject of `applies`.
        (
            "It turns on s 8-1 and s 8-5 of the ITAA 1997 applies.",
            1,
            &[("ambiguous", "8-1"), ("resolved", "8-5")],
        ),
        // An Act another citation names, or one a blank line away, is not this one's.
        (
            "Section 8-5 of the ITAA 1997, s 8-1 applies.",
            1,
            &[("resolved", "8-5"), ("ambiguous", "8-1")],
        ),
        ("The ITAA 1997\n\ns 8-1 applies.", 1, ambiguous),
        // A longer name that ends in a held title's is another Act's.
        (
            "See the New Income Tax Assessment Act 1997 s 8-1.",
            1,
            &[("not_held", "8-1")],
        ),
        ("Corporations Act 2001 s 999.", 1, &[("not_held", "999")]),
        ("Div 7A of the ITAA 1997.", 1, &[("not_held", "7A")]),
    ] {
        let (got, items, text) = check_draft(&c, draft, &[]);
        let items: Vec<_> = items.iter().map(|(o, k)| (&**o, &**k)).collect();
        assert_eq!((got, &items[..]), (code, want), "{draft}: {text}");
    }
    let (code, mut items, _) = check_draft(&c, "Sections 8AAB and 284-75 of the TAA 1953.", &[]);
    items.sort();
    assert_eq!((code, items.len()), (4, 2));
    assert_eq!(items[1].0, "unread");
}

#[test]
fn cite_check_lists_citations_it_cannot_read_and_exits_4() {
    let c = case();
    short_form_corpus(&c);
    for (draft, unread) in [
        ("Under s. 109ZZZ ITAA36 it is taxed.", "s. 109ZZZ ITAA36"),
        ("See ITAA36 s 8-1.", "ITAA36 s 8-1"),
        ("Under s 8-1 of the TAA it is due.", "s 8-1 of the TAA"),
        ("See s 4.2 of the ITAA 1997.", "s 4.2 of the ITAA 1997"),
        (
            "See section 4.2 of the ITAA 1997.",
            "section 4.2 of the ITAA 1997",
        ),
        ("See Div 8-1.", "Div 8-1"),
        (
            "Regulation 999.13 of the SIS Regulations 1994",
            "Regulation 999.13 of the SIS Regulations 1994",
        ),
        ("SIS Regulations 1994 reg 13.22 applies.", "reg 13.22"),
        ("As TR 9999/1 says, it is.", "TR 9999/1"),
        ("See TR 2024/D1.", "TR 2024/D1"),
        ("See PCG 2022/2.", "PCG 2022/2"),
        ("See IT 2650.", "IT 2650"),
        ("IT 2015 applies.", "IT 2015"),
        ("Under IT 2015 the rule is clear.", "IT 2015"),
        ("See para 8 of TR 2022/1.", "para 8 of TR 2022/1"),
        (
            "Paragraph 23 of TR 2022/1 applies.",
            "Paragraph 23 of TR 2022/1",
        ),
        (
            "See paras 8 to 10 of Taxation Ruling TR 2022/1.",
            "paras 8 to 10 of Taxation Ruling TR 2022/1",
        ),
    ] {
        // `--title` never lends its title to a citation of another Act.
        for extra in [&[][..], &["--title", ITAA][..]] {
            let (code, items, text) = check_draft(&c, draft, extra);
            assert_eq!(items, [("unread".into(), String::new())], "{draft}: {text}");
            assert_eq!(code, 4, "{draft}");
            assert!(
                text.contains(&format!("line 1: unread: {unread}: ")),
                "{text}"
            );
        }
    }
}

#[test]
fn cite_check_passes_over_prose_and_keeps_exit_0_for_a_draft_that_resolves() {
    let c = case();
    short_form_corpus(&c);
    let prose = [
        "The loss was small and no law was cited.",
        "Under s 8 of the lease the tenant pays.",
        "See s 8A of the shareholders' agreement and para 4 of the deed.",
        "The SS Titanic and the SS 396 sailed.",
        "The cat's 2 lives, class S 4 shares and the 1990s 3 percent rule.",
        "On 4 December 2026 we met; the Tax Regulations 2021 were amended.",
        "It cost U.S. 100 for items 5 and 6.",
        "It ran from 2 to 5 and gained 6–7 staff.",
        "See para 5 above.",
        "See paras 5-7 below.",
        "The lease says otherwise (s 8).",
        "Clause 4 and s 8 of Lease A.",
        "Allow 5 s 3 times.",
        "It applies to Div 1 footballers.",
        "It applies to IT 2000 staff.",
        "Ticket PR 1234/5 merged.",
    ];
    for draft in prose {
        let (code, items, text) = check_draft(&c, draft, &["--title", ITAA]);
        assert_eq!((code, items.len()), (3, 0), "{draft}: {text}");
        assert!(text.contains("0 citations: no citations read."), "{text}");
        // The same prose beside a citation that resolves leaves exit 0 alone.
        let resolves = format!("Section 8-1 of the ITAA 1997 applies.\n\n{draft}");
        assert_eq!(check_draft(&c, &resolves, &[]).0, 0, "{draft}");
    }
    for draft in [
        "We applied section 8-1 of the ITAA 1997 to all 5 clients.",
        "We applied s 8-1 of the ITAA 1997 to all 5 clients.",
        "Section 8-1 of the ITAA 1997 applies to Div 1 footballers.",
        "Section 8-1 of the ITAA 1997 applies to IT 2000 staff.",
        "Sections 8-1 and 8-5 of the ITAA 1997, and section 8-1 of the TAA 1953, apply.",
    ] {
        assert_eq!(check_draft(&c, draft, &[]).0, 0, "{draft}");
    }
}
