// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! `fadden dist` and `fadden dist_verify`: ported from DistributionTests,
//! DistTableBlockParagraphTests and DistVerifyExitStatusTests in
//! tests/corpus/test_regressions.py and from tests/corpus/test_dist_paths.py.
//! Every title, row and contact is fabricated.
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use tax_radar_au::fadden::http::{Failure, Http, Request, Response};

#[path = "support/helpers.rs"]
mod helpers;
use tax_radar_au::fadden::{Run, compilations::overlaps, dist, dist_verify, rulings};
use tax_radar_au::pyjson::{self, Json};
use tax_radar_au::pyos::OsError;
use tax_radar_au::pypath::PyPath;

const PUBLIC_ID: &str = "C2004A00001";
const PRIVATE_ID: &str = "C2004A00002";
const PUBLIC_NAME: &str = "Public Tax Act";
const PRIVATE_NAME: &str = "Private Disciplinary Register";
const ALL_CAPS_ROW: &str = "| SMITH, John | 12345678 | s 30-15 |\n\
                            | McDonald, Anne | 23456789 | s 30-15 |\n\
                            | O'Brien, Patrick | 34567890 | s 30-20 |";

fn pyjson_value(value: &Value) -> Json {
    pyjson::loads_standard(&value.to_string()).unwrap()
}

/// A deployed corpus: the corpus files in the base directory and the module
/// files (the flagged list and the shipped contact allowlist) in `build/`.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    build: PathBuf,
}

impl Fixture {
    fn dist(&self) -> PathBuf {
        self.root.join("dist")
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let build = root.join("build");
    std::fs::create_dir(&build).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fadden")
            .join("pii_contact_allowlist.json"),
        build.join("pii_contact_allowlist.json"),
    )
    .unwrap();
    write(
        &build.join("pii_flagged.json"),
        &json!([{"register_id": PRIVATE_ID, "name": PRIVATE_NAME, "rows_total": 1, "rows_flagged": 1, "names_est": 3, "words": 3}])
            .to_string(),
    );
    let public = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                        "heading": "Public rate", "kind": "section", "text": "The public rate is 10%."});
    let private = json!({"register_id": PRIVATE_ID, "act": PRIVATE_NAME, "collection": "NotifiableInstrument",
                         "section": "1", "heading": "Private register", "kind": "section", "text": "Private row with 20%."});
    let mut titles = Vec::new();
    for row in [&public, &private] {
        let rid = row["register_id"].as_str().unwrap();
        write(
            &root.join("markdown").join(rid).join("sections.jsonl"),
            &format!("{row}\n"),
        );
        write(
            &root.join("markdown").join(rid).join(format!("{rid}.md")),
            &format!("# {}\n", row["act"].as_str().unwrap()),
        );
        titles.push(json!({
            "register_id": rid, "name": row["act"], "collection": row["collection"], "keywords_in_name": ["Tax"],
            "jsonl_rows": 1, "words": row["text"].as_str().unwrap().split_whitespace().count(),
            "granularity": "section", "endnotes": false, "version_is_current": true,
            "epub": format!("epub/{rid}.epub"), "markdown": format!("markdown/{rid}/{rid}.md"),
            "sections_jsonl": format!("markdown/{rid}/sections.jsonl"),
        }));
    }
    let sources = json!({
        "titles": titles,
        "counts": {"titles": 2, "acts": 1, "instruments": 1, "jsonl_rows": 2, "words_body_only": 10, "epub_bytes": 200},
        "titles_without_epub": [], "titles_not_current_version": [],
    });
    write(&root.join("sources.json"), &sources.to_string());
    write(&root.join("LICENCE-NOTICE.md"), "licence\n");
    write(
        &root.join("INDEX.md"),
        "# Index\n\n2 titles (1 Acts, 1 instruments), 2 retrieval rows, 10 words.\n\n\
         | Collection | Titles | Rows | Words |\n|---|---|---|---|\n\
         | Acts | 1 | 1 | 5 |\n| Notifiable instruments | 1 | 1 | 5 |\n\n\
         ## Acts (1)\n| [Public Tax Act](markdown/C2004A00001) | C2004A00001 |\n\n\
         ## Notifiable instruments (1)\n| [Private Disciplinary Register](markdown/C2004A00002) | C2004A00002 |\n",
    );
    write(
        &root.join("README.md"),
        "2 in-force principal titles covering tax.\n\n\
         1 Acts and 1 legislative and notifiable instruments. 2 retrieval rows, 10 words.\n\n\
         Each title is stored as:\n\n\
         - `epub/<register_id>.epub` - the file exactly as the Register served it\n\
         - `markdown/<register_id>/<register_id>.md` - full text\n\n\
         **Eleven titles name people.** The corpus carries about 3 name mentions\n\
         of disciplined agents with their registration numbers.\n\n\
         **0 titles are not the current text.** Placeholder.\n",
    );
    let rates = [
        json!({"register_id": PRIVATE_ID, "act": PRIVATE_NAME, "collection": "NotifiableInstrument", "section": "1",
               "heading": "Private rate", "topic": "income tax rates", "kind": "rate", "amounts": ["20%"],
               "content": "Private rate content must not be distributed.", "rate_id": "R00001"}),
        json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1", "heading": "Public rate",
               "topic": "income tax rates", "kind": "rate", "amounts": ["10%"], "content": "The public rate is 10%.",
               "rate_id": "R00002"}),
    ];
    write(
        &root.join("rates").join("rates.jsonl"),
        &rates.iter().map(|r| format!("{r}\n")).collect::<String>(),
    );
    write(
        &root.join("rates").join("RATES.md"),
        "2 entries across 2 titles.\nPrivate Disciplinary Register\n",
    );
    Fixture {
        _dir: dir,
        root,
        build,
    }
}

fn stage(f: &Fixture, name: &str) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_fadden"))
        .arg(name)
        .env("FADDEN_MODULE_DIR", &f.build)
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).replace("\r\n", "\n");
    (
        out.status.code().unwrap(),
        text(&out.stdout),
        text(&out.stderr),
    )
}

fn publish(f: &Fixture) -> PathBuf {
    let (code, _, err) = stage(f, "dist");
    assert_eq!(code, 0, "{err}");
    f.dist()
}

fn verify(f: &Fixture) -> (i32, String) {
    let (code, out, _) = stage(f, "dist_verify");
    (code, out)
}

/// The PASS or FAIL word after a check's label.
fn status(output: &str, label: &str) -> String {
    let lines: Vec<&str> = output
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with(label))
        .collect();
    assert_eq!(lines.len(), 1, "{output}");
    lines[0][label.len()..]
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn distribution_rebuilds_counts_and_rates_markdown_from_filtered_rows() {
    let f = fixture();
    let output = publish(&f);
    let mut sources = read_json(&output.join("sources.json"));
    assert_eq!(sources["counts"]["titles"], 1);
    assert_eq!(sources["counts"]["jsonl_rows"], 1);
    assert_eq!(sources["counts"]["epub_bytes"], 0);
    assert_eq!(sources["titles_count"], 1);
    assert_eq!(sources["titles"][0]["epub"], Value::Null);
    assert_eq!(sources["titles"][0]["epub_included"], false);
    let index = std::fs::read_to_string(output.join("INDEX.md")).unwrap();
    assert!(index.contains(PUBLIC_NAME) && !index.contains(PRIVATE_NAME));
    let rates_md = std::fs::read_to_string(output.join("rates").join("RATES.md")).unwrap();
    let rates: Vec<Value> = std::fs::read_to_string(output.join("rates").join("rates.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        rates
            .iter()
            .map(|r| r["rate_id"].clone())
            .collect::<Vec<_>>(),
        [json!("R00001")]
    );
    assert!(rates_md.contains("1 entries across 1 titles."));
    assert!(rates_md.contains(PUBLIC_NAME) && !rates_md.contains(PRIVATE_NAME));
    let readme = std::fs::read_to_string(output.join("README.md")).unwrap();
    for absent in [
        "epub/<register_id>.epub",
        "titles name people",
        "disciplined agents",
    ] {
        assert!(!readme.contains(absent), "{absent}");
    }
    assert!(
        readme.contains("markdown/<register_id>/<register_id>.md") && readme.contains("REMOVED.md")
    );
    let policy = read_json(&f.build.join("pii_contact_allowlist.json"));
    let mut unique: Vec<(String, String)> = policy["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["kind"].as_str().unwrap().into(),
                e["sha256"].as_str().unwrap().into(),
            )
        })
        .collect();
    unique.sort();
    unique.dedup();
    let removed = std::fs::read_to_string(output.join("REMOVED.md")).unwrap();
    assert!(removed.contains(&format!(
        "{} unique organisational identifiers",
        unique.len()
    )));

    assert_eq!(verify(&f).0, 0);
    // Nested machine-readable counts that drift from the shipped files fail.
    sources["counts"]["jsonl_rows"] = json!(2);
    std::fs::write(output.join("sources.json"), sources.to_string()).unwrap();
    assert_eq!(verify(&f).0, 1);
    // A full-corpus RATES.md carrying a removed title fails too.
    sources["counts"]["jsonl_rows"] = json!(1);
    std::fs::write(output.join("sources.json"), sources.to_string()).unwrap();
    let md = output.join("rates").join("RATES.md");
    let text = std::fs::read_to_string(&md).unwrap();
    std::fs::write(&md, format!("{text}{PRIVATE_NAME}\n")).unwrap();
    assert_eq!(verify(&f).0, 1);
}

#[test]
fn the_verifier_fails_on_each_claim_it_reports_as_passing() {
    let f = fixture();
    let output = publish(&f);
    let (code, out) = verify(&f);
    assert_eq!(code, 0);
    for label in [
        "no row names private individuals",
        "no unapproved contact identifiers",
        "title files stay inside real link-free directories",
        "all distributed title files are validated UTF-8 text",
        "title file inventory matches declared outputs",
        "no title file names private individuals",
    ] {
        assert_eq!(status(&out, label), "PASS", "{label}");
    }
    let rows = output
        .join("markdown")
        .join(PUBLIC_ID)
        .join("sections.jsonl");
    let clean_rows = std::fs::read_to_string(&rows).unwrap();
    let row: Value = serde_json::from_str(clean_rows.trim()).unwrap();
    let markdown = output
        .join("markdown")
        .join(PUBLIC_ID)
        .join(format!("{PUBLIC_ID}.md"));
    let clean_markdown = std::fs::read_to_string(&markdown).unwrap();
    let sources_path = output.join("sources.json");
    let clean_sources = std::fs::read_to_string(&sources_path).unwrap();
    let with_text = |text: &str| {
        let mut r = row.clone();
        r["text"] = json!(text);
        format!("{r}\n")
    };
    let contact = "new-contact@example.test";
    let expect = |label: &str| {
        let (code, out) = verify(&f);
        assert_eq!(
            (code, status(&out, label)),
            (1, "FAIL".to_string()),
            "{label}\n{out}"
        );
        out
    };

    std::fs::write(&rows, with_text(ALL_CAPS_ROW)).unwrap();
    expect("no row names private individuals");
    std::fs::write(&rows, with_text(contact)).unwrap();
    assert!(!expect("no unapproved contact identifiers").contains(contact));
    // Broken by a zero-width space or an escaped NUL, or written backwards
    // under a right-to-left override, which shows it forwards.
    for hidden in [
        "new-con\u{200b}tact@example.test",
        "new-contact@exa\u{0}mple.test",
        "\u{202e}tset.elpmaxe@tcatnoc-wen\u{202c}",
    ] {
        std::fs::write(&rows, with_text(hidden)).unwrap();
        expect("no unapproved contact identifiers");
    }
    std::fs::write(&rows, "[]\n").unwrap();
    expect("every JSONL row parses");
    std::fs::write(&rows, b"\xff\xfe").unwrap();
    expect("all distributed title files are validated UTF-8 text");
    std::fs::write(&rows, &clean_rows).unwrap();

    std::fs::write(&markdown, format!("{clean_markdown}\n{contact}\n")).unwrap();
    assert!(!expect("no unapproved contact identifiers").contains(contact));
    std::fs::write(
        &markdown,
        format!("{clean_markdown}\n| Smith, John | 12345678 | s 30-15 |\n"),
    )
    .unwrap();
    let out = expect("no title file names private individuals");
    assert_eq!(status(&out, "no row names private individuals"), "PASS");
    assert!(!out.contains("Smith, John"));
    std::fs::write(&markdown, &clean_markdown).unwrap();
    std::fs::write(&rows, with_text("| Smith, John | 12345678 | s 30-15 |")).unwrap();
    expect("no row names private individuals");
    std::fs::write(&rows, &clean_rows).unwrap();

    let stray = output.join("markdown").join(PRIVATE_ID);
    std::fs::create_dir(&stray).unwrap();
    expect("no removed title present");
    std::fs::remove_dir(&stray).unwrap();

    let planted = output.join("markdown").join(PUBLIC_ID).join("figure.png");
    std::fs::write(&planted, b"\x89PNG\r\n\x1a\n").unwrap();
    let out = expect("no image files");
    assert_eq!(
        status(&out, "all distributed title files are validated UTF-8 text"),
        "FAIL"
    );
    assert_eq!(
        status(&out, "title file inventory matches declared outputs"),
        "FAIL"
    );
    std::fs::remove_file(&planted).unwrap();

    std::fs::write(&markdown, b"GIF89a\x00\x01").unwrap();
    expect("all distributed title files are validated UTF-8 text");
    std::fs::write(&markdown, &clean_markdown).unwrap();
    let hidden = output
        .join("markdown")
        .join(PUBLIC_ID)
        .join(".operator-notes");
    std::fs::write(&hidden, "scratch\n").unwrap();
    expect("title file inventory matches declared outputs");
    std::fs::remove_file(&hidden).unwrap();

    let mut document: Value = serde_json::from_str(&clean_sources).unwrap();
    document["titles"][0]["markdown"] = json!("../../outside.md");
    std::fs::write(&sources_path, document.to_string()).unwrap();
    expect("title file inventory matches declared outputs");
    let mut document: Value = serde_json::from_str(&clean_sources).unwrap();
    document["counts"]["acts"] = json!(9);
    document["counts"]["instruments"] = json!(9);
    std::fs::write(&sources_path, document.to_string()).unwrap();
    expect("sources count: acts and instruments");
    std::fs::write(&sources_path, &clean_sources).unwrap();

    let readme = output.join("README.md");
    let clean_readme = std::fs::read_to_string(&readme).unwrap();
    std::fs::write(
        &readme,
        format!("{clean_readme}\n- `epub/<register_id>.epub` - as served\n"),
    )
    .unwrap();
    expect("README does not promise EPUB files");
    let drifted = clean_readme.replace(
        "1 Acts and 0 legislative and notifiable",
        "9 Acts and 9 legislative and notifiable",
    );
    assert_ne!(drifted, clean_readme);
    std::fs::write(&readme, drifted).unwrap();
    expect("README headline matches generated counts");
    std::fs::write(&readme, &clean_readme).unwrap();
    assert_eq!(verify(&f).0, 0);
}

#[test]
fn a_stray_entry_under_markdown_is_reported_not_raised() {
    let f = fixture();
    let output = publish(&f);
    let (code, out) = verify(&f);
    assert_eq!(
        (code, status(&out, "no directory beyond what is listed")),
        (0, "PASS".into())
    );
    let markdown = output.join("markdown");
    std::fs::write(markdown.join(".DS_Store"), "metadata\n").unwrap();
    std::fs::write(markdown.join("F2026N00001"), "not a title directory\n").unwrap();
    std::fs::write(markdown.join("notes.md"), "scratch\n").unwrap();
    std::fs::create_dir(markdown.join("draft-backup")).unwrap();
    std::fs::write(
        markdown.join("draft-backup").join("sections.jsonl"),
        "{\"register_id\": \"draft-backup\", \"text\": \"x\"}\n",
    )
    .unwrap();
    let (code, out) = verify(&f);
    assert_eq!(
        (code, status(&out, "no directory beyond what is listed")),
        (1, "FAIL".into())
    );
    for entry in [
        ".DS_Store [file]",
        "F2026N00001 [file]",
        "notes.md [file]",
        "draft-backup [directory]",
    ] {
        assert!(out.contains(entry), "{entry}\n{out}");
    }
    assert_eq!(status(&out, "no row names private individuals"), "PASS");
}

#[cfg(windows)]
#[test]
fn a_top_level_junction_is_a_named_failure() {
    let f = fixture();
    let output = publish(&f);
    let outside = f.root.join("outside-title");
    std::fs::create_dir(&outside).unwrap();
    let junction = output.join("markdown").join("F2026N00002");
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(&outside)
        .output()
        .unwrap();
    assert!(made.status.success());
    let (code, out) = verify(&f);
    assert_eq!(
        (code, status(&out, "no directory beyond what is listed")),
        (1, "FAIL".into())
    );
    assert!(out.contains("F2026N00002 [junction]"), "{out}");
}

/// Make a symbolic link to a directory (`dir`) or file, or return false where
/// this Windows account lacks the privilege, so the test is skipped.
fn symlink(target: &Path, link: &Path, dir: bool) -> bool {
    #[cfg(unix)]
    let made = {
        let _ = dir;
        std::os::unix::fs::symlink(target, link)
    };
    #[cfg(windows)]
    let made = if dir {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    };
    match made {
        Ok(()) => true,
        // ERROR_PRIVILEGE_NOT_HELD: any other failure is a broken test.
        Err(error) if cfg!(windows) && error.raw_os_error() == Some(1314) => {
            eprintln!("skipped: symbolic links are unavailable to this account ({error})");
            false
        }
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn a_top_level_symlink_is_a_named_failure() {
    let f = fixture();
    let output = publish(&f);
    let outside = f.root.join("outside-title");
    std::fs::create_dir(&outside).unwrap();
    if !symlink(&outside, &output.join("markdown").join("F2026N00001"), true) {
        return;
    }
    let (code, out) = verify(&f);
    assert_eq!(
        (code, status(&out, "no directory beyond what is listed")),
        (1, "FAIL".into())
    );
    assert!(out.contains("F2026N00001 [symlink]"), "{out}");
}

#[test]
fn the_exit_status_has_three_bands() {
    let f = fixture();
    let output = publish(&f);
    let (code, out) = verify(&f);
    assert_eq!(code, 0);
    assert!(out.contains("all checks passed"));
    std::fs::remove_dir_all(output.join("markdown").join(PUBLIC_ID)).unwrap();
    let (code, out) = verify(&f);
    assert_eq!(code, 1);
    assert!(out.contains("FAILED") && !out.contains("VERIFIER ERROR"));
    for broken in ["missing", "malformed"] {
        let f = fixture();
        let output = publish(&f);
        if broken == "missing" {
            std::fs::remove_file(output.join("sources.json")).unwrap();
        } else {
            std::fs::write(output.join("sources.json"), "{not json").unwrap();
        }
        let (code, out, err) = stage(&f, "dist_verify");
        assert_eq!(code, 2, "{broken}");
        assert!(out.contains("VERIFIER ERROR") && out.contains("unverified, not clean"));
        assert!(!err.is_empty());
    }
}

#[test]
fn published_rows_blank_lines_and_malformed_rows_are_counted() {
    let f = fixture();
    let sections = f
        .root
        .join("markdown")
        .join(PUBLIC_ID)
        .join("sections.jsonl");
    let row: Value =
        serde_json::from_str(std::fs::read_to_string(&sections).unwrap().trim()).unwrap();
    let mut unnumbered = row.clone();
    unnumbered["section"] = Value::Null;
    unnumbered["kind"] = Value::Null;
    unnumbered["text"] = json!("Unnumbered words.");
    std::fs::write(&sections, format!("\n{row}\n\n{unnumbered}\n")).unwrap();
    let rates = f.root.join("rates").join("rates.jsonl");
    let text = std::fs::read_to_string(&rates).unwrap();
    std::fs::write(&rates, format!("\n{text}\n")).unwrap();
    let sources_path = f.root.join("sources.json");
    let mut sources = read_json(&sources_path);
    sources["titles"][0]["jsonl_rows"] = json!(2);
    std::fs::write(&sources_path, sources.to_string()).unwrap();
    let output = publish(&f);
    assert_eq!(
        read_json(&output.join("sources.json"))["counts"]["jsonl_rows"],
        2
    );
    assert_eq!(verify(&f).0, 0);

    let published = output
        .join("markdown")
        .join(PUBLIC_ID)
        .join("sections.jsonl");
    let cases = [
        (
            "every JSONL row parses",
            vec![
                {
                    let mut r = row.clone();
                    r["text"] = json!(["not", "text"]);
                    r
                },
                {
                    let mut r = row.clone();
                    r["kind"] = json!(7);
                    r
                },
            ],
        ),
        (
            "each JSONL row matches its title directory",
            vec![{
                let mut r = row.clone();
                r["register_id"] = json!(PRIVATE_ID);
                r
            }],
        ),
    ];
    for (label, rows) in cases {
        std::fs::write(
            &published,
            rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
        )
        .unwrap();
        let (code, out) = verify(&f);
        assert_eq!((code, status(&out, label)), (1, "FAIL".into()), "{label}");
    }
    std::fs::write(&published, format!("{row}\n")).unwrap();
    let published_rates = output.join("rates").join("rates.jsonl");
    let text = std::fs::read_to_string(&published_rates).unwrap();
    std::fs::write(&published_rates, format!("\n{text}[]\n")).unwrap();
    let (code, out) = verify(&f);
    assert_eq!(
        (code, status(&out, "every rates JSONL row parses")),
        (1, "FAIL".into())
    );
}

#[test]
fn the_contact_gate_names_eight_and_refuses_missing_files() {
    let f = fixture();
    let titles = [pyjson_value(&json!({"register_id": PUBLIC_ID}))];
    let root = f.root.to_string_lossy().to_string();
    let contacts: Vec<String> = (0..9).map(|n| format!("person{n}@example.test")).collect();
    std::fs::write(
        f.root
            .join("markdown")
            .join(PUBLIC_ID)
            .join(format!("{PUBLIC_ID}.md")),
        contacts.join(" "),
    )
    .unwrap();
    let title = pyjson_value(
        &json!({"register_id": PUBLIC_ID, "markdown": format!("markdown/{PUBLIC_ID}/{PUBLIC_ID}.md"),
                                     "sections_jsonl": format!("markdown/{PUBLIC_ID}/sections.jsonl"), "endnotes": false}),
    );
    let error = dist::reject_unapproved_contacts(&root, std::slice::from_ref(&title), &[])
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("unapproved contact identifiers: 9 ("),
        "{error}"
    );
    assert_eq!(error.matches("C2004A00001:email:").count(), 8);
    std::fs::remove_file(
        f.root
            .join("markdown")
            .join(PUBLIC_ID)
            .join("sections.jsonl"),
    )
    .unwrap();
    let error = dist::reject_unapproved_contacts(&root, &titles, &[])
        .unwrap_err()
        .to_string();
    assert_eq!(error, "listed title C2004A00001 has no sections.jsonl");
    std::fs::remove_dir_all(f.root.join("markdown").join(PUBLIC_ID)).unwrap();
    let error = dist::reject_unapproved_contacts(&root, &titles, &[])
        .unwrap_err()
        .to_string();
    assert_eq!(error, "listed title C2004A00001 has no markdown directory");
}

// ----------------------------------------------------------- paths

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn unusable_targets_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let a_file = dir.path().join("file");
    std::fs::write(&a_file, "").unwrap();
    let root = if cfg!(windows) {
        "C:\\".to_string()
    } else {
        "/".to_string()
    };
    for (target, message) in [
        (root, "must be a named child directory"),
        (
            s(&dir.path().join("missing").join("dist")),
            "parent does not exist",
        ),
        (s(&a_file), "must be a directory"),
    ] {
        let error = dist::validated_distribution_target(&target)
            .unwrap_err()
            .to_string();
        assert!(error.contains(message), "{error}");
    }
    let target = s(&dir.path().join("dist"));
    let error =
        dist::validated_managed_sibling(&target, &s(&dir.path().join(".dist.cache-x")), "cache")
            .unwrap_err();
    assert_eq!(error.to_string(), "unknown managed distribution path kind");
}

#[test]
fn a_linked_target_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("real")).unwrap();
    if !symlink(&dir.path().join("real"), &dir.path().join("dist"), true) {
        return;
    }
    let error = dist::validated_distribution_target(&s(&dir.path().join("dist")))
        .unwrap_err()
        .to_string();
    assert!(error.contains("must not be a link or reparse point"));
}

#[test]
fn sibling_allocation_gives_up_after_one_hundred_collisions() {
    let dir = tempfile::tempdir().unwrap();
    let fixed = format!("{:032x}", 7);
    std::fs::create_dir(dir.path().join(format!(".dist.stage-{fixed}"))).unwrap();
    let mut calls = 0;
    let error = dist::new_managed_sibling(&s(&dir.path().join("dist")), "stage", || {
        calls += 1;
        fixed.clone()
    })
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "could not allocate a unique distribution stage path"
    );
    assert_eq!(calls, 100);
}

#[test]
fn a_managed_path_that_is_a_file_is_not_removed() {
    let dir = tempfile::tempdir().unwrap();
    let stage = dir.path().join(format!(".dist.stage-{}", "0".repeat(32)));
    std::fs::write(&stage, "not a directory").unwrap();
    let error =
        dist::remove_managed_tree(&s(&dir.path().join("dist")), &s(&stage), "stage").unwrap_err();
    assert_eq!(
        error.to_string(),
        "refusing to remove a non-directory managed path"
    );
    assert!(stage.is_file());
}

struct Promotion {
    dir: tempfile::TempDir,
}

impl Promotion {
    fn target(&self) -> PathBuf {
        self.dir.path().join("dist")
    }
    fn stage(&self) -> PathBuf {
        self.dir
            .path()
            .join(format!(".dist.stage-{}", "1".repeat(32)))
    }
    fn promote(&self) -> Result<(), String> {
        dist::promote_distribution(&s(&self.stage()), &s(&self.target())).map_err(|e| e.to_string())
    }
}

fn promotion() -> Promotion {
    Promotion {
        dir: tempfile::tempdir().unwrap(),
    }
}

fn denied(path: &str) -> OsError {
    OsError::new(
        &std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        Some(path),
        tax_radar_au::pyos::Style::Native,
    )
}

#[test]
fn promotion_refuses_a_stage_that_is_not_a_directory() {
    let p = promotion();
    std::fs::write(p.stage(), "").unwrap();
    assert_eq!(
        p.promote().unwrap_err(),
        "distribution stage must be a real directory"
    );
}

#[test]
fn a_first_publication_failure_leaves_nothing_to_restore() {
    let p = promotion();
    std::fs::create_dir(p.stage()).unwrap();
    dist::set_rename_hook(|src, _| Some(denied(src)));
    assert!(p.promote().is_err());
    dist::set_rename_hook(|_, _| None);
    assert!(!p.target().exists());
    assert!(p.stage().is_dir());
}

fn fail_second_rename(p: &Promotion, before_raising: impl Fn(&Path) + 'static) -> String {
    std::fs::create_dir(p.stage()).unwrap();
    std::fs::create_dir(p.target()).unwrap();
    std::fs::write(p.target().join("old.txt"), "old").unwrap();
    let mut first: Option<PathBuf> = None;
    dist::set_rename_hook(move |src, dst| match &first {
        None => {
            first = Some(PathBuf::from(dst));
            None
        }
        Some(backup) => {
            before_raising(backup);
            Some(denied(src))
        }
    });
    let message = p.promote().unwrap_err();
    dist::set_rename_hook(|_, _| None);
    message
}

#[test]
fn an_empty_directory_that_appears_at_the_target_is_not_replaced() {
    let p = promotion();
    std::fs::create_dir(p.stage()).unwrap();
    std::fs::write(p.stage().join("new.txt"), "new").unwrap();
    dist::set_rename_hook(|_, dst| {
        std::fs::create_dir(dst).unwrap();
        None
    });
    let outcome = p.promote();
    dist::set_rename_hook(|_, _| None);
    assert!(outcome.is_err());
    assert_eq!(std::fs::read_dir(p.target()).unwrap().count(), 0);
    assert!(p.stage().join("new.txt").is_file());
}

#[test]
fn a_target_that_reappears_is_not_rolled_back_over() {
    let p = promotion();
    let target = p.target();
    let message = fail_second_rename(&p, move |_| std::fs::create_dir(&target).unwrap());
    assert!(
        message.contains("automatic rollback is unsafe"),
        "{message}"
    );
}

#[test]
fn a_backup_replaced_by_a_file_is_not_restored() {
    let p = promotion();
    let message = fail_second_rename(&p, |backup| {
        std::fs::remove_dir_all(backup).unwrap();
        std::fs::write(backup, "swapped").unwrap();
    });
    assert_eq!(message, "distribution backup is unsafe to restore");
    assert!(!p.target().exists());
}

#[test]
fn a_successful_promotion_replaces_the_old_tree_and_removes_the_backup() {
    let p = promotion();
    std::fs::create_dir(p.stage()).unwrap();
    std::fs::write(p.stage().join("new.txt"), "new").unwrap();
    std::fs::create_dir(p.target()).unwrap();
    std::fs::write(p.target().join("old.txt"), "old").unwrap();
    p.promote().unwrap();
    assert!(p.target().join("new.txt").is_file() && !p.target().join("old.txt").exists());
    let names: Vec<String> = std::fs::read_dir(p.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["dist"]);
}

#[test]
fn nested_directories_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("inner")).unwrap();
    std::fs::write(dir.path().join("inner").join("file.md"), "x").unwrap();
    let (files, directories) = dist_verify::title_tree(&s(dir.path())).unwrap();
    assert_eq!(directories, ["inner"]);
    assert_eq!(
        files
            .iter()
            .map(|f| Path::new(f)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned())
            .collect::<Vec<_>>(),
        ["file.md"]
    );
    assert_eq!(
        dist_verify::entry_kind(&s(&dir.path().join("absent"))),
        "unreadable"
    );
}

#[cfg(unix)]
#[test]
fn both_tree_walkers_refuse_a_named_pipe() {
    let dir = tempfile::tempdir().unwrap();
    let title = dir.path().join("title");
    std::fs::create_dir(&title).unwrap();
    let pipe = std::ffi::CString::new(s(&title.join("pipe"))).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    let error = dist_verify::title_tree(&s(&title)).unwrap_err();
    assert_eq!(
        (error.class(), error.to_string().as_str()),
        ("ValueError", "title tree contains a non-regular file")
    );
    let error = dist::title_tree(&s(&title)).unwrap_err();
    assert_eq!(
        (error.class(), error.to_string().as_str()),
        ("RuntimeError", "title tree contains a non-regular file")
    );
    assert_eq!(dist_verify::entry_kind(&s(&title.join("pipe"))), "other");
}

// --------------------------------------------------------- rendering

fn points(text: &[u32]) -> String {
    text.iter().map(|&cp| char::from_u32(cp).unwrap()).collect()
}

#[test]
fn long_rate_sections_are_truncated_with_a_count() {
    let mut records: Vec<Value> = (0..41)
        .map(|n| json!({"register_id": PUBLIC_ID, "act": "Act", "collection": "LegislativeInstrument", "section": n.to_string(),
                        "heading": "Table", "topic": "income tax rates", "kind": "table", "content": "| a |"}))
        .collect();
    records.extend((0..121).map(|_| json!({"register_id": PUBLIC_ID, "act": "Act", "collection": "Act", "section": null,
                                            "topic": "income tax rates", "kind": "rate", "amounts": ["1%"], "content": "One per cent."})));
    let records: Vec<_> = records.iter().map(pyjson_value).collect();
    let md = points(&dist::render_rates_markdown(&records).unwrap());
    for needle in [
        "### Rate tables",
        "**Act** _(instrument)_ s 0 \u{2014} Table",
        "_1 further tables in rates.jsonl._",
        "_1 further provisions in rates.jsonl._",
    ] {
        assert!(md.contains(needle), "{needle}");
    }
    let one = [pyjson_value(
        &json!({"register_id": PUBLIC_ID, "act": "Act", "collection": "Act", "section": "1",
                                     "heading": "Table", "topic": "medicare levy", "kind": "table", "content": "| a |"}),
    )];
    let md = points(&dist::render_rates_markdown(&one).unwrap());
    assert!(md.contains("**Act** s 1 \u{2014} Table"));
    assert!(!md.contains("further") && !md.contains("### Provisions carrying a number"));
}

#[test]
fn readme_count_phrases_are_rewritten_and_malformed_ones_kept() {
    let text = "x Acts and 2 legislative and notifiable. 1 Acts and 2 legislative and notifiable";
    assert_eq!(
        dist::replace_readme_collection_counts(text, 5, 6),
        "x Acts and 2 legislative and notifiable. 5 Acts and 6 legislative and notifiable"
    );
}

const SAMPLE: &str = "Intro paragraph.\n\n\
    **Table-shaped instruments are split on their tables.** 14 titles carry\n\
    `granularity: table_block`: no headings anywhere, just a run of tables. The Tax\n\
    Practitioners Board publishes its terminations this way, and Excise By-law No.\n\
    127 prescribes petroleum fields one table per basin.\n\n\
    Following paragraph.\n";

#[test]
fn the_table_block_paragraph_is_replaced_with_the_subset_figure() {
    let result = dist::replace_readme_table_block_paragraph(SAMPLE, 2);
    assert!(result.contains("2 titles carry") && !result.contains("14 titles carry"));
    assert!(
        !result.contains("Excise By-law No.")
            && !result.contains("publishes its terminations this way")
    );
    assert!(
        result.starts_with("Intro paragraph.\n\n") && result.ends_with("Following paragraph.\n")
    );
    assert_eq!(result.matches(dist::TABLE_BLOCK_LEAD).count(), 1);
    assert_eq!(
        dist::replace_readme_table_block_paragraph("No such paragraph here.\n", 2),
        "No such paragraph here.\n"
    );
    let hostile = dist::TABLE_BLOCK_LEAD.repeat(20_000);
    assert!(dist::replace_readme_table_block_paragraph(&hostile, 2).contains("2 titles"));
    // finalize writes the paragraph dist rewrites; a reworded lead would stop the rewrite.
    let finalize = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("fadden")
            .join("finalize.rs"),
    )
    .unwrap();
    assert!(finalize.contains(dist::TABLE_BLOCK_LEAD));
}

// ------------------------------------------------- publication safety

/// The stage and backup siblings `dist` may leave beside the target.
fn managed_paths(f: &Fixture) -> Vec<String> {
    std::fs::read_dir(&f.root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(".dist.stage-") || n.starts_with(".dist.backup-"))
        .collect()
}

fn with_existing_dist(f: &Fixture) -> PathBuf {
    std::fs::create_dir(f.dist()).unwrap();
    let marker = f.dist().join("last-publishable-build.txt");
    std::fs::write(&marker, "keep me").unwrap();
    marker
}

fn refused(f: &Fixture, needle: &str) -> String {
    let (code, _, err) = stage(f, "dist");
    assert_eq!(code, 1, "{err}");
    assert!(err.contains(needle), "{err:?} lacks {needle:?}");
    err
}

/// `refused`, over an existing distribution the refusal leaves as it was.
fn refused_keeping_dist(f: &Fixture, needle: &str) {
    let marker = with_existing_dist(f);
    refused(f, needle);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(f).is_empty());
}

fn empty_policy(f: &Fixture) {
    std::fs::write(
        f.build.join("pii_contact_allowlist.json"),
        r#"{"schema_version": 1, "entries": []}"#,
    )
    .unwrap();
}

fn declare_endnotes(f: &Fixture) {
    let path = f.root.join("sources.json");
    let mut sources = read_json(&path);
    for title in sources["titles"].as_array_mut().unwrap() {
        if title["register_id"] == PUBLIC_ID {
            title["endnotes"] = json!(format!("markdown/{PUBLIC_ID}/endnotes.md"));
        }
    }
    std::fs::write(&path, sources.to_string()).unwrap();
}

#[test]
fn preflight_findings_preserve_the_existing_distribution() {
    let contact = "markdown-only-contact@example.test";
    let pair = "| Smith, John | 12345678 | s 30-15 |";
    for file in [
        format!("{PUBLIC_ID}.md"),
        "endnotes.md".into(),
        "sections.jsonl".into(),
    ] {
        for (planted, needle, secret) in [
            (contact, "unapproved contact identifiers", contact),
            (pair, "private-person registration pairs", "Smith, John"),
        ] {
            let f = fixture();
            empty_policy(&f);
            let marker = with_existing_dist(&f);
            let path = f.root.join("markdown").join(PUBLIC_ID).join(&file);
            if file == "sections.jsonl" {
                let row = json!({"register_id": PUBLIC_ID, "text": planted});
                std::fs::write(&path, format!("{row}\n")).unwrap();
            } else {
                std::fs::write(&path, format!("{planted}\n")).unwrap();
            }
            if file == "endnotes.md" {
                declare_endnotes(&f);
            }
            let err = refused(&f, needle);
            assert!(!err.contains(secret), "{err}");
            assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
            assert!(managed_paths(&f).is_empty());
        }
    }
}

#[test]
fn binary_files_and_title_dotfiles_preserve_the_existing_distribution() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let markdown = f
        .root
        .join("markdown")
        .join(PUBLIC_ID)
        .join(format!("{PUBLIC_ID}.md"));
    std::fs::write(markdown, b"GIF89a\x00\x01").unwrap();
    refused(
        &f,
        "RuntimeError: listed title C2004A00001 contains an unreadable or non-text file",
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");

    let f = fixture();
    let marker = with_existing_dist(&f);
    std::fs::write(
        f.root
            .join("markdown")
            .join(PUBLIC_ID)
            .join(".operator-notes"),
        "scratch\n",
    )
    .unwrap();
    refused(&f, "unexpected file inventory");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_mid_build_failure_preserves_the_prior_distribution() {
    // The Python test made copytree raise; a corpus missing its licence notice
    // fails the build after the titles are copied into the stage.
    let f = fixture();
    let marker = with_existing_dist(&f);
    std::fs::remove_file(f.root.join("LICENCE-NOTICE.md")).unwrap();
    refused(&f, "FileNotFoundError: [Errno 2]");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_failed_staging_validation_preserves_the_prior_distribution() {
    // A README without the headline phrases builds but fails verification.
    let f = fixture();
    let marker = with_existing_dist(&f);
    std::fs::write(f.root.join("README.md"), "No headline here.\n").unwrap();
    refused(
        &f,
        "RuntimeError: staged distribution failed validation: README states the real title count",
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

fn publish_in_process(f: &Fixture) -> Result<(), String> {
    let mut state = tax_radar_au::fadden::Run::default();
    dist::publish(&f.build.to_string_lossy(), &mut state).map_err(|e| format!("{}: {e}", e.class()))
}

#[test]
fn a_first_promotion_rename_failure_leaves_the_old_dist_untouched() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = calls.clone();
    dist::set_rename_hook(move |src, _| {
        counter.set(counter.get() + 1);
        Some(denied(src))
    });
    let error = publish_in_process(&f).unwrap_err();
    dist::set_rename_hook(|_, _| None);
    assert!(error.to_lowercase().contains("permission"), "{error}");
    assert_eq!(calls.get(), 1);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_second_promotion_rename_failure_rolls_back_the_old_dist() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = calls.clone();
    dist::set_rename_hook(move |src, _| {
        counter.set(counter.get() + 1);
        (counter.get() == 2).then(|| denied(src))
    });
    let error = publish_in_process(&f).unwrap_err();
    dist::set_rename_hook(|_, _| None);
    assert!(error.to_lowercase().contains("permission"), "{error}");
    assert_eq!(calls.get(), 3);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_successful_promotion_removes_stage_and_backup() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    publish(&f);
    assert!(!marker.exists());
    assert!(
        f.dist()
            .join("markdown")
            .join(PUBLIC_ID)
            .join("sections.jsonl")
            .is_file()
    );
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn managed_cleanup_refuses_a_path_outside_the_dist_siblings() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("corpus").join("dist");
    std::fs::create_dir(target.parent().unwrap()).unwrap();
    let unrelated = dir.path().join(".dist.stage-unrelated");
    std::fs::create_dir(&unrelated).unwrap();
    let error = dist::remove_managed_tree(&s(&target), &s(&unrelated), "stage").unwrap_err();
    assert!(error.to_string().contains("validated sibling"));
    assert!(unrelated.is_dir());
}

#[test]
fn accounting_standards_under_restrictive_notices_are_dropped_and_listed() {
    let f = fixture();
    let (standard, name) = ("F2015L01601", "AASB 112 - Income Taxes - August 2015");
    let folder = f.root.join("markdown").join(standard);
    let row = json!({"register_id": standard, "act": name, "collection": "LegislativeInstrument",
                     "section": "1", "heading": "Tax rate", "kind": "section", "text": "The tax rate is 30%."});
    write(&folder.join("sections.jsonl"), &format!("{row}\n"));
    write(&folder.join(format!("{standard}.md")), "# AASB 112\n");
    let path = f.root.join("sources.json");
    let mut sources = read_json(&path);
    let mut title = sources["titles"][0].clone();
    title["register_id"] = json!(standard);
    title["name"] = json!(name);
    title["collection"] = json!("LegislativeInstrument");
    title["markdown"] = json!(format!("markdown/{standard}/{standard}.md"));
    title["sections_jsonl"] = json!(format!("markdown/{standard}/sections.jsonl"));
    sources["titles"].as_array_mut().unwrap().push(title);
    std::fs::write(&path, sources.to_string()).unwrap();
    let readme = f.root.join("README.md");
    let text = std::fs::read_to_string(&readme)
        .unwrap()
        .replace("2 in-force principal titles", "3 in-force principal titles");
    std::fs::write(&readme, text).unwrap();
    let output = publish(&f);
    assert!(!output.join("markdown").join(standard).exists());
    let shipped = read_json(&output.join("sources.json"));
    let expected = json!({"register_id": standard, "name": name, "reason": "restrictive copyright notice; see REMOVED.md"});
    assert!(
        shipped["excluded_titles"]
            .as_array()
            .unwrap()
            .contains(&expected)
    );
    let removed = std::fs::read_to_string(output.join("REMOVED.md")).unwrap();
    assert!(removed.contains("## 1 accounting standards under restrictive copyright notices"));
    assert!(removed.contains(&format!(
        "[{standard}](https://www.legislation.gov.au/{standard}/latest/text)"
    )));
    // The verifier keys on the standard itself, whatever sources.json says.
    let copy = output.join("markdown").join(standard);
    std::fs::create_dir(&copy).unwrap();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), copy.join(entry.file_name())).unwrap();
    }
    let (code, out) = verify(&f);
    assert_eq!(
        (
            code,
            status(&out, "no title under a restrictive copyright notice")
        ),
        (1, "FAIL".into())
    );
}

#[test]
fn readme_count_replacement_is_precise_and_linear() {
    let text = "1 Acts and 2 legislative and notifiable instruments. 3 Acts and 4 legislative and notifiable instruments.";
    assert_eq!(
        dist::replace_readme_collection_counts(text, 5, 6),
        "5 Acts and 6 legislative and notifiable instruments. 5 Acts and 6 legislative and notifiable instruments."
    );
    let digits = "9".repeat(200_000);
    let long = format!("{digits} Acts and {digits} legislative and notifiable");
    assert_eq!(
        dist::replace_readme_collection_counts(&long, 5, 6),
        "5 Acts and 6 legislative and notifiable"
    );
}

#[test]
fn links_inside_titles_are_refused() {
    // Before copying: a nested link in the source stops the build.
    let f = fixture();
    let outside = f.root.join("outside.txt");
    std::fs::write(&outside, "must not be copied").unwrap();
    let link = f
        .root
        .join("markdown")
        .join(PUBLIC_ID)
        .join("unexpected-link");
    if !symlink(&outside, &link, false) {
        return;
    }
    refused(
        &f,
        "ValueError: corpus tree contains a symbolic link, junction or reparse point",
    );

    // After publication: the verifier names the title as unsafe.
    let f = fixture();
    let output = publish(&f);
    let rows = output
        .join("markdown")
        .join(PUBLIC_ID)
        .join("sections.jsonl");
    let real = f.root.join("real-rows.jsonl");
    std::fs::rename(&rows, &real).unwrap();
    assert!(symlink(&real, &rows, false));
    let (code, out) = verify(&f);
    assert_eq!(
        (
            code,
            status(&out, "title files stay inside real link-free directories")
        ),
        (1, "FAIL".into())
    );
    assert!(out.contains(PUBLIC_ID));
}

// ------------------------------------------- final-review regressions

/// Access denied as the operating system reports it (EACCES, ERROR_ACCESS_DENIED).
fn io_error() -> std::io::Error {
    std::io::Error::from_raw_os_error(if cfg!(windows) { 5 } else { 13 })
}

fn access_denied(path: &str) -> OsError {
    OsError::new(&io_error(), Some(path), tax_radar_au::pyos::Style::Native)
}

fn policy(f: &Fixture) -> String {
    s(&f.build.join("pii_contact_allowlist.json"))
}

#[test]
fn an_error_part_way_through_the_markdown_listing_is_a_verifier_error() {
    let f = fixture();
    let output = publish(&f);
    // dist/markdown holds one title: fail before it, and after it is listed.
    for at in [0, 1] {
        tax_radar_au::pyos::set_listing_hook(move |path, index| {
            (path.ends_with("markdown") && index == at).then(io_error)
        });
        let mut run = tax_radar_au::fadden::Run::default();
        let result = dist_verify::verify_distribution(&s(&output), &policy(&f), &mut run);
        tax_radar_au::pyos::set_listing_hook(|_, _| None);
        let error = result
            .err()
            .unwrap_or_else(|| panic!("index {at} verified"));
        assert_eq!(error.class(), "PermissionError", "{error}");
        assert!(!String::from_utf8_lossy(&run.stdout).contains("all checks passed"));
    }
}

#[test]
fn a_staged_listing_error_stops_publication() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    tax_radar_au::pyos::set_listing_hook(|path, index| {
        (path.contains(".dist.stage-") && path.ends_with("markdown") && index == 1).then(io_error)
    });
    let error = publish_in_process(&f).unwrap_err();
    tax_radar_au::pyos::set_listing_hook(|_, _| None);
    assert!(error.starts_with("PermissionError"), "{error}");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn walk_drops_a_directory_whose_listing_fails() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "a").unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub").join("b.txt"), "b").unwrap();
    tax_radar_au::pyos::set_listing_hook(|path, index| {
        (path.ends_with("sub") && index == 1).then(io_error)
    });
    let steps: Vec<_> = tax_radar_au::pyos::walk(&s(dir.path()), |_| {})
        .collect::<Result<_, _>>()
        .unwrap();
    tax_radar_au::pyos::set_listing_hook(|_, _| None);
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].dirs, ["sub"]);
    assert_eq!(steps[0].files, ["a.txt"]);
}

#[test]
fn a_title_listed_twice_is_refused_as_python_copytree_refuses_it() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let path = f.root.join("sources.json");
    let mut sources = read_json(&path);
    let first = sources["titles"][0].clone();
    sources["titles"] = json!([first, first]);
    std::fs::write(&path, sources.to_string()).unwrap();
    let err = refused(&f, "FileExistsError: ");
    let expected = if cfg!(windows) {
        "[WinError 183] Cannot create a file when that file already exists: "
    } else {
        "[Errno 17] File exists: "
    };
    assert!(err.contains(expected), "{err}");
    assert!(err.trim_end().ends_with(&format!("{PUBLIC_ID}'")), "{err}");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

/// Whether `path` is a managed stage or backup directory itself, not a path
/// inside one: every link gate probes, but these guards probe only the root.
fn is_managed(path: &str, kind: &str) -> bool {
    Path::new(path)
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(&format!(".dist.{kind}-")))
}

#[test]
fn a_failed_stage_probe_stops_promotion() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let renames = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = renames.clone();
    dist::set_rename_hook(move |_, _| {
        counter.set(counter.get() + 1);
        None
    });
    let mut failed = false;
    dist::set_probe_hook(move |path| {
        if is_managed(path, "stage") && !failed {
            failed = true;
            return Some(access_denied(path));
        }
        None
    });
    let error = publish_in_process(&f).unwrap_err();
    dist::set_probe_hook(|_| None);
    dist::set_rename_hook(|_, _| None);
    assert!(error.starts_with("PermissionError"), "{error}");
    assert_eq!(renames.get(), 0);
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_failed_backup_probe_stops_restoration() {
    let f = fixture();
    with_existing_dist(&f);
    let renames = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = renames.clone();
    dist::set_rename_hook(move |src, _| {
        counter.set(counter.get() + 1);
        (counter.get() == 2).then(|| access_denied(src))
    });
    dist::set_probe_hook(|path| is_managed(path, "backup").then(|| access_denied(path)));
    let error = publish_in_process(&f).unwrap_err();
    dist::set_probe_hook(|_| None);
    dist::set_rename_hook(|_, _| None);
    assert!(error.starts_with("PermissionError"), "{error}");
    assert!(error.contains(".dist.backup-"), "{error}");
    // Not restored: the old tree stays in its backup, and dist is absent.
    assert_eq!(renames.get(), 2);
    assert!(!f.dist().exists());
    let left = managed_paths(&f);
    assert_eq!(left.len(), 1);
    assert!(left[0].starts_with(".dist.backup-"));
    let kept = f.root.join(&left[0]).join("last-publishable-build.txt");
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "keep me");
}

#[test]
fn a_parent_resolving_elsewhere_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("dist");
    let candidate = dir.path().join(format!(".dist.stage-{}", "0".repeat(32)));
    let elsewhere = s(&dir.path().join("elsewhere"));
    let mut moved = false;
    // The first lookup sees the parent moved; the second sees the original.
    dist::set_realpath_hook(move |_| {
        if moved {
            return None;
        }
        moved = true;
        Some(elsewhere.clone())
    });
    let error = dist::validated_managed_sibling(&s(&target), &s(&candidate), "stage").unwrap_err();
    dist::set_realpath_hook(|_| None);
    assert_eq!(
        (error.class(), error.to_string().as_str()),
        (
            "ValueError",
            "managed distribution path resolves outside its parent"
        )
    );
}

/// A change to the public title's source directory.
type Change = fn(&Path);

/// Each copied-file gate, reached by changing the source after the source
/// gate passed.
#[test]
fn the_copy_step_rechecks_what_the_source_gate_saw() {
    let cases: [(&str, Change); 4] = [
        (
            "RuntimeError: listed title C2004A00001 has no sections.jsonl",
            |t| {
                std::fs::remove_file(t.join("sections.jsonl")).unwrap();
            },
        ),
        (
            "RuntimeError: listed title C2004A00001 has no markdown directory",
            |t| {
                std::fs::remove_dir_all(t).unwrap();
            },
        ),
        (
            "RuntimeError: copied title contains private-person registration details: C2004A00001",
            |t| {
                let md = t.join(format!("{PUBLIC_ID}.md"));
                let text = std::fs::read_to_string(&md).unwrap();
                std::fs::write(&md, format!("{text}{ALL_CAPS_ROW}\n")).unwrap();
            },
        ),
        (
            "RuntimeError: copied title contains an unapproved contact identifier: C2004A00001:email:",
            |t| {
                let md = t.join(format!("{PUBLIC_ID}.md"));
                let text = std::fs::read_to_string(&md).unwrap();
                std::fs::write(&md, format!("{text}Write to fresh-contact@example.test.\n"))
                    .unwrap();
            },
        ),
    ];
    for (needle, change) in cases {
        let f = fixture();
        let marker = with_existing_dist(&f);
        let directory = f.root.join("markdown").join(PUBLIC_ID);
        dist::set_preflight_hook(move || change(&directory));
        let error = publish_in_process(&f).unwrap_err();
        dist::set_preflight_hook(|| {});
        assert!(error.starts_with(needle), "{error:?} lacks {needle:?}");
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
        assert!(managed_paths(&f).is_empty());
    }
}

#[test]
fn stale_sources_that_do_not_order_raise_the_pair_python_meets_first() {
    let f = fixture();
    with_existing_dist(&f);
    let rate = |rid: Value| {
        json!({"register_id": rid, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
               "heading": "Public rate", "topic": "income tax rates", "kind": "rate", "amounts": ["10%"],
               "content": "The public rate is 10%.", "version_is_current": false})
    };
    let rows = [rate(json!(42)), rate(json!(true)), rate(json!(PUBLIC_ID))];
    let records: Vec<Json> = rows.iter().map(pyjson_value).collect();
    let error = dist::render_rates_markdown(&records).unwrap_err();
    let message = "'<' not supported between instances of 'str' and 'bool'";
    assert_eq!(
        (error.class(), error.to_string().as_str()),
        ("TypeError", message)
    );
    write(
        &f.root.join("rates").join("rates.jsonl"),
        &rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
    );
    refused(&f, &format!("TypeError: {message}"));
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn deeply_nested_rows_are_a_recursion_error_not_a_malformed_row() {
    let depth = tax_radar_au::pyjson::MAX_DEPTH + 1;
    let deep = format!("{}{}\n", "[".repeat(depth), "]".repeat(depth));
    for rates in [true, false] {
        let f = fixture();
        let output = publish(&f);
        let path = if rates {
            output.join("rates").join("rates.jsonl")
        } else {
            output
                .join("markdown")
                .join(PUBLIC_ID)
                .join("sections.jsonl")
        };
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}{deep}")).unwrap();
        let (code, out, err) = stage(&f, "dist_verify");
        assert_eq!(code, 2, "rates {rates}: {out}");
        assert!(out.contains("VERIFIER ERROR"));
        assert!(
            err.contains(
                "RecursionError: maximum recursion depth exceeded while decoding a JSON array"
            ),
            "{err}"
        );
    }
}

#[cfg(unix)]
fn run_with_timeout(f: &Fixture, name: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_fadden"))
        .arg(name)
        .env("FADDEN_MODULE_DIR", &f.build)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > std::time::Duration::from_secs(60) {
            child.kill().unwrap();
            panic!("{name} blocked");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (
        out.status.code().unwrap(),
        text(&out.stdout),
        text(&out.stderr),
    )
}

#[cfg(unix)]
#[test]
fn a_named_pipe_licence_notice_is_refused_before_it_is_opened() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let notice = f.root.join("LICENCE-NOTICE.md");
    std::fs::remove_file(&notice).unwrap();
    let pipe = std::ffi::CString::new(s(&notice)).unwrap();
    // SAFETY: a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    let (code, _, err) = run_with_timeout(&f, "dist");
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("shutil.SpecialFileError: `")
            && err.contains("LICENCE-NOTICE.md` is a named pipe"),
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[cfg(unix)]
#[test]
fn copied_files_keep_their_times_and_mode() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    let source = f
        .root
        .join("markdown")
        .join(PUBLIC_ID)
        .join(format!("{PUBLIC_ID}.md"));
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o640)).unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::File::options()
        .write(true)
        .open(&source)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let output = publish(&f);
    let copied = output
        .join("markdown")
        .join(PUBLIC_ID)
        .join(format!("{PUBLIC_ID}.md"));
    let copied = std::fs::metadata(copied).unwrap();
    assert_eq!(copied.permissions().mode() & 0o7777, 0o640);
    assert_eq!(copied.modified().unwrap(), old);
}

// APFS refuses a file name that is not valid Unicode, so the case cannot be built there.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn a_name_that_is_not_unicode_stops_the_verifier() {
    use std::os::unix::ffi::OsStrExt;
    let odd = std::ffi::OsStr::from_bytes(b"notes-\xff");
    for in_markdown in [true, false] {
        let f = fixture();
        let output = publish(&f);
        if in_markdown {
            std::fs::write(output.join("markdown").join(odd), "x").unwrap();
        } else {
            // Python passed this one: only the size walk sees it.
            std::fs::create_dir(output.join(odd)).unwrap();
            std::fs::write(output.join(odd).join("notes.txt"), "x").unwrap();
        }
        let (code, out, err) = stage(&f, "dist_verify");
        assert_eq!(code, 2, "in markdown {in_markdown}: {out}");
        assert!(out.contains("VERIFIER ERROR"));
        assert!(
            err.contains("ValueError: file name is not valid Unicode: "),
            "{err}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_permission_error_classifies_an_entry_as_unreadable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("markdown");
    std::fs::create_dir(&parent).unwrap();
    std::fs::create_dir(parent.join("F2026N00004")).unwrap();
    // Listable but not searchable: the entry's lstat is refused.
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o600)).unwrap();
    let kind = dist_verify::entry_kind(&s(&parent.join("F2026N00004")));
    std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o700)).unwrap();
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } != 0 {
        assert_eq!(kind, "unreadable");
    }
}

/// A junction back to its own title is refused before the walk enters it, as
/// Python's generator walk was.
#[cfg(windows)]
#[test]
fn a_junction_cycle_is_refused_without_being_entered() {
    let dir = tempfile::tempdir().unwrap();
    let title = dir.path().join(PUBLIC_ID);
    std::fs::create_dir(&title).unwrap();
    std::fs::write(title.join("sections.jsonl"), "{}\n").unwrap();
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(title.join("loop"))
        .arg(&title)
        .output()
        .unwrap();
    assert!(made.status.success());
    let listed = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = listed.clone();
    tax_radar_au::pyos::set_listing_hook(move |path, index| {
        if index == 0 {
            seen.borrow_mut().push(path.to_string());
        }
        None
    });
    let error = tax_radar_au::fadden::corpus_paths::reject_symlinks(&s(&title)).unwrap_err();
    tax_radar_au::pyos::set_listing_hook(|_, _| None);
    assert_eq!(
        error.to_string(),
        "corpus tree contains a symbolic link, junction or reparse point"
    );
    assert_eq!(listed.borrow().as_slice(), [s(&title)]);
}

/// A directory carrying a third-party reparse tag: neither a symbolic link
/// nor a junction.
#[cfg(windows)]
fn make_reparse_point(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    std::fs::create_dir(path).unwrap();
    let handle = std::fs::OpenOptions::new()
        .access_mode(0x4000_0000) // GENERIC_WRITE
        .custom_flags(0x0020_0000 | 0x0200_0000) // OPEN_REPARSE_POINT | BACKUP_SEMANTICS
        .open(path)
        .unwrap();
    // REPARSE_GUID_DATA_BUFFER: tag, data length, reserved, GUID, then data.
    let mut buffer = Vec::new();
    buffer.extend_from_slice(&0x0000_1234u32.to_le_bytes());
    buffer.extend_from_slice(&4u16.to_le_bytes());
    buffer.extend_from_slice(&0u16.to_le_bytes());
    buffer.extend_from_slice(&[0x5a; 16]);
    buffer.extend_from_slice(b"test");
    let mut returned = 0u32;
    // SAFETY: the handle is open, the buffer outlives the call and its length is exact.
    let ok = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            handle.as_raw_handle(),
            windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT,
            buffer.as_ptr().cast(),
            buffer.len() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        let error = std::io::Error::last_os_error();
        // ERROR_PRIVILEGE_NOT_HELD: any other failure is a broken test.
        assert_eq!(error.raw_os_error(), Some(1314), "{error}");
        eprintln!("skipped: cannot set a reparse point ({error})");
    }
    ok != 0
}

#[cfg(windows)]
#[test]
fn a_top_level_reparse_point_is_a_named_failure() {
    let f = fixture();
    let output = publish(&f);
    let point = output.join("markdown").join("F2026N00003");
    if !make_reparse_point(&point) {
        return;
    }
    assert_eq!(dist_verify::entry_kind(&s(&point)), "reparse point");
    let (code, out) = verify(&f);
    let _ = std::fs::remove_dir(&point);
    assert_eq!(
        (code, status(&out, "no directory beyond what is listed")),
        (1, "FAIL".into())
    );
    assert!(out.contains("F2026N00003 [reparse point]"), "{out}");
}

// --------------------------------------------- repair-review regressions

/// The managed stage beside `dist`, which exists by the time the source gate runs.
fn stage_dir(root: &Path) -> PathBuf {
    std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".dist.stage-")
        })
        .unwrap()
}

#[test]
fn a_staged_licence_linked_to_its_source_is_refused_before_truncation() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let source = f.root.join("LICENCE-NOTICE.md");
    let (root, notice) = (f.root.clone(), source.clone());
    dist::set_preflight_hook(move || {
        std::fs::hard_link(&notice, stage_dir(&root).join("LICENCE-NOTICE.md")).unwrap();
    });
    let error = publish_in_process(&f).unwrap_err();
    dist::set_preflight_hook(|| {});
    assert!(
        error.starts_with("shutil.SameFileError: '") && error.ends_with("' are the same file"),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&source).unwrap(), "licence\n");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_directory_licence_notice_is_refused_naming_it() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let notice = f.root.join("LICENCE-NOTICE.md");
    std::fs::remove_file(&notice).unwrap();
    std::fs::create_dir(&notice).unwrap();
    let expected = if cfg!(windows) {
        "PermissionError: [Errno 13] Permission denied: "
    } else {
        "IsADirectoryError: [Errno 21] Is a directory: "
    };
    let err = refused(&f, expected);
    assert!(err.trim_end().ends_with("LICENCE-NOTICE.md'"), "{err}");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

/// `sources.json` with an unused `padding` member nested `depth` arrays deep.
fn pad_sources(f: &Fixture, depth: usize) {
    let path = f.root.join("sources.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let body = text.trim_end().strip_suffix('}').unwrap();
    let padding = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    std::fs::write(&path, format!("{body}, \"padding\": {padding}}}")).unwrap();
}

#[test]
fn metadata_nested_past_the_encoder_depth_is_refused_as_python_refuses_it() {
    // Under `python -m fadden dist`, padding nested 990 deep is written and
    // 991 is refused, with a note naming the member.
    let f = fixture();
    pad_sources(&f, 990);
    publish(&f);
    let f = fixture();
    let marker = with_existing_dist(&f);
    pad_sources(&f, 991);
    let err = refused(&f, "RecursionError: maximum recursion depth exceeded");
    assert!(
        err.trim_end()
            .ends_with("when serializing dict item 'padding'"),
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_row_file_that_changes_after_its_privacy_scan_is_unreadable() {
    let f = fixture();
    let output = publish(&f);
    std::fs::write(
        output
            .join("markdown")
            .join(PUBLIC_ID)
            .join("sections.jsonl"),
        b"\xff\n",
    )
    .unwrap();
    // The scan sees the file as it was; the row read then meets invalid UTF-8.
    dist_verify::set_privacy_hook(|_| Some((false, Vec::new())));
    let mut run = tax_radar_au::fadden::Run::default();
    let result = dist_verify::verify_distribution(&s(&output), &policy(&f), &mut run);
    dist_verify::set_privacy_hook(|_| None);
    let fails = result.unwrap();
    let label = "all distributed title files are validated UTF-8 text";
    assert!(fails.iter().any(|l| l == label), "{fails:?}");
    assert_eq!(status(&String::from_utf8_lossy(&run.stdout), label), "FAIL");
}

#[cfg(target_os = "linux")]
#[test]
fn copied_files_keep_their_extended_attributes() {
    let f = fixture();
    let source = f
        .root
        .join("markdown")
        .join(PUBLIC_ID)
        .join(format!("{PUBLIC_ID}.md"));
    let path = std::ffi::CString::new(s(&source)).unwrap();
    let name = std::ffi::CString::new("user.review").unwrap();
    // SAFETY: NUL-terminated path and name, and a value of the length passed.
    let set =
        unsafe { libc::setxattr(path.as_ptr(), name.as_ptr(), b"kept".as_ptr().cast(), 4, 0) };
    if set != 0 {
        let error = std::io::Error::last_os_error();
        assert_eq!(error.raw_os_error(), Some(libc::ENOTSUP), "{error}");
        eprintln!("skipped: this filesystem has no user attributes");
        return;
    }
    let output = publish(&f);
    let copied = std::ffi::CString::new(s(&output
        .join("markdown")
        .join(PUBLIC_ID)
        .join(format!("{PUBLIC_ID}.md"))))
    .unwrap();
    let mut value = [0u8; 16];
    // SAFETY: NUL-terminated path and name, and a buffer of the length passed.
    let got = unsafe {
        libc::getxattr(
            copied.as_ptr(),
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            value.len(),
        )
    };
    assert_eq!(&value[..usize::try_from(got).unwrap()], b"kept");
}

/// The finalised corpus README and licence notice describe files the
/// distribution leaves out: the EPUBs, `build/build-record.json` and the
/// staleness checker at the corpus root. dist must not repeat those claims.
fn finalized_documents(f: &Fixture) {
    // Captured canonical sections for 2 titles, no noncurrent titles and this
    // retrieval date. Custom text outside the rewritten sections must survive.
    let readme = std::fs::read_to_string(f.root.join("README.md")).unwrap();
    write(
        &f.root.join("README.md"),
        &format!(
            "# Commonwealth tax legislation knowledge base\n\n{readme}\n{}## Limits\n\nCustom limit retained.\n",
            include_str!("data/dist-finalize/readme-sections.md")
        ),
    );
    write(
        &f.root.join("LICENCE-NOTICE.md"),
        include_str!("data/dist-finalize/notice.md"),
    );
    let path = f.root.join("sources.json");
    let mut sources = read_json(&path);
    sources["retrieved"] = json!("2026-11-11");
    write(&path, &sources.to_string());
}

#[test]
fn the_distribution_describes_only_what_it_ships() {
    let f = fixture();
    finalized_documents(&f);
    let output = publish(&f);
    let readme = std::fs::read_to_string(output.join("README.md")).unwrap();
    for claim in [
        "build/build-record.json",
        "## Build record",
        "    python check_current.py",
        "The EPUBs are unchanged",
        "embedded in the",
    ] {
        assert!(!readme.contains(claim), "{claim}\n{readme}");
    }
    assert!(readme.contains("## Checking staleness"), "{readme}");
    assert!(
        readme.contains("This distribution does not include the staleness checker."),
        "{readme}"
    );
    assert!(readme.contains("## Licence and attribution"), "{readme}");
    assert!(
        readme.contains("This distribution contains no images"),
        "{readme}"
    );
    assert!(readme.contains("## Limits"), "{readme}");
    assert!(readme.contains("Custom limit retained."), "{readme}");
    let notice = std::fs::read_to_string(output.join("LICENCE-NOTICE.md")).unwrap();
    assert!(!notice.contains("epub/"), "{notice}");
    assert!(!notice.contains("raw EPUBs"), "{notice}");
    assert!(
        notice.contains("## Attribution for the markdown, JSONL and index"),
        "{notice}"
    );
    assert!(
        notice.contains("This distribution contains no EPUBs and no images"),
        "{notice}"
    );
    assert!(notice.contains("## Not the authorised text"), "{notice}");
    assert_eq!(verify(&f).0, 0);
}

/// finalize's sources.json note, copied from src/fadden/finalize.rs.
const FINALIZE_LICENCE_NOTE: &str = "Excludes the Commonwealth Coat of Arms and any third-party material. \
     The EPUBs under epub/ embed the Coat of Arms as an image; it is NOT licensed under CC BY and must not be \
     reused. The markdown omits it. Authorised versions are PDF only, stamped under sections 15ZA and 15ZB of \
     the Legislation Act 2003; the EPUB reading view used here is NOT the authorised text.";

/// finalize's sources.json note describes EPUBs under `epub/`; dist ships none.
#[test]
fn the_distributed_licence_note_describes_no_epubs() {
    let f = fixture();
    let path = f.root.join("sources.json");
    let mut sources = read_json(&path);
    sources["licence_note"] = json!(FINALIZE_LICENCE_NOTE);
    write(&path, &sources.to_string());
    let shipped = read_json(&publish(&f).join("sources.json"));
    let note = shipped["licence_note"].as_str().unwrap();
    assert!(!note.contains("epub/"), "{note}");
    assert!(note.contains("This distribution holds no EPUBs"), "{note}");
}

/// A README or notice that opens as finalize writes it must hold every section
/// dist rewrites; without one, dist would ship text about files it leaves out.
#[test]
fn a_finalized_file_missing_a_rewritten_section_stops_dist() {
    // Each file is otherwise publishable, so only the missing section stops it.
    let cases = [
        ("README.md", "## Build record"),
        (
            "LICENCE-NOTICE.md",
            "## Attribution for the raw EPUBs under `epub/`",
        ),
    ];
    // Both cases run before any assertion, so each shows its own outcome.
    let outcomes: Vec<_> = cases
        .iter()
        .map(|(file, heading)| {
            let f = fixture();
            finalized_documents(&f);
            let marker = with_existing_dist(&f);
            let path = f.root.join(file);
            let text = std::fs::read_to_string(&path).unwrap();
            let start = text.find(&format!("{heading}\n")).unwrap();
            let end = text[start + heading.len()..]
                .find("\n## ")
                .map_or(text.len(), |offset| start + heading.len() + offset + 1);
            write(&path, &format!("{}{}", &text[..start], &text[end..]));
            let (code, _, err) = stage(&f, "dist");
            // A dist that succeeds replaces the old tree, marker and all.
            let kept = std::fs::read_to_string(&marker).is_ok_and(|t| t == "keep me")
                && managed_paths(&f).is_empty();
            (
                *file,
                code,
                err.contains(file) && err.contains(heading),
                kept,
                err,
            )
        })
        .collect();
    for (file, code, named, kept, err) in &outcomes {
        assert_eq!((*code, *named, *kept), (1, true, true), "{file}\n{err}");
    }
}

/// A generated title and heading do not authorise deleting hand-edited notices.
#[test]
fn custom_or_duplicate_finalized_sections_stop_dist_without_losing_files() {
    let sections = [
        ("README.md", "## Checking staleness"),
        ("README.md", "## Build record"),
        ("README.md", "## Licence and attribution"),
        (
            "LICENCE-NOTICE.md",
            "## Attribution for the raw EPUBs under `epub/`",
        ),
        ("LICENCE-NOTICE.md", "## Not covered by CC BY"),
    ];
    for (file, heading) in sections {
        for duplicate in [false, true] {
            let f = fixture();
            finalized_documents(&f);
            let marker = with_existing_dist(&f);
            let path = f.root.join(file);
            let mut text = std::fs::read_to_string(&path).unwrap();
            if duplicate {
                text.push_str(&format!("\n{heading}\n\nCustom notice must survive.\n"));
            } else {
                text = text.replacen(
                    &format!("{heading}\n\n"),
                    &format!("{heading}\n\nCustom notice must survive.\n\n"),
                    1,
                );
            }
            write(&path, &text);
            let before = std::fs::read(&path).unwrap();
            let (code, _, err) = stage(&f, "dist");
            assert_eq!(code, 1, "{file}: {heading}, duplicate={duplicate}\n{err}");
            assert!(err.contains(file) && err.contains(heading), "{err}");
            assert!(err.contains("reconcile it manually"), "{err}");
            assert_eq!(std::fs::read(&path).unwrap(), before);
            assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
            assert!(managed_paths(&f).is_empty());
        }
    }
}

#[test]
fn a_custom_epub_notice_is_not_erased_before_readme_validation() {
    for heading in [
        "## Checking staleness",
        "## Build record",
        "## Licence and attribution",
    ] {
        let f = fixture();
        finalized_documents(&f);
        let marker = with_existing_dist(&f);
        let path = f.root.join("README.md");
        let original = std::fs::read_to_string(&path).unwrap().replace(
            "- `epub/<register_id>.epub` - the file exactly as the Register served it\n",
            "",
        );
        assert!(!original.contains("- `epub/<register_id>.epub`"));
        // This otherwise canonical section contains a custom line that dist's
        // old global EPUB-bullet rewrite would erase before checking notices.
        let text = original.replacen(
            &format!("{heading}\n\n"),
            &format!("{heading}\n\n- `epub/<register_id>.epub`: custom reuse restriction\n"),
            1,
        );
        write(&path, &text);
        let (code, _, err) = stage(&f, "dist");
        assert_eq!(code, 1, "{heading}\n{err}");
        assert!(
            err.contains(heading) && err.contains("reconcile it manually"),
            "{err}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
        assert!(managed_paths(&f).is_empty());
    }
}

/// The allowlist size is not a count of contacts found in these titles.
#[test]
fn removed_md_names_the_contact_count_as_the_allowlist_size() {
    let f = fixture();
    let removed = std::fs::read_to_string(publish(&f).join("REMOVED.md")).unwrap();
    assert!(!removed.contains("the second pass approved"), "{removed}");
    assert!(
        removed.contains("The hashed contact allowlist holds 4 unique organisational identifiers"),
        "{removed}"
    );
}

/// The EPUBs' licence leaves out more than the Coat of Arms: the Register's
/// terms also exclude content noted otherwise, so REMOVED.md must not say the
/// grant covers everything else.
#[test]
fn removed_md_names_the_licence_exclusions() {
    let f = fixture();
    let removed = std::fs::read_to_string(publish(&f).join("REMOVED.md")).unwrap();
    assert!(!removed.contains("covering everything else"), "{removed}");
    assert!(
        removed.contains(
            "the Register's CC BY 4.0 licence excludes the Coat of Arms and any content noted otherwise."
        ),
        "{removed}"
    );
}

/// A README or notice finalize did not write keeps every section, even one
/// headed as finalize heads a section dist rewrites, and dist says so.
#[test]
fn text_finalize_did_not_write_is_left_as_given() {
    let f = fixture();
    let readme = std::fs::read_to_string(f.root.join("README.md")).unwrap();
    let readme = format!("{readme}\n## Build record\n\nCustom provenance kept by hand.\n");
    write(&f.root.join("README.md"), &readme);
    let notice = "# Notice\n\n## Not covered by CC BY\n\nCustom exclusions kept by hand.\n";
    write(&f.root.join("LICENCE-NOTICE.md"), notice);
    let (code, out, err) = stage(&f, "dist");
    assert_eq!(code, 0, "{err}");
    let shipped = std::fs::read_to_string(f.dist().join("README.md"))
        .unwrap()
        .replace("\r\n", "\n");
    assert!(
        shipped.contains("\n## Build record\n\nCustom provenance kept by hand.\n"),
        "{shipped}"
    );
    let shipped = std::fs::read_to_string(f.dist().join("LICENCE-NOTICE.md"))
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(shipped, notice);
    for line in [
        "README.md: left as given, since it does not open as finalize writes it (## Build record)",
        "LICENCE-NOTICE.md: left as given, since it does not open as finalize writes it \
         (## Not covered by CC BY)",
    ] {
        assert!(out.contains(line), "{line}\n{out}");
    }
}

/// A licence_note finalize did not write is shipped as given, and dist says so.
#[test]
fn a_licence_note_finalize_did_not_write_is_left_as_given() {
    let f = fixture();
    let path = f.root.join("sources.json");
    let mut sources = read_json(&path);
    let note =
        "Excludes the Coat of Arms and the maps in Schedule 3, which are third-party material.";
    sources["licence_note"] = json!(note);
    write(&path, &sources.to_string());
    let (code, out, err) = stage(&f, "dist");
    assert_eq!(code, 0, "{err}");
    let shipped = read_json(&f.dist().join("sources.json"));
    assert_eq!(shipped["licence_note"], json!(note));
    assert!(
        out.contains(
            "sources.json: licence_note left as given, since it is not the note finalize writes"
        ),
        "{out}"
    );
}

/// dist_verify already refuses a README promising EPUB files; the licence
/// paragraph describing them is the same false promise.
#[test]
fn the_verifier_refuses_a_readme_describing_epubs() {
    let f = fixture();
    let output = publish(&f);
    let label = "README does not promise EPUB files";
    assert_eq!(status(&verify(&f).1, label), "PASS");
    let readme = output.join("README.md");
    let text = std::fs::read_to_string(&readme).unwrap();
    for claim in [
        "The EPUBs are unchanged and use \"Sourced from\".",
        "It is embedded in the\nEPUBs; the markdown omits all images.",
    ] {
        std::fs::write(&readme, format!("{text}\n{claim}\n")).unwrap();
        let (code, out) = verify(&f);
        assert_eq!(
            (code, status(&out, label)),
            (1, "FAIL".to_string()),
            "{claim}\n{out}"
        );
    }
}

const ON: &str = "2025-07-01";
const COMPILATION_LABELS: [&str; 8] = [
    "compilations holds only the listed dates and their files",
    "each dated folder holds its listed titles only",
    "compilation files match their listed digests",
    "no compilation file names people or unapproved contacts",
    "compilation rows carry their listed window",
    "no removed title in a dated folder",
    "compilation windows hold their date, without overlap",
    "licence notice covers the earlier compilations",
];

/// The fixture with `quick --in-force-on 2025-07-01`'s folder: the public Act's
/// compilation in force then, the private register's, and the build and EPUB
/// files a distribution leaves behind. The root's public Act starts 2026-07-01.
fn with_compilation() -> Fixture {
    let f = fixture();
    let mut sources = read_json(&f.root.join("sources.json"));
    sources["titles"][0]["compilation_date"] = json!("2026-07-01");
    write(&f.root.join("sources.json"), &sources.to_string());
    let dated = f.root.join("compilations").join(ON);
    let mut manifest = Vec::new();
    for (rid, name, collection) in [
        (PUBLIC_ID, PUBLIC_NAME, "Act"),
        (PRIVATE_ID, PRIVATE_NAME, "NotifiableInstrument"),
    ] {
        manifest.push(json!({
            "id": rid, "name": name, "collection": collection, "versionStart": "2025-03-28",
            "current_version_start": "2026-07-01", "version_is_current": false, "compilationNumber": "65",
            "compilationRegisterId": "C2025C00288", "retrieved": "2026-11-14", "endnotes": false,
            "sourceUrl": format!("https://www.legislation.gov.au/{rid}/2025-03-28/2025-03-28/text/original/epub"),
        }));
        let row = json!({"register_id": rid, "act": name, "collection": collection, "section": "1",
                         "heading": "Earlier rate", "kind": "section", "text": "The earlier rate was 9%.",
                         "compilation_date": "2025-03-28", "superseded_from": "2026-07-01",
                         "version_is_current": false});
        let title = dated.join("markdown").join(rid);
        write(&title.join("sections.jsonl"), &format!("{row}\n"));
        write(&title.join(format!("{rid}.md")), &format!("# {name}\n"));
        write(
            &dated.join("epub").join(format!("{rid}.epub")),
            "epub bytes",
        );
    }
    write(
        &dated.join("build").join("manifest_md.json"),
        &Value::Array(manifest).to_string(),
    );
    write(&dated.join("build").join("pii_flagged.json"), "[]");
    f
}

fn names(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn dated_md(dist: &Path) -> PathBuf {
    dist.join("compilations")
        .join(ON)
        .join("markdown")
        .join(PUBLIC_ID)
        .join(format!("{PUBLIC_ID}.md"))
}

#[test]
fn earlier_compilations_ship_with_their_provenance_and_pass_the_verifier() {
    let f = with_compilation();
    let output = publish(&f);
    let dated = output.join("compilations").join(ON);
    assert_eq!(names(&output.join("compilations")), [ON]);
    assert_eq!(names(&dated), ["markdown", "sources.json"]);
    assert_eq!(names(&dated.join("markdown")), [PUBLIC_ID]);
    // The reader's dated layout: compilations/<date>/markdown/<id>/sections.jsonl,
    // each row carrying its window.
    let rows = dated
        .join("markdown")
        .join(PUBLIC_ID)
        .join("sections.jsonl");
    let row: Value = serde_json::from_str(&std::fs::read_to_string(rows).unwrap()).unwrap();
    assert_eq!(
        (
            &row["compilation_date"],
            &row["superseded_from"],
            &row["version_is_current"]
        ),
        (&json!("2025-03-28"), &json!("2026-07-01"), &json!(false))
    );
    let listing = read_json(&dated.join("sources.json"));
    assert_eq!(listing["in_force_on"], ON);
    assert_eq!(listing["licence"], "CC BY 4.0");
    let title = &listing["titles"][0];
    let source = format!(
        "https://www.legislation.gov.au/{PUBLIC_ID}/2025-03-28/2025-03-28/text/original/epub"
    );
    for (field, value) in [
        ("register_id", json!(PUBLIC_ID)),
        ("compilation_register_id", json!("C2025C00288")),
        ("compilation_date", json!("2025-03-28")),
        ("superseded_from", json!("2026-07-01")),
        ("retrieved", json!("2026-11-14")),
        ("is_authorised", Value::Null),
        ("source_url", json!(source)),
    ] {
        assert_eq!(title[field], value, "{field}");
    }
    let md = std::fs::read(dated_md(&output)).unwrap();
    let digest = helpers::sha256_hex(&md);
    assert_eq!(title["files"][format!("{PUBLIC_ID}.md")], json!(digest));
    assert_eq!(listing["titles"].as_array().unwrap().len(), 1);
    assert_eq!(listing["excluded_titles"][0]["register_id"], PRIVATE_ID);
    assert_eq!(
        read_json(&output.join("sources.json"))["compilations"],
        json!([ON])
    );
    let notice = std::fs::read_to_string(output.join("LICENCE-NOTICE.md"))
        .unwrap()
        .replace("\r\n", "\n");
    assert!(
        notice.contains("\n## Earlier compilations\n") && notice.contains(ON),
        "{notice}"
    );
    let removed = std::fs::read_to_string(output.join("REMOVED.md")).unwrap();
    assert!(removed.contains("## Earlier compilations"), "{removed}");
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
    for label in COMPILATION_LABELS {
        assert_eq!(status(&out, label), "PASS", "{label}");
    }
}

#[test]
fn a_title_the_dates_own_scan_flags_is_left_out_and_listed() {
    let f = with_compilation();
    let flagged = f.root.join("compilations").join(ON).join("build");
    write(
        &flagged.join("pii_flagged.json"),
        &json!([{"register_id": PUBLIC_ID, "name": PUBLIC_NAME}]).to_string(),
    );
    let output = publish(&f);
    let dated = output.join("compilations").join(ON);
    assert!(names(&dated.join("markdown")).is_empty());
    let listing = read_json(&dated.join("sources.json"));
    assert_eq!(listing["titles"], json!([]));
    let excluded: Vec<&Value> = listing["excluded_titles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["register_id"])
        .collect();
    assert_eq!(excluded, [&json!(PUBLIC_ID), &json!(PRIVATE_ID)]);
    assert_eq!(verify(&f).0, 0);
}

#[test]
fn a_corpus_without_compilations_publishes_as_before() {
    let f = fixture();
    let output = publish(&f);
    assert!(!output.join("compilations").exists());
    assert!(
        read_json(&output.join("sources.json"))
            .get("compilations")
            .is_none()
    );
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("compilation"), "{out}");
}

#[test]
fn a_requested_date_with_no_compilation_keeps_its_omissions_in_the_distribution() {
    let f = fixture();
    let report = json!([{"in_force_on": "1901-01-01", "omissions": [{
        "register_id": PUBLIC_ID, "reason": "no version was in force then"
    }]}]);
    let source = f.root.join("sources.json");
    let mut source_manifest = read_json(&source);
    source_manifest["historical_omissions"] = report.clone();
    write(&source, &source_manifest.to_string());
    let output = publish(&f);
    assert!(!output.join("compilations").exists());
    let source = output.join("sources.json");
    assert_eq!(read_json(&source)["historical_omissions"], report);
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
    rewrite(&source, |src| {
        src["historical_omissions"][0]["omissions"][0]["reason"] = json!("Register unavailable");
    });
    let (code, out, err) = stage(&f, "dist_verify");
    assert_ne!(code, 0, "{out}");
    assert!(err.contains("invalid historical omission"), "{err}");
}

/// A change to a dated folder, or to a published distribution.
type DatedChange = fn(&Path);

/// A change to a manifest or listing.
type JsonChange = fn(&mut Value);

fn rewrite(path: &Path, change: JsonChange) {
    let mut value = read_json(path);
    change(&mut value);
    write(path, &value.to_string());
}

#[test]
fn dist_refuses_a_dated_folder_it_cannot_list() {
    let cases: [(&str, DatedChange); 7] = [
        ("compilations/2025-07-01 has no markdown directory", |d| {
            std::fs::remove_dir_all(d.join("markdown")).unwrap();
        }),
        ("compilations/latest is not named as a date", |d| {
            std::fs::create_dir(d.parent().unwrap().join("latest")).unwrap();
        }),
        (
            "compilations/2025-07-01/markdown/C2004A00003 is not in that date's manifest_md.json",
            |d| {
                write(
                    &d.join("markdown")
                        .join("C2004A00003")
                        .join("sections.jsonl"),
                    "{}\n",
                )
            },
        ),
        ("manifest_md.json", |d| {
            std::fs::remove_file(d.join("build").join("manifest_md.json")).unwrap();
        }),
        ("pii_flagged.json", |d| {
            std::fs::remove_file(d.join("build").join("pii_flagged.json")).unwrap();
        }),
        (
            "manifest row C2004A00001 is not in force then: it runs from 2025-08-01 to 2026-07-01",
            |d| {
                rewrite(&d.join("build").join("manifest_md.json"), |r| {
                    r[0]["versionStart"] = json!("2025-08-01");
                });
            },
        ),
        ("manifest_md.json lists C2004A00001 twice", |d| {
            rewrite(&d.join("build").join("manifest_md.json"), |r| {
                let first = r[0].clone();
                r.as_array_mut().unwrap().push(first);
            });
        }),
    ];
    for (needle, change) in cases {
        let f = with_compilation();
        change(&f.root.join("compilations").join(ON));
        refused(&f, needle);
        assert!(!f.dist().exists(), "{needle}");
    }
    let rows: [(&str, JsonChange); 4] = [
        (
            "manifest row C2004A00001 has no current_version_start",
            |r| {
                r[0].as_object_mut()
                    .unwrap()
                    .remove("current_version_start");
            },
        ),
        (
            "manifest row C2004A00001 is not marked as an earlier compilation",
            |r| r[0]["version_is_current"] = json!(true),
        ),
        ("manifest row C2004A00001 has no sourceUrl", |r| {
            r[0]["sourceUrl"] = Value::Null;
        }),
        ("manifest row C2004A00001 has an invalid retrieved", |r| {
            r[0]["retrieved"] = json!("yesterday");
        }),
    ];
    for (needle, change) in rows {
        let f = with_compilation();
        let dated = f.root.join("compilations").join(ON);
        rewrite(&dated.join("build").join("manifest_md.json"), change);
        refused(&f, needle);
    }
}

#[test]
fn the_verifier_refuses_each_change_to_a_published_compilation() {
    let cases: [(&str, DatedChange); 9] = [
        (COMPILATION_LABELS[0], |d| {
            std::fs::create_dir(d.join("compilations").join("2024-07-01")).unwrap();
        }),
        (COMPILATION_LABELS[0], |d| {
            let build = d.join("compilations").join(ON).join("build");
            write(&build.join("manifest_md.json"), "[]");
        }),
        (COMPILATION_LABELS[0], |d| {
            std::fs::remove_dir_all(d.join("compilations").join(ON).join("markdown")).unwrap();
        }),
        (COMPILATION_LABELS[0], |d| {
            rewrite(&d.join("sources.json"), |v| {
                v.as_object_mut().unwrap().remove("compilations");
            });
        }),
        (COMPILATION_LABELS[1], |d| {
            let markdown = d.join("compilations").join(ON).join("markdown");
            write(&markdown.join("C2004A00003").join("sections.jsonl"), "{}\n");
        }),
        (COMPILATION_LABELS[2], |d| {
            write(&dated_md(d), "# Changed after listing\n");
        }),
        (COMPILATION_LABELS[3], |d| {
            write(&dated_md(d), &format!("# {PUBLIC_NAME}\n{ALL_CAPS_ROW}\n"));
        }),
        (COMPILATION_LABELS[5], |d| {
            rewrite(&d.join("sources.json"), |v| {
                v["excluded_titles"].as_array_mut().unwrap().push(json!({
                    "register_id": PUBLIC_ID, "name": PUBLIC_NAME,
                    "reason": "names private individuals; see REMOVED.md"
                }));
            });
        }),
        (COMPILATION_LABELS[7], |d| {
            write(&d.join("LICENCE-NOTICE.md"), "licence\n");
        }),
    ];
    let listings: [(&str, JsonChange); 5] = [
        // The folder now says it excludes a title it publishes.
        (COMPILATION_LABELS[5], |v| {
            let title = v["titles"][0].clone();
            v["excluded_titles"].as_array_mut().unwrap().push(title);
        }),
        // The folder now claims another date.
        (COMPILATION_LABELS[6], |v| {
            v["in_force_on"] = json!("2026-07-01")
        }),
        // The row says it starts 2025-03-28; its listing now says a day later.
        (COMPILATION_LABELS[4], |v| {
            v["titles"][0]["compilation_date"] = json!("2025-03-29");
        }),
        // Its window now runs a day into the root's current compilation.
        (COMPILATION_LABELS[6], |v| {
            v["titles"][0]["superseded_from"] = json!("2026-07-02");
        }),
        // Its window no longer holds the folder's date.
        (COMPILATION_LABELS[6], |v| {
            v["titles"][0]["superseded_from"] = json!("2025-06-30");
        }),
    ];
    let changes = cases.iter().map(|(label, change)| (*label, Ok(*change)));
    let changes = changes.chain(
        listings
            .iter()
            .map(|(label, change)| (*label, Err(*change))),
    );
    for (label, change) in changes {
        let f = with_compilation();
        let output = publish(&f);
        assert_eq!(status(&verify(&f).1, label), "PASS");
        match change {
            Ok(change) => change(&output),
            Err(change) => rewrite(
                &output.join("compilations").join(ON).join("sources.json"),
                change,
            ),
        }
        let (code, out) = verify(&f);
        assert_eq!(
            (code, status(&out, label)),
            (1, "FAIL".to_string()),
            "{label}\n{out}"
        );
    }
}

#[test]
fn the_verifier_needs_the_root_window_of_a_title_with_earlier_compilations() {
    let f = with_compilation();
    let output = publish(&f);
    rewrite(&output.join("sources.json"), |v| {
        v["titles"][0]
            .as_object_mut()
            .unwrap()
            .remove("compilation_date");
    });
    let (code, out) = verify(&f);
    assert_eq!(
        (code, status(&out, COMPILATION_LABELS[6])),
        (1, "FAIL".to_string()),
        "{out}"
    );
}

/// A Register title under a restrictive copyright notice (AASB 112).
const LICENSED_ID: &str = "F2015L01601";

/// `with_compilation`, its dated manifest also listing `rid` with the files `md` holds.
fn with_dated_title(rid: &str, md: &str) -> Fixture {
    let f = with_compilation();
    let dated = f.root.join("compilations").join(ON);
    let manifest = dated.join("build").join("manifest_md.json");
    let mut rows = read_json(&manifest);
    let mut row = rows[0].clone();
    row["id"] = json!(rid);
    rows.as_array_mut().unwrap().push(row);
    write(&manifest, &rows.to_string());
    let title = dated.join("markdown").join(rid);
    let row = json!({"register_id": rid, "section": "1", "text": "Text.",
                     "compilation_date": "2025-03-28", "superseded_from": "2026-07-01",
                     "version_is_current": false});
    write(&title.join("sections.jsonl"), &format!("{row}\n"));
    write(&title.join(format!("{rid}.md")), md);
    f
}

#[test]
fn a_licence_excluded_title_in_a_dated_manifest_is_left_out_for_its_licence() {
    let f = with_dated_title(LICENSED_ID, "# AASB 112\n");
    // Flagged by the date's scan as well: the licence reason wins.
    write(
        &f.root
            .join("compilations")
            .join(ON)
            .join("build")
            .join("pii_flagged.json"),
        &json!([{"register_id": LICENSED_ID, "name": "AASB 112"}]).to_string(),
    );
    let output = publish(&f);
    let dated = output.join("compilations").join(ON);
    assert_eq!(names(&dated.join("markdown")), [PUBLIC_ID]);
    let listing = read_json(&dated.join("sources.json"));
    let licensed: Vec<&Value> = listing["excluded_titles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["register_id"] == LICENSED_ID)
        .collect();
    assert_eq!(licensed.len(), 1, "{listing}");
    assert_eq!(
        licensed[0]["reason"],
        "restrictive copyright notice; see REMOVED.md"
    );
    assert_eq!(verify(&f).0, 0);
}

#[test]
fn dist_refuses_a_dated_title_it_cannot_safely_copy() {
    // Named people with registration numbers, in a title no scan flagged.
    let f = with_dated_title("C2004A00003", &format!("# Register\n{ALL_CAPS_ROW}\n"));
    refused(&f, "private-person registration pairs");
    assert!(!f.dist().exists());
    // A file the title's listing does not name.
    let f = with_compilation();
    let title = f
        .root
        .join("compilations")
        .join(ON)
        .join("markdown")
        .join(PUBLIC_ID);
    write(&title.join("notes.txt"), "not listed\n");
    refused(&f, "unexpected file inventory");
    assert!(!f.dist().exists());
    // A manifest id that is a path rather than a Register id.
    for id in ["../C2004A00001", "/tmp/C2004A00001", r"C:\C2004A00001"] {
        let f = with_compilation();
        let manifest = f
            .root
            .join("compilations")
            .join(ON)
            .join("build")
            .join("manifest_md.json");
        let mut rows = read_json(&manifest);
        rows[0]["id"] = json!(id);
        write(&manifest, &rows.to_string());
        refused(&f, "invalid Federal Register identifier");
        assert!(!f.dist().exists(), "{id}");
    }
}

#[test]
fn the_verifier_refuses_a_licence_excluded_title_in_a_dated_folder() {
    let f = with_compilation();
    let output = publish(&f);
    let dated = output.join("compilations").join(ON);
    let title = dated.join("markdown").join(LICENSED_ID);
    write(&title.join(format!("{LICENSED_ID}.md")), "# AASB 112\n");
    write(&title.join("sections.jsonl"), "");
    rewrite(&dated.join("sources.json"), |v| {
        let mut listed = v["titles"][0].clone();
        listed["register_id"] = json!(LICENSED_ID);
        v["titles"].as_array_mut().unwrap().push(listed);
    });
    let (code, out) = verify(&f);
    assert_eq!(
        (code, status(&out, COMPILATION_LABELS[5])),
        (1, "FAIL".to_string()),
        "{out}"
    );
}

/// A sections.jsonl line for `rid` whose text, once decoded, names people with
/// registration numbers; JSON escapes hide each name from a scan of the file.
fn escaped_private_row(rid: &str) -> String {
    let row = json!({"register_id": rid, "section": "1", "text": ALL_CAPS_ROW,
                     "compilation_date": "2025-03-28", "superseded_from": "2026-07-01",
                     "version_is_current": false});
    // Only the text holds ", ": the name pattern needs whitespace after the comma.
    format!("{}\n", row.to_string().replace(", ", ",\\u0020"))
}

#[test]
fn a_dated_row_naming_people_is_refused_as_a_root_row_is() {
    let rows = |root: &Path| root.join("markdown").join(PUBLIC_ID).join("sections.jsonl");
    let f = fixture();
    write(&rows(&f.root), &escaped_private_row(PUBLIC_ID));
    refused(&f, "no row names private individuals");
    let f = with_compilation();
    write(
        &rows(&f.root.join("compilations").join(ON)),
        &escaped_private_row(PUBLIC_ID),
    );
    refused(&f, COMPILATION_LABELS[3]);
    assert!(!f.dist().exists());
    // An unapproved email address, its "@" escaped in the file.
    let f = with_compilation();
    let row = json!({"register_id": PUBLIC_ID, "section": "1", "text": "Write to alice@example.org.",
                     "compilation_date": "2025-03-28", "superseded_from": "2026-07-01",
                     "version_is_current": false});
    write(
        &rows(&f.root.join("compilations").join(ON)),
        &format!("{}\n", row.to_string().replace('@', "\\u0040")),
    );
    refused(&f, COMPILATION_LABELS[3]);
    assert!(!f.dist().exists());
    // A name in one field and a registration number in another, each escaped.
    let f = with_compilation();
    let row = json!({"register_id": PUBLIC_ID, "section": "1", "heading": "Alice Smith",
                     "text": "Registration 12345678.", "compilation_date": "2025-03-28",
                     "superseded_from": "2026-07-01", "version_is_current": false});
    let line = row
        .to_string()
        .replace("Alice Smith", "Alice\\u0020Smith")
        .replace("12345678", "1234\\u0035678");
    write(
        &rows(&f.root.join("compilations").join(ON)),
        &format!("{line}\n"),
    );
    refused(&f, COMPILATION_LABELS[3]);
    assert!(!f.dist().exists());
    // An escaped name beside a registration number written as a JSON number.
    let f = with_compilation();
    let row = json!({"register_id": PUBLIC_ID, "section": "1", "heading": "Alice Smith",
                     "text": "Registered.", "registration": 12345678, "compilation_date": "2025-03-28",
                     "superseded_from": "2026-07-01", "version_is_current": false});
    let line = row.to_string().replace("Alice Smith", "Alice\\u0020Smith");
    write(
        &rows(&f.root.join("compilations").join(ON)),
        &format!("{line}\n"),
    );
    refused_keeping_dist(&f, COMPILATION_LABELS[3]);
}

#[test]
fn a_dated_row_is_not_refused_for_a_phone_number_spanning_2_fields() {
    // "Part 13" then "10 20" would read as a 13 number if the fields were joined.
    let f = with_compilation();
    let row = json!({"register_id": PUBLIC_ID, "section": "1", "heading": "Part 13",
                     "text": "10 20 apply.", "compilation_date": "2025-03-28",
                     "superseded_from": "2026-07-01", "version_is_current": false});
    write(
        &f.root
            .join("compilations")
            .join(ON)
            .join("markdown")
            .join(PUBLIC_ID)
            .join("sections.jsonl"),
        &format!("{row}\n"),
    );
    publish(&f);
    assert_eq!(verify(&f).0, 0);
}

/// The public Act's rows under a corpus root or a dated folder.
fn public_rows(root: &Path) -> PathBuf {
    root.join("markdown").join(PUBLIC_ID).join("sections.jsonl")
}

#[test]
fn a_root_row_hiding_a_contact_or_a_name_behind_json_escapes_is_refused() {
    // An unapproved email address, its "@" escaped in the file.
    let f = fixture();
    let row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                     "kind": "section", "text": "Write to alice@example.org."});
    write(
        &public_rows(&f.root),
        &format!("{}\n", row.to_string().replace('@', "\\u0040")),
    );
    refused(&f, "no unapproved contact identifiers");
    assert!(!f.dist().exists());
    // A name in one field and a registration number in another, each escaped.
    let f = fixture();
    let row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                     "heading": "Alice Smith", "kind": "section", "text": "Registration 12345678."});
    let line = row
        .to_string()
        .replace("Alice Smith", "Alice\\u0020Smith")
        .replace("12345678", "1234\\u0035678");
    write(&public_rows(&f.root), &format!("{line}\n"));
    refused(&f, "no row names private individuals");
    assert!(!f.dist().exists());
    // An escaped name beside a registration number written as a JSON number.
    let f = fixture();
    let row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                     "heading": "Alice Smith", "kind": "section", "text": "Registered.", "registration": 12345678});
    let line = row.to_string().replace("Alice Smith", "Alice\\u0020Smith");
    write(&public_rows(&f.root), &format!("{line}\n"));
    refused_keeping_dist(&f, "no row names private individuals");
    // The same email address in a nested value.
    let f = fixture();
    let row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                     "kind": "section", "text": "Write to us.", "notes": [{"to": "alice@example.org"}]});
    write(
        &public_rows(&f.root),
        &format!("{}\n", row.to_string().replace('@', "\\u0040")),
    );
    refused_keeping_dist(&f, "no unapproved contact identifiers");
}

#[test]
fn a_root_row_hiding_a_contact_behind_an_invisible_character_is_refused() {
    // An unapproved email address broken by an escaped zero-width joiner or NUL.
    for invisible in ["\\u200d", "\\u0000"] {
        let f = fixture();
        let row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                         "kind": "section", "text": "Write to alice@example.org."});
        let line = row.to_string().replace(
            "alice@example.org",
            &format!("alice@exa{invisible}mple.org"),
        );
        write(&public_rows(&f.root), &format!("{line}\n"));
        refused(&f, "no unapproved contact identifiers");
        assert!(!f.dist().exists());
    }
}

#[test]
fn a_root_row_is_not_refused_for_a_phone_number_spanning_2_fields() {
    // "Part 13" then "10 20" would read as a 13 number if the fields were joined.
    let f = fixture();
    let row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                     "heading": "Part 13", "kind": "section", "text": "10 20 apply."});
    write(&public_rows(&f.root), &format!("{row}\n"));
    publish(&f);
    assert_eq!(verify(&f).0, 0);
}

#[test]
fn a_listed_title_name_naming_a_person_or_holding_a_contact_is_refused() {
    // A published root title's name holding an unapproved email address.
    let f = fixture();
    rewrite(&f.root.join("sources.json"), |v| {
        v["titles"][0]["name"] = json!("Public Tax Act (write to alice@example.org)");
    });
    refused_keeping_dist(
        &f,
        "title name names a private person or holds an unapproved contact",
    );
    // A left-out root title's name holding a phone number.
    let f = fixture();
    rewrite(&f.build.join("pii_flagged.json"), |v| {
        v[0]["name"] = json!("Private Disciplinary Register, call 0412 345 678");
    });
    refused_keeping_dist(
        &f,
        "title name names a private person or holds an unapproved contact",
    );
    // A dated title's name pairing a person with a registration number.
    let f = with_compilation();
    rewrite(
        &f.root
            .join("compilations")
            .join(ON)
            .join("build")
            .join("manifest_md.json"),
        |v| v[0]["name"] = json!("Jane Smith 12345678"),
    );
    refused_keeping_dist(
        &f,
        "title name names a private person or holds an unapproved contact",
    );
    // A left-out dated title's name holding a phone number.
    let f = with_compilation();
    rewrite(
        &f.root
            .join("compilations")
            .join(ON)
            .join("build")
            .join("manifest_md.json"),
        |v| v[1]["name"] = json!("Private Disciplinary Register, call 0412 345 678"),
    );
    refused_keeping_dist(
        &f,
        "title name names a private person or holds an unapproved contact",
    );
}

#[test]
fn a_listed_title_with_no_rows_is_refused() {
    for empty in ["", "\n \n"] {
        let f = fixture();
        write(&public_rows(&f.root), empty);
        refused_keeping_dist(&f, "listed title C2004A00001 has no rows in sections.jsonl");
        let f = with_compilation();
        write(&public_rows(&f.root.join("compilations").join(ON)), empty);
        refused_keeping_dist(&f, "listed title C2004A00001 has no rows in sections.jsonl");
    }
}

/// One compilation window: its start, and its end unless in force.
fn window(start: &str, end: Option<&str>) -> (String, Option<String>) {
    (start.into(), end.map(Into::into))
}

#[test]
fn windows_may_meet_but_not_overlap() {
    let met = vec![
        window("2026-07-01", None),
        window("2025-03-28", Some("2026-07-01")),
        window("2024-07-01", Some("2025-03-28")),
    ];
    assert!(overlaps("C2004A03348", met).is_empty());
    let inside = vec![
        window("2026-07-01", None),
        window("2025-03-28", Some("2026-07-02")),
    ];
    assert_eq!(
        overlaps("C2004A03348", inside),
        [
            "2 compilations of C2004A03348 overlap: the one from 2026-07-01 starts inside the window of the one from 2025-03-28"
        ]
    );
    // Two compilations from the same start, and one held open while another follows it.
    assert_eq!(
        overlaps(
            "C1",
            vec![
                window("2025-01-01", Some("2025-06-01")),
                window("2025-01-01", Some("2025-03-01"))
            ]
        )
        .len(),
        1
    );
    assert_eq!(
        overlaps(
            "C1",
            vec![
                window("2025-01-01", None),
                window("2025-06-01", Some("2025-09-01"))
            ]
        )
        .len(),
        1
    );
    // An open and a closed window from the same start; test_quick.py holds
    // these cases for `check_windows`.
    assert_eq!(
        overlaps(
            "C1",
            vec![
                window("2025-01-01", Some("2025-03-01")),
                window("2025-01-01", None)
            ]
        )
        .len(),
        1
    );
}

// ---------------------------------------------------------------- rulings

const RULING: &str = "TXR/TR20991/NAT/ATO/00001";
const DETERMINATION: &str = "TXD/TD20991/NAT/ATO/00001";
const LCR: &str = "COG/LCR20991/NAT/ATO/00001";
const RUN: &str = "run-2099-02-01";

/// A fabricated Legal Database page for `docid` that prints the ATO's notice,
/// with `extra` paragraphs after its first.
fn ruling_page(docid: &str, extra: &str) -> String {
    let notice = tax_radar_au::fadden::rulings::NOTICE;
    format!(
        r##"<html><head>
<meta content="{docid}" name="ato.reference.id" />
<meta content="Fabricated document {docid}" name="DC.Title" />
<meta content="ATO Ruling" name="dc.Type.documentType" />
<meta content="2099/01/31" name="dc.Date.Issued" />
</head><body><div id="main-content"><div id="LawBody">
<p><strong>Ruling</strong><a name="H1" id="H1"></a></p>
<p class="indentlevel0"><a name="P1" id="P1"></a>1. A fabricated paragraph.</p>
{extra}
<p class="indentlevel0"><a name="COPYRIGHT" id="COPYRIGHT"></a>Copyright line</p>
<p>{notice}</p>
</div></div></body></html>"##
    )
}

/// Serves each docid's fabricated page; no request leaves the test.
struct Pages(Vec<(String, String)>);

impl Http for Pages {
    fn get(
        &mut self,
        url: &str,
        _limit: Option<usize>,
        _request: &mut Request,
    ) -> Result<Response, Failure> {
        let docid = url.strip_prefix(rulings::BASE_URL).unwrap();
        let (_, page) = self.0.iter().find(|(d, _)| d == docid).unwrap();
        Ok(Response {
            url: url.into(),
            content_type: "text/html; charset=utf-8".into(),
            body: page.clone().into_bytes(),
        })
    }
    fn sleep(&mut self, _seconds: f64) {}
    fn today(&mut self) -> String {
        "2099-02-01".into()
    }
}

/// The rulings stage's run of `pages` under the fixture's `rulings/<RUN>/`.
fn rulings_run(f: &Fixture, pages: Vec<(&str, String)>) -> PathBuf {
    rulings_run_named(f, RUN, pages)
}

/// The rulings stage's run of `pages` under the fixture's `rulings/<name>/`.
fn rulings_run_named(f: &Fixture, name: &str, pages: Vec<(&str, String)>) -> PathBuf {
    rulings_run_at(&f.root.join("rulings").join(name), pages)
}

/// The rulings stage's run of `pages` at `out`.
fn rulings_run_at(out: &Path, pages: Vec<(&str, String)>) -> PathBuf {
    let out = out.to_path_buf();
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let targets: Vec<String> = pages.iter().map(|(d, _)| d.to_string()).collect();
    let mut http = Pages(pages.into_iter().map(|(d, p)| (d.into(), p)).collect());
    let code = rulings::run(
        &mut http,
        &targets,
        &PyPath::new(&out.to_string_lossy()),
        &mut Run::default(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(code, 0);
    out
}

fn sha256_hex(path: &Path) -> String {
    helpers::sha256_hex(&std::fs::read(path).unwrap())
}

/// Whether a hex digest holds a 13 then 4 digits between letters, which reads
/// as a phone number.
fn holds_13_number(hex: &str) -> bool {
    regex::Regex::new(r"(?:^|[a-f])13[0-9]{4}(?:[a-f]|$)")
        .unwrap()
        .is_match(hex)
}

/// Rewrite `rulings/sources.json`'s digests for a run edited after `dist`.
fn relist(dist: &Path) {
    let path = dist.join("rulings").join("sources.json");
    let mut listing = read_json(&path);
    let run = listing["runs"][0]["name"].as_str().unwrap().to_string();
    for file in ["LICENCE-NOTICE.md", "manifest.json", "rulings.jsonl"] {
        let published = dist.join("rulings").join(&run).join(file);
        listing["runs"][0]["files"][file] = json!(sha256_hex(&published));
    }
    std::fs::write(&path, listing.to_string()).unwrap();
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from} not in {}", path.display());
    std::fs::write(path, text.replace(from, to)).unwrap();
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

const RULINGS_CHECKS: [&str; 7] = [
    "rulings holds only the listed runs and their files",
    "rulings files match their listed digests",
    "no rulings file names people or contacts",
    "each rulings run agrees with its manifest",
    "every published ruling is under the ATO notice and not private advice",
    "REMOVED.md lists every ruling left out",
    "licence notice covers the ATO rulings",
];

#[test]
fn a_rulings_run_is_published_with_its_notice_digests_and_checks() {
    let f = fixture();
    let source = rulings_run(
        &f,
        vec![
            (RULING, ruling_page(RULING, "")),
            (LCR, ruling_page(LCR, "")),
        ],
    );
    let dist = publish(&f);
    let published = dist.join("rulings").join(RUN);
    let mut files: Vec<String> = std::fs::read_dir(&published)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    // The raw pages, with the ATO site's unscanned header and footer, stay behind.
    assert_eq!(
        files,
        ["LICENCE-NOTICE.md", "manifest.json", "rulings.jsonl"]
    );
    assert_eq!(
        std::fs::read(published.join("rulings.jsonl")).unwrap(),
        std::fs::read(source.join("rulings.jsonl")).unwrap()
    );
    let manifest = read_json(&published.join("manifest.json"));
    assert_eq!(manifest, read_json(&source.join("manifest.json")));
    let families: Vec<&str> = manifest["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["family"].as_str().unwrap())
        .collect();
    assert_eq!(families, ["Taxation Ruling", "Law Companion Ruling"]);
    let listing = read_json(&dist.join("rulings").join("sources.json"));
    assert_eq!(listing["runs"][0]["name"], RUN);
    assert_eq!(listing["runs"][0]["rows"], 2);
    for file in &files {
        assert_eq!(
            listing["runs"][0]["files"][file],
            sha256_hex(&published.join(file))
        );
    }
    let notice = flat(&std::fs::read_to_string(dist.join("LICENCE-NOTICE.md")).unwrap());
    for needed in [
        "## ATO rulings",
        rulings::NOTICE,
        "https://www.ato.gov.au/about-ato/using-our-website/copyright-notice",
    ] {
        assert!(notice.contains(&flat(needed)), "{needed}");
    }
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
    for label in RULINGS_CHECKS {
        assert_eq!(status(&out, label), "PASS", "{label}");
    }
    // A row changed after publication no longer matches its listed digest.
    edit(
        &published.join("rulings.jsonl"),
        "A fabricated paragraph.",
        "An edited paragraph.",
    );
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        status(&out, "rulings files match their listed digests"),
        "FAIL"
    );
}

#[test]
fn a_ruling_holding_a_contact_stops_the_distribution_and_fails_the_verifier() {
    let f = fixture();
    let source = rulings_run(&f, vec![(RULING, ruling_page(RULING, ""))]);
    let rows = source.join("rulings.jsonl");
    // The stage scans what it captures; this contact came later, behind a JSON escape.
    // A backslash (code point 92) then `u0040`: JSON's escape for `@`.
    let hidden = &format!("Write to rulings{}u0040example.com.au.", char::from(92u8));
    edit(&rows, "A fabricated paragraph.", hidden);
    let (code, _, err) = stage(&f, "dist");
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("holds a contact"), "{err}");
    assert!(!f.dist().exists());

    edit(&rows, hidden, "A fabricated paragraph.");
    let dist = publish(&f);
    let published = dist.join("rulings").join(RUN).join("rulings.jsonl");
    edit(&published, "A fabricated paragraph.", "Call 02 6216 1111.");
    relist(&dist);
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        status(&out, "no rulings file names people or contacts"),
        "FAIL"
    );
    assert_eq!(
        status(&out, "rulings files match their listed digests"),
        "PASS"
    );
}

#[test]
fn a_run_notice_edited_by_hand_is_not_published() {
    let f = fixture();
    let source = rulings_run(&f, vec![(RULING, ruling_page(RULING, ""))]);
    let claim = "The ATO endorses this corpus.";
    let notice = source.join("LICENCE-NOTICE.md");
    let original = std::fs::read_to_string(&notice).unwrap();
    edit(
        &notice,
        "relied on by anyone.",
        &format!("relied on by anyone. {claim}"),
    );
    let dist = publish(&f);
    let published = dist.join("rulings").join(RUN).join("LICENCE-NOTICE.md");
    assert_eq!(std::fs::read_to_string(&published).unwrap(), original);
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");

    edit(
        &published,
        "relied on by anyone.",
        &format!("relied on by anyone. {claim}"),
    );
    relist(&dist);
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        status(&out, "each rulings run agrees with its manifest"),
        "FAIL"
    );
}

#[test]
fn the_verifier_fails_on_a_changed_catalogue_or_a_missing_rulings_folder() {
    let published = || {
        let f = fixture();
        rulings_run(&f, vec![(RULING, ruling_page(RULING, ""))]);
        let dist = publish(&f);
        (f, dist.join("rulings"))
    };
    // sources.json carries no digest of its own: its capture date must match the manifest.
    let (f, rulings) = published();
    let path = rulings.join("sources.json");
    let mut listing = read_json(&path);
    listing["runs"][0]["fetched_on"] = json!("2099-01-01");
    std::fs::write(&path, listing.to_string()).unwrap();
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        status(&out, "each rulings run agrees with its manifest"),
        "FAIL"
    );

    // A distribution whose notice declares rulings but whose rulings folder is gone.
    let (f, rulings) = published();
    std::fs::remove_dir_all(&rulings).unwrap();
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    let label = "rulings holds only the listed runs and their files";
    assert_eq!(status(&out, label), "FAIL");

    // An empty catalogue with its run removed.
    let (f, rulings) = published();
    std::fs::remove_dir_all(rulings.join(RUN)).unwrap();
    let path = rulings.join("sources.json");
    let mut listing = read_json(&path);
    listing["runs"] = json!([]);
    std::fs::write(&path, listing.to_string()).unwrap();
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(status(&out, label), "FAIL");
}

/// A published run holding an edited version of private advice, which `dist`
/// leaves out, and a document the stage left out with a reason spanning 2 lines.
fn published_with_a_stage_exclusion() -> (Fixture, PathBuf) {
    let f = fixture();
    let advice = "EV/1099000000001";
    let pages = vec![
        (RULING, ruling_page(RULING, "")),
        (advice, ruling_page(advice, "")),
    ];
    let source = rulings_run(&f, pages);
    let path = source.join("manifest.json");
    let mut manifest = read_json(&path);
    manifest["excluded"].as_array_mut().unwrap().push(json!({
        "docid": DETERMINATION, "reason": "HTTP 404\nnot found | gone"
    }));
    std::fs::write(&path, manifest.to_string()).unwrap();
    let dist = publish(&f);
    (f, dist)
}

#[test]
fn what_the_stage_left_out_is_listed_with_what_dist_left_out() {
    let (f, dist) = published_with_a_stage_exclusion();
    let removed = std::fs::read_to_string(dist.join("REMOVED.md")).unwrap();
    let row = format!(r"| {RUN} | {DETERMINATION} | HTTP 404 not found \| gone |");
    assert!(removed.lines().any(|l| l == row), "{removed}");
    let listing = read_json(&dist.join("rulings").join("sources.json"));
    assert_eq!(listing["runs"][0]["left_out"].as_array().unwrap().len(), 2);
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn the_verifier_rebuilds_the_catalogue_from_the_run() {
    let mut passed = Vec::new();
    for tamper in [
        "an entry dropped from left_out",
        "a digest for a file the run lacks",
        "a changed reuse notice",
        "the run listed twice",
    ] {
        let (f, dist) = published_with_a_stage_exclusion();
        let path = dist.join("rulings").join("sources.json");
        let mut listing = read_json(&path);
        let (runs, run) = (&mut listing["runs"], 0);
        match tamper {
            "an entry dropped from left_out" => {
                runs[run]["left_out"].as_array_mut().unwrap().remove(0);
            }
            "a digest for a file the run lacks" => runs[run]["files"]["raw.html"] = json!("00"),
            "the run listed twice" => {
                let copy = runs[run].clone();
                runs.as_array_mut().unwrap().push(copy);
            }
            _ => listing["reuse_notice"] = json!("Free to use; endorsed by the ATO."),
        }
        std::fs::write(&path, listing.to_string()).unwrap();
        let (code, out) = verify(&f);
        let label = if tamper.starts_with("the run") || tamper.contains("notice") {
            "rulings holds only the listed runs and their files"
        } else {
            "each rulings run agrees with its manifest"
        };
        if code != 1 || status(&out, label) != "FAIL" {
            passed.push(tamper);
        }
    }
    assert!(passed.is_empty(), "dist_verify passed after {passed:?}");
}

#[test]
fn removed_md_must_hold_each_left_out_row() {
    // The same document left out of 2 runs needs 2 rows.
    let f = fixture();
    let advice = "EV/1099000000001";
    for run in ["run-a", "run-b"] {
        let pages = vec![
            (RULING, ruling_page(RULING, "")),
            (advice, ruling_page(advice, "")),
        ];
        rulings_run_named(&f, run, pages);
    }
    let dist = publish(&f);
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
    let path = dist.join("REMOVED.md");
    let removed = std::fs::read_to_string(&path).unwrap();
    let row = format!("| run-b | {advice} |");
    let kept: Vec<&str> = removed.lines().filter(|l| !l.starts_with(&row)).collect();
    assert_eq!(kept.len() + 1, removed.lines().count());
    std::fs::write(&path, kept.join("\n") + "\n").unwrap();
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        status(&out, "REMOVED.md lists every ruling left out"),
        "FAIL"
    );
}

#[test]
fn a_ruling_hiding_a_contact_behind_an_invisible_character_stops_the_distribution() {
    // An email address broken by an escaped zero-width joiner or NUL, added
    // after the stage scanned the run.
    for invisible in ["\\u200d", "\\u0000"] {
        let f = fixture();
        let source = rulings_run(&f, vec![(RULING, ruling_page(RULING, ""))]);
        edit(
            &source.join("rulings.jsonl"),
            "A fabricated paragraph.",
            &format!("Write to alice@exa{invisible}mple.org."),
        );
        let (code, _, err) = stage(&f, "dist");
        assert_eq!(code, 1, "{invisible}: {err}");
        assert!(err.contains("holds a contact"), "{err}");
        assert!(!f.dist().exists());
    }
}

#[test]
fn no_allowlist_entry_approves_a_contact_in_a_ruling() {
    // A run named like a title the allowlist approves a phone number for.
    let f = fixture();
    let title = "C2099A00001";
    let contact = "Call 02 6216 1111.";
    let (kind, digest) = tax_radar_au::fadden::pii::contact_fingerprints(contact)
        .pop()
        .unwrap();
    let policy_path = f.build.join("pii_contact_allowlist.json");
    let mut policy = read_json(&policy_path);
    policy["entries"].as_array_mut().unwrap().push(json!({
        "kind": kind, "sha256": digest, "register_id": title,
        "reason": "Fabricated organisational contact"
    }));
    std::fs::write(&policy_path, policy.to_string()).unwrap();
    let source = rulings_run_named(&f, title, vec![(RULING, ruling_page(RULING, ""))]);
    // In the manifest only, where no row carries it.
    let manifest = source.join("manifest.json");
    edit(
        &manifest,
        "\"ATO Ruling\"",
        &format!("\"ATO Ruling. {contact}\""),
    );
    let (code, _, err) = stage(&f, "dist");
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("holds a contact"), "{err}");
    assert!(!f.dist().exists());

    edit(
        &manifest,
        &format!("\"ATO Ruling. {contact}\""),
        "\"ATO Ruling\"",
    );
    let dist = publish(&f);
    let published = dist.join("rulings").join(title).join("rulings.jsonl");
    edit(&published, "A fabricated paragraph.", contact);
    relist(&dist);
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        status(&out, "no rulings file names people or contacts"),
        "FAIL"
    );
}

/// Publishes a run of `page` and verifies it, returning its published manifest's
/// one document.
fn published_document(page: String) -> Value {
    let f = fixture();
    rulings_run(&f, vec![(RULING, page)]);
    let dist = publish(&f);
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        status(&out, "no rulings file names people or contacts"),
        "PASS"
    );
    let manifest = dist.join("rulings").join(RUN).join("manifest.json");
    read_json(&manifest)["documents"][0].clone()
}

#[test]
fn a_page_whose_byte_count_reads_as_a_13_number_is_published() {
    // 134620 matches the 13 xx xx phone pattern.
    let base = ruling_page(RULING, "<!---->").len();
    let page = ruling_page(RULING, &format!("<!--{}-->", "x".repeat(134_620 - base)));
    assert_eq!(published_document(page)["bytes"], 134_620);
}

#[test]
fn a_page_whose_digest_holds_a_13_number_is_published() {
    let page = (0..)
        .map(|n| ruling_page(RULING, &format!("<!-- {n} -->")))
        .find(|page| holds_13_number(&helpers::sha256_hex(page.as_bytes())))
        .unwrap();
    let document = published_document(page.clone());
    assert_eq!(document["sha256"], helpers::sha256_hex(page.as_bytes()));
}

#[test]
fn a_run_file_whose_digest_holds_a_13_number_is_published() {
    // `dist` publishes the run's rows byte for byte, so their digest is known first.
    let scratch = tempfile::tempdir().unwrap();
    let page = (0..)
        .map(|n| ruling_page(RULING, &format!("<!-- {n} -->")))
        .enumerate()
        .find(|(n, page)| {
            let out = rulings_run_at(
                &scratch.path().join(n.to_string()),
                vec![(RULING, page.clone())],
            );
            holds_13_number(&sha256_hex(&out.join("rulings.jsonl")))
        })
        .unwrap()
        .1;
    let f = fixture();
    rulings_run(&f, vec![(RULING, page)]);
    let dist = publish(&f);
    let listing = read_json(&dist.join("rulings").join("sources.json"));
    let digest = listing["runs"][0]["files"]["rulings.jsonl"]
        .as_str()
        .unwrap();
    assert!(holds_13_number(digest), "{digest}");
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        status(&out, "no rulings file names people or contacts"),
        "PASS"
    );
}

/// The 2 ways a JSON file can hold text its decoded value does not: an earlier
/// value of a repeated member, and anything after the value.
const HIDDEN: [&str; 2] = ["repeated member", "trailing content"];

/// Hide a contact in `path`, a run's rows or manifest, as `how` says.
fn hide_contact(path: &Path, how: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    let rows = path.ends_with("rulings.jsonl");
    let hidden = match (how, rows) {
        ("repeated member", true) => text.replacen(
            "\"text\": \"",
            "\"text\": \"Call 13 46 20.\", \"text\": \"",
            1,
        ),
        ("repeated member", false) => text.replacen(
            "\"document_type\": \"",
            "\"document_type\": \"Call 13 46 20.\", \"document_type\": \"",
            1,
        ),
        (_, true) => text.replacen("}\n", "} \"Call 13 46 20.\"\n", 1),
        (_, false) => format!("{text}\"Call 13 46 20.\"\n"),
    };
    assert_ne!(hidden, text, "{how}");
    std::fs::write(path, hidden).unwrap();
}

#[test]
fn a_contact_in_a_repeated_member_or_after_the_json_is_refused() {
    for how in HIDDEN {
        for file in ["rulings.jsonl", "manifest.json"] {
            let f = fixture();
            let source = rulings_run(&f, vec![(RULING, ruling_page(RULING, ""))]);
            let original = std::fs::read(source.join(file)).unwrap();
            hide_contact(&source.join(file), how);
            let (code, _, err) = stage(&f, "dist");
            if (how, file) == ("repeated member", "manifest.json") {
                // `dist` writes the manifest afresh from its decoded value, so
                // the earlier value is not published.
                assert_eq!(code, 0, "{err}");
                let published = f.dist().join("rulings").join(RUN).join(file);
                let text = std::fs::read_to_string(published).unwrap();
                assert!(!text.contains("13 46 20"), "{text}");
                std::fs::remove_dir_all(f.dist()).unwrap();
            } else {
                // Trailing content is refused by the run's structural check,
                // before the privacy scan; a repeated row member, by the scan.
                assert_eq!(code, 1, "{how} in {file}: {err}");
                assert!(!f.dist().exists(), "{how} in {file}");
            }
            if (how, file) == ("repeated member", "rulings.jsonl") {
                assert!(
                    err.contains("rulings.jsonl names a private person"),
                    "{err}"
                );
            }

            std::fs::write(source.join(file), original).unwrap();
            let dist = publish(&f);
            hide_contact(&dist.join("rulings").join(RUN).join(file), how);
            relist(&dist);
            let (code, out) = verify(&f);
            assert_eq!(code, 1, "{how} in {file}: {out}");
            assert_eq!(
                status(&out, "no rulings file names people or contacts"),
                "FAIL",
                "{how} in {file}"
            );
        }
    }
}

#[test]
fn text_and_unknown_keys_in_a_manifest_are_still_scanned() {
    type Change = fn(&mut Value);
    // Digest-shaped, with a 13 number in it.
    const HEX: &str = "a134620baaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let cases: [(&str, Change); 9] = [
        ("phone", |d| d["document_type"] = json!("Call 13 46 20.")),
        ("email", |d| {
            d["document_type"] = json!("Write to alice@example.org.")
        }),
        ("person", |d| {
            d["document_type"] = json!("Ruling for Jane Citizen, registration 12345678");
        }),
        ("unknown key", |d| d["page_count"] = json!(134_620)),
        ("count key holding text", |d| d["bytes"] = json!("13 46 20")),
        // The stage never writes a negative count.
        ("negative count", |d| d["bytes"] = json!(-134_620)),
        // A count or digest key away from where the stage writes one.
        ("nested count", |d| {
            d["metadata"] = json!({"bytes": 134_620})
        }),
        ("nested digest", |d| d["metadata"] = json!({"sha256": HEX})),
        ("run file name outside files", |d| {
            d["manifest.json"] = json!(HEX)
        }),
    ];
    let change = |path: &Path, change: Change| {
        let mut manifest = read_json(path);
        change(&mut manifest["documents"][0]);
        std::fs::write(path, manifest.to_string()).unwrap();
    };
    for (label, case) in cases {
        let f = fixture();
        let source = rulings_run(&f, vec![(RULING, ruling_page(RULING, ""))]);
        let manifest = source.join("manifest.json");
        let original = std::fs::read(&manifest).unwrap();
        change(&manifest, case);
        let (code, _, err) = stage(&f, "dist");
        assert_eq!(code, 1, "{label}: {err}");
        assert!(
            err.contains("manifest.json names a private person"),
            "{label}: {err}"
        );
        assert!(!f.dist().exists(), "{label}");

        std::fs::write(&manifest, original).unwrap();
        let dist = publish(&f);
        change(&dist.join("rulings").join(RUN).join("manifest.json"), case);
        relist(&dist);
        let (code, out) = verify(&f);
        assert_eq!(code, 1, "{label}: {out}");
        assert_eq!(
            status(&out, "no rulings file names people or contacts"),
            "FAIL",
            "{label}"
        );
    }
}

/// A run folder name the rulings reader refuses, such as one ending in a line
/// break, stops `dist`.
#[cfg(unix)]
#[test]
fn a_run_name_ending_in_a_line_break_is_refused() {
    let f = fixture();
    rulings_run_named(&f, "run\n", vec![(RULING, ruling_page(RULING, ""))]);
    let (code, _, err) = stage(&f, "dist");
    assert_eq!(code, 1, "{err}");
    assert!(
        err.contains("is not a run directory the rulings reader accepts"),
        "{err}"
    );
    assert!(!f.dist().exists());
}

#[test]
fn documents_the_ato_notice_does_not_cover_are_left_out_and_listed() {
    let f = fixture();
    let marked = ruling_page(
        RULING,
        r#"<p class="indentlevel0"><a name="P2" id="P2"></a>2. Table 1 is &#169; Example Standards Body 2099, reproduced with permission.</p>"#,
    );
    let mislabelled = "PRR/PR20991/NAT/ATO/00001";
    let unnoticed = "CLR/CR20991/NAT/ATO/00001";
    let advice = "EV/1099000000001";
    let marked_up = "TXD/TD20994/NAT/ATO/00001";
    // A page that only links to a copyright page, which the stage accepts.
    let linked = "TXD/TD20992/NAT/ATO/00001";
    let linked_page = ruling_page(linked, "")
        .replace(rulings::NOTICE, "")
        .replace(
            "</head>",
            r#"<meta content="http://www.ato.gov.au/content/corporate/about_this_site.htm#copyright" name="dc.Rights" /></head>"#,
        );
    let source = rulings_run(
        &f,
        vec![
            (RULING, marked),
            (DETERMINATION, ruling_page(DETERMINATION, "")),
            (mislabelled, ruling_page(mislabelled, "")),
            (unnoticed, ruling_page(unnoticed, "")),
            (advice, ruling_page(advice, "")),
            (linked, linked_page),
            (marked_up, ruling_page(marked_up, "")),
            (LCR, ruling_page(LCR, "")),
        ],
    );
    // The stage refuses a title with markup; a run it wrote before it did can hold one.
    for file in ["manifest.json", "rulings.jsonl"] {
        let title = format!("Fabricated document {marked_up}");
        edit(&source.join(file), &title, "Fabricated <HP1>document</HP1>");
    }
    // The stage refuses a court judgment and labels each document by its docid;
    // a run edited by hand can still hold a judgment or a wrong label.
    let judgment = "JUD/2099ATC20-001";
    for file in ["manifest.json", "rulings.jsonl"] {
        edit(&source.join(file), DETERMINATION, judgment);
        edit(&source.join(file), "Product Ruling", "Class Ruling");
    }
    // A manifest that records no notice for a document.
    let manifest_path = source.join("manifest.json");
    let mut manifest = read_json(&manifest_path);
    for document in manifest["documents"].as_array_mut().unwrap() {
        if document["docid"] == unnoticed {
            document.as_object_mut().unwrap().remove("licence_basis");
        }
    }
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let dist = publish(&f);
    let published = dist.join("rulings").join(RUN);
    let manifest = read_json(&published.join("manifest.json"));
    let kept: Vec<&str> = manifest["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["docid"].as_str().unwrap())
        .collect();
    assert_eq!(kept, [LCR]);
    assert_eq!(manifest["rows"], 1);
    let rows = std::fs::read_to_string(published.join("rulings.jsonl")).unwrap();
    assert_eq!(rows.lines().count(), 1);
    assert!(rows.contains(LCR) && !rows.contains("Example Standards Body"));
    let reasons: Vec<(String, String)> = manifest["excluded"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["docid"].as_str().unwrap().into(),
                e["reason"].as_str().unwrap().into(),
            )
        })
        .collect();
    let reason = |docid: &str| {
        let found: Vec<&str> = reasons
            .iter()
            .filter(|(d, _)| d == docid)
            .map(|(_, r)| r.as_str())
            .collect();
        assert_eq!(found.len(), 1, "{docid}: {reasons:?}");
        found[0].to_string()
    };
    assert_eq!(reasons.len(), 7, "{reasons:?}");
    assert!(reason(marked_up).contains("its title holds markup"));
    assert!(reason(RULING).contains("copyright notice of its own"));
    assert!(reason(judgment).contains("not an ATO-authored"));
    assert!(reason(mislabelled).contains("labelled \"Class Ruling\""));
    for docid in [unnoticed, linked] {
        assert!(reason(docid).contains("did not print the ATO's reuse notice"));
    }
    assert!(reason(advice).contains("edited version of private advice"));
    let listing = read_json(&dist.join("rulings").join("sources.json"));
    assert_eq!(listing["runs"][0]["left_out"].as_array().unwrap().len(), 7);
    let removed = std::fs::read_to_string(dist.join("REMOVED.md")).unwrap();
    assert!(removed.contains("## ATO rulings left out"));
    for docid in [
        RULING,
        judgment,
        mislabelled,
        unnoticed,
        advice,
        linked,
        marked_up,
    ] {
        assert!(removed.contains(docid), "{docid}");
    }
    let (code, out) = verify(&f);
    assert_eq!(code, 0, "{out}");

    // A label its docid contradicts (a Law Companion Ruling captured before the
    // stage told them apart) fails the verifier.
    for file in ["manifest.json", "rulings.jsonl"] {
        edit(
            &published.join(file),
            "Law Companion Ruling",
            "Practical Compliance Guideline",
        );
    }
    relist(&dist);
    let (code, out) = verify(&f);
    assert_eq!(code, 1, "{out}");
    assert_eq!(
        status(
            &out,
            "every published ruling is under the ATO notice and not private advice"
        ),
        "FAIL"
    );
}

// ------------------------------------------- rates index and REMOVED.md edges

fn rates_md(rows: &[Value]) -> Result<String, String> {
    let records: Vec<Json> = rows.iter().map(pyjson_value).collect();
    dist::render_rates_markdown(&records)
        .map(|md| points(&md))
        .map_err(|e| format!("{}: {e}", e.class()))
}

/// A public rate row with `changes` applied over it.
fn rate_row(changes: Value) -> Value {
    let mut row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": "Act", "section": "1",
                         "heading": "Public rate", "topic": "income tax rates", "kind": "rate",
                         "amounts": ["10%"], "content": "The public rate is 10%."});
    for (key, value) in changes.as_object().unwrap() {
        row[key] = value.clone();
    }
    row
}

#[test]
fn rate_amounts_join_as_python_joins_each_iterable() {
    let md = rates_md(&[
        rate_row(json!({"amounts": {"5%": 1, "6%": 2}})),
        rate_row(json!({"amounts": "7%"})),
        rate_row(json!({"register_id": ""})),
    ])
    .unwrap();
    assert!(md.contains("| rate | 5%, 6% |"), "{md}");
    assert!(md.contains("| rate | 7, % |"), "{md}");
    // A row with no register id is counted as an entry, not as a title.
    assert!(md.contains("3 entries across 1 titles."), "{md}");
    for (amounts, message) in [
        (json!(5), "TypeError: can only join an iterable"),
        (
            json!(["5%", 1]),
            "TypeError: sequence item 1: expected str instance, int found",
        ),
    ] {
        assert_eq!(
            rates_md(&[rate_row(json!({ "amounts": amounts }))]),
            Err(message.to_string())
        );
    }
}

#[test]
fn rate_rows_python_cannot_index_raise_its_type_errors() {
    assert_eq!(
        rates_md(&[rate_row(json!({"register_id": [PUBLIC_ID]}))]),
        Err("TypeError: cannot use 'list' as a set element (unhashable type: 'list')".into())
    );
    assert_eq!(
        rates_md(&[rate_row(json!({"topic": 5}))]),
        Err("TypeError: can only concatenate str (not \"int\") to str".into())
    );
    // `"\n".join(md)` names the first non-str table body once all is built.
    let table = |content: Value| rate_row(json!({"kind": "table", "content": content}));
    let error =
        rates_md(&[table(json!(5)), table(json!(["x"])), table(json!("| a |"))]).unwrap_err();
    assert!(
        error.starts_with("TypeError: sequence item ")
            && error.ends_with(": expected str instance, int found"),
        "{error}"
    );
}

fn edit_json(path: &Path, change: impl FnOnce(&mut Value)) {
    let mut value = read_json(path);
    change(&mut value);
    std::fs::write(path, value.to_string()).unwrap();
}

#[test]
fn a_row_collection_python_cannot_count_is_its_type_error() {
    let f = fixture();
    let marker = with_existing_dist(&f);
    let row = json!({"register_id": PUBLIC_ID, "act": PUBLIC_NAME, "collection": ["Act"], "section": "1",
                     "heading": "Public rate", "kind": "section", "text": "The public rate is 10%."});
    write(
        &f.root
            .join("markdown")
            .join(PUBLIC_ID)
            .join("sections.jsonl"),
        &format!("{row}\n"),
    );
    assert_eq!(
        publish_in_process(&f),
        Err("TypeError: cannot use 'list' as a dict key (unhashable type: 'list')".into())
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_rate_register_id_python_cannot_hash_is_its_type_error() {
    let f = fixture();
    let row = rate_row(json!({"register_id": [PUBLIC_ID]}));
    write(
        &f.root.join("rates").join("rates.jsonl"),
        &format!("{row}\n"),
    );
    assert_eq!(
        publish_in_process(&f),
        Err("TypeError: cannot use 'list' as a set element (unhashable type: 'list')".into())
    );
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn a_rate_row_holding_a_lone_surrogate_stops_after_the_rows_before_it() {
    let f = fixture();
    let good = rate_row(json!({}));
    let bad = r#"{"register_id": "C2004A00001", "act": "Public Tax Act", "heading": "\ud800"}"#;
    write(
        &f.root.join("rates").join("rates.jsonl"),
        &format!("{good}\n{bad}\n"),
    );
    let error = publish_in_process(&f).unwrap_err();
    assert!(
        error.starts_with("UnicodeEncodeError: 'utf-8' codec can't encode character '\\ud800'"),
        "{error}"
    );
    assert!(managed_paths(&f).is_empty());
}

#[test]
fn sources_without_the_optional_title_lists_publish() {
    let f = fixture();
    edit_json(&f.root.join("sources.json"), |sources| {
        let sources = sources.as_object_mut().unwrap();
        sources.remove("titles_without_epub");
        sources.remove("titles_not_current_version");
    });
    let shipped = read_json(&publish(&f).join("sources.json"));
    assert_eq!(shipped["titles_without_epub"], json!([]));
    assert_eq!(shipped["titles_not_current_version"], json!([]));
}

fn flag(changes: Value) -> Value {
    let mut entry = json!({"register_id": PRIVATE_ID, "name": PRIVATE_NAME, "rows_total": 1,
                           "rows_flagged": 1, "names_est": 3, "words": 3});
    for (key, value) in changes.as_object().unwrap() {
        entry[key] = value.clone();
    }
    entry
}

#[test]
fn a_title_flagged_twice_is_listed_once_from_its_last_entry() {
    let f = fixture();
    let entries = json!([
        flag(json!({})),
        flag(json!({"names_est": true, "rows_total": 2.9}))
    ]);
    write(&f.build.join("pii_flagged.json"), &entries.to_string());
    let removed = std::fs::read_to_string(publish(&f).join("REMOVED.md")).unwrap();
    let row = format!(
        "| [{PRIVATE_ID}](https://www.legislation.gov.au/{PRIVATE_ID}/latest/text) | 2 | {PRIVATE_NAME} |"
    );
    assert_eq!(removed.matches(&row).count(), 1, "{removed}");
}

#[test]
fn flagged_counts_python_cannot_format_raise_its_errors() {
    for (text, message) in [
        (
            r#""names_est": "3""#,
            "TypeError: bad operand type for unary -: 'str'",
        ),
        (r#""names_est": 2.5, "rows_total": true"#, ""),
        (
            r#""rows_total": NaN"#,
            "ValueError: cannot convert float NaN to integer",
        ),
        (
            r#""rows_total": -Infinity"#,
            "OverflowError: cannot convert float infinity to integer",
        ),
        (
            r#""rows_total": "1""#,
            "TypeError: format argument 3: %d requires a real number, not str",
        ),
    ] {
        let f = fixture();
        let entry = format!(
            r#"[{{"register_id": "{PRIVATE_ID}", "name": "{PRIVATE_NAME}", "rows_total": 1, "rows_flagged": 1, "names_est": 3, "words": 3, {text}}}]"#
        );
        write(&f.build.join("pii_flagged.json"), &entry);
        let outcome = publish_in_process(&f);
        if message.is_empty() {
            assert_eq!(outcome, Ok(()), "{text}");
            let removed = std::fs::read_to_string(f.dist().join("REMOVED.md")).unwrap();
            assert!(
                removed.contains(" | 1 | Private Disciplinary Register |"),
                "{removed}"
            );
        } else {
            assert_eq!(outcome, Err(message.to_string()), "{text}");
            assert!(managed_paths(&f).is_empty());
        }
    }
}

#[test]
fn a_restricted_standard_listed_twice_is_excluded_once() {
    let f = fixture();
    let standard = "F2015L01601";
    edit_json(&f.root.join("sources.json"), |sources| {
        let mut title = sources["titles"][0].clone();
        title["register_id"] = json!(standard);
        for name in ["AASB 112 - first listing", "AASB 112 - last listing"] {
            title["name"] = json!(name);
            sources["titles"]
                .as_array_mut()
                .unwrap()
                .push(title.clone());
        }
    });
    let readme = f.root.join("README.md");
    let text = std::fs::read_to_string(&readme)
        .unwrap()
        .replace("2 in-force principal titles", "4 in-force principal titles");
    std::fs::write(&readme, text).unwrap();
    let shipped = read_json(&publish(&f).join("sources.json"));
    let excluded: Vec<&Value> = shipped["excluded_titles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["register_id"] == standard)
        .collect();
    assert_eq!(
        excluded,
        [
            &json!({"register_id": standard, "name": "AASB 112 - last listing",
                  "reason": "restrictive copyright notice; see REMOVED.md"})
        ]
    );
}

#[test]
fn a_compilations_entry_that_is_not_a_directory_is_refused() {
    let f = fixture();
    write(&f.root.join("compilations"), "not a folder\n");
    assert_eq!(
        publish_in_process(&f),
        Err("RuntimeError: compilations is not a real directory".into())
    );
    let f = fixture();
    write(
        &f.root.join("compilations").join("2026-01-01"),
        "not a folder\n",
    );
    assert_eq!(
        publish_in_process(&f),
        Err("RuntimeError: compilations/2026-01-01 is not a directory".into())
    );
    assert!(managed_paths(&f).is_empty());
}

/// Python's `shutil.copytree` collects each failed entry into one
/// `shutil.Error`: a file it cannot read, a pipe, and a nested directory's own
/// failures, including one it cannot list.
#[cfg(unix)]
#[test]
fn copy_failures_are_collected_into_one_shutil_error() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    let marker = with_existing_dist(&f);
    let title = f.root.join("markdown").join(PUBLIC_ID);
    let shown = title.clone();
    dist::set_preflight_hook(move || {
        let locked = |path: &Path, mode| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        let md = shown.join(format!("{PUBLIC_ID}.md"));
        locked(&md, 0o000);
        let pipe = std::ffi::CString::new(s(&shown.join("pipe"))).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        let nested = shown.join("nested");
        std::fs::create_dir(&nested).unwrap();
        std::fs::write(nested.join("note.md"), "note\n").unwrap();
        locked(&nested.join("note.md"), 0o000);
        let closed = nested.join("closed");
        std::fs::create_dir(&closed).unwrap();
        locked(&closed, 0o000);
    });
    let error = publish_in_process(&f).unwrap_err();
    dist::set_preflight_hook(|| {});
    for path in [
        title.join(format!("{PUBLIC_ID}.md")),
        title.join("nested").join("note.md"),
        title.join("nested").join("closed"),
    ] {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert!(error.starts_with("shutil.Error: [("), "{error}");
    for needle in [
        format!("{PUBLIC_ID}.md', \"[Errno 13] Permission denied: "),
        "note.md', \"[Errno 13] Permission denied: ".to_string(),
        "closed'".to_string(),
        "pipe` is a named pipe".to_string(),
    ] {
        assert!(error.contains(&needle), "{error} lacks {needle}");
    }
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "keep me");
    assert!(managed_paths(&f).is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn copyxattr_copies_and_ignores_unsupported_target_on_ext4() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = dir.path().join("src");
    let dst = dir.path().join("dst");
    std::fs::write(&src, "x").unwrap();
    std::fs::write(&dst, "x").unwrap();
    let csrc = std::ffi::CString::new(s(&src)).unwrap();
    let key = std::ffi::CString::new("user.pgcov").unwrap();
    // SAFETY: NUL-terminated path and key, valid 1-byte value slice.
    let rc = unsafe { libc::setxattr(csrc.as_ptr(), key.as_ptr(), b"1".as_ptr().cast(), 1, 0) };
    if rc == 0 {
        dist::copyxattr(&s(&src), &s(&dst)).unwrap();
        dist::copyxattr(&s(&src), "/dev/null").unwrap();
    }
}

#[test]
fn a_rulings_row_split_only_by_a_form_feed_is_refused() {
    let f = fixture();
    let source = rulings_run(
        &f,
        vec![
            (RULING, ruling_page(RULING, "")),
            (LCR, ruling_page(LCR, "")),
        ],
    );
    let path = source.join("rulings.jsonl");
    let text = std::fs::read_to_string(&path).unwrap();
    // The run check splits lines as Python does; the copy splits only at newlines.
    std::fs::write(&path, text.replacen('\n', "\u{c}", 1)).unwrap();
    let error = publish_in_process(&f).unwrap_err();
    assert!(error.contains("Extra data"), "{error}");
}

#[test]
fn a_distribution_without_excluded_titles_is_still_checked() {
    let f = fixture();
    let dist = publish(&f);
    edit_json(&dist.join("sources.json"), |sources| {
        sources.as_object_mut().unwrap().remove("excluded_titles");
    });
    let (_, out) = verify(&f);
    assert!(out.contains("PASS"), "{out}");
}

#[test]
fn distribution_readme_replaces_legislation_only_only_when_rulings_ship() {
    let original = "**Legislation only.** No ATO rulings, determinations or practice statements, no\n\
        case law, no explanatory memoranda. Figures the ATO computes rather than\n\
        Parliament enacts are therefore absent: the FBT gross-up factors, the Division\n\
        7A benchmark rate and the indexed superannuation caps among them. The Acts and\n\
        instruments give you the formula; the ATO publishes the result.\n";
    let f_plain = fixture();
    let readme_plain = std::fs::read_to_string(f_plain.root.join("README.md")).unwrap();
    write(
        &f_plain.root.join("README.md"),
        &format!("{readme_plain}\n{original}"),
    );
    let plain_dist = publish(&f_plain);
    let plain_out = std::fs::read_to_string(plain_dist.join("README.md")).unwrap();
    assert!(plain_out.contains("**Legislation only.**"), "{plain_out}");
    assert!(!plain_out.contains("`rulings/` carries"), "{plain_out}");

    let f_rulings = fixture();
    let readme_rulings = std::fs::read_to_string(f_rulings.root.join("README.md")).unwrap();
    write(
        &f_rulings.root.join("README.md"),
        &format!("{readme_rulings}\n{original}"),
    );
    rulings_run(
        &f_rulings,
        vec![
            (RULING, ruling_page(RULING, "")),
            (LCR, ruling_page(LCR, "")),
        ],
    );
    let rulings_dist = publish(&f_rulings);
    let rulings_out = std::fs::read_to_string(rulings_dist.join("README.md")).unwrap();
    assert!(
        !rulings_out.contains("**Legislation only.**"),
        "{rulings_out}"
    );
    assert!(
        rulings_out.contains("`rulings/` carries 2 copied ATO rulings documents"),
        "{rulings_out}"
    );
    assert!(
        rulings_out.contains("No practice statements, cases or explanatory memoranda"),
        "{rulings_out}"
    );
}
