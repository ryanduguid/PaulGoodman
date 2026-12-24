// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! An index of 6 titles, 4 under real names, with fabricated text, and `cite-check` run
//! against it in this process.
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tax_radar_au::fadden::{Run, search};

/// Each title's id, the short name the tests give it, its name and its sections.
pub const TITLES: [(&str, &str, &str, &str); 6] = [
    (
        "C2099A00003",
        "ITAA97",
        "Income Tax Assessment Act 1997",
        "5 8 8-1 8-5 10 97 100A 104-10",
    ),
    (
        "C2099A00010",
        "ITAA36",
        "Income Tax Assessment Act 1936",
        "5 6 8 10 51 97 98 99A 100A 109D",
    ),
    (
        "C2099A00009",
        "TAA",
        "Taxation Administration Act 1953",
        "8AAB 8-1 284-75",
    ),
    (
        "C2099A00011",
        "Corps",
        "Corporations Act 2001",
        "5 8 10 180",
    ),
    ("C2099A00020", "Twin", "Sample Twin Act 2099", "5"),
    ("C2099A00021", "Twin 2", "Sample Twin Act 2099", "5"),
];

pub struct Index {
    dir: tempfile::TempDir,
}

fn write_title(root: &Path, rid: &str, name: &str, sections: &str) -> Value {
    let directory = root.join("markdown").join(rid);
    std::fs::create_dir_all(&directory).unwrap();
    let rows = sections.split(' ').zip(1..).map(|(section, ordinal)| {
        let row = json!({
            "register_id": rid, "compilation_number": "1", "compilation_date": "2099-07-01",
            "row_id": format!("{rid}:{ordinal:04}:{section}"), "section": section,
            "heading": section, "text": "Fabricated text.", "authorised": false,
        });
        format!("{row}\n")
    });
    std::fs::write(directory.join("sections.jsonl"), rows.collect::<String>()).unwrap();
    std::fs::write(directory.join(format!("{rid}.md")), "# Fabricated\n").unwrap();
    json!({
        "register_id": rid, "name": name, "collection": "Act", "compilation_number": "1",
        "compilation_date": "2099-07-01", "version_is_current": true,
        "retrieved": "2099-08-01", "jsonl_rows": sections.split(' ').count(),
        "register_page": format!("https://example.invalid/{rid}"),
        "source_url": format!("https://example.invalid/{rid}.epub"),
    })
}

impl Index {
    pub fn new() -> Index {
        let index = Index {
            dir: tempfile::tempdir().unwrap(),
        };
        let root = index.path("corpus");
        let titles = TITLES.map(|(rid, _, name, sections)| write_title(&root, rid, name, sections));
        let sources = json!({"retrieved": "2099-08-01", "titles": titles});
        std::fs::write(root.join("sources.json"), sources.to_string()).unwrap();
        let out = index.path("index.sqlite");
        search::build(root.to_str().unwrap(), out.to_str().unwrap()).unwrap();
        index
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The exit code of `cite-check` on `draft` and what it printed.
    pub fn check(&self, draft: &str, extra: &[&str]) -> (i32, String) {
        let path = self.path("draft.md");
        std::fs::write(&path, draft).unwrap();
        let index = self.path("index.sqlite");
        let mut argv = vec![
            "cite-check",
            index.to_str().unwrap(),
            path.to_str().unwrap(),
        ];
        argv.extend(extra);
        let argv: Vec<String> = argv.into_iter().map(str::to_string).collect();
        let mut run = Run::default();
        let code = search::main(&argv, &mut run).unwrap_or_else(|_| panic!("{argv:?}"));
        (code, String::from_utf8(run.stdout).unwrap())
    }

    /// The exit code and the object `--json` prints for each entry.
    pub fn entries(&self, draft: &str) -> (i32, Vec<Value>) {
        let (code, out) = self.check(draft, &["--json"]);
        let entries = out.lines().map(|line| serde_json::from_str(line).unwrap());
        (code, entries.collect())
    }
}
