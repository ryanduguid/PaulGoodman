// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Schema-6 search indexes against the independently replayed base Python data.
//! Only the version, captured-window column, Porter objects, `unmatched_citations`
//! audit table/count and `Part` precision columns (`rows.part_key`, `rows.division_id`, `refs.to_part_key`)
//! may differ.
use std::path::Path;
use std::sync::LazyLock;

use rusqlite::{Connection, OpenFlags, types::ValueRef};
use serde_json::{Value, json};

static ORACLE: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../golden/search-indexes.json")).unwrap());

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn rows(connection: &Connection, sql: &str) -> Result<Vec<Value>, String> {
    let mut statement = connection.prepare(sql).map_err(|e| e.to_string())?;
    let count = statement.column_count();
    let mut cursor = statement.query([]).map_err(|e| e.to_string())?;
    let mut result = Vec::new();
    while let Some(row) = cursor.next().map_err(|e| e.to_string())? {
        let cells = (0..count)
            .map(|column| {
                Ok(match row.get_ref(column).map_err(|e| e.to_string())? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(n) => json!(n),
                    ValueRef::Text(s) => json!(std::str::from_utf8(s).map_err(|e| e.to_string())?),
                    ValueRef::Blob(bytes) => {
                        json!({"blob": bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()})
                    }
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        result.push(json!(cells));
    }
    Ok(result)
}

fn snapshot(path: &Path) -> Result<Value, String> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let health = rows(&connection, "PRAGMA quick_check")?;
    if health != vec![json!(["ok"])] {
        return Err(format!("SQLite quick_check: {health:?}"));
    }
    let schema = rows(
        &connection,
        "SELECT type,name,tbl_name,sql FROM sqlite_schema ORDER BY type,name",
    )?;
    let mut tables = serde_json::Map::new();
    for object in &schema {
        if object[0] != "table" {
            continue;
        }
        let name = object[1].as_str().unwrap();
        let columns: Vec<Value> =
            rows(&connection, &format!("PRAGMA table_info({})", quoted(name)))?
                .iter()
                .map(|column| column[1].clone())
                .collect();
        let order = (1..=columns.len())
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let data = rows(
            &connection,
            &format!("SELECT * FROM {} ORDER BY {order}", quoted(name)),
        )?;
        tables.insert(name.into(), json!({"columns": columns, "rows": data}));
    }
    Ok(json!({"schema": schema, "tables": tables}))
}

const WS: [char; 5] = [' ', '\t', '\n', '\r', '\u{00a0}'];

fn trim_ws(s: &str) -> &str {
    s.trim_matches(WS)
}

fn is_placeholder_token(s: &str) -> bool {
    matches!(
        s.to_ascii_lowercase().as_str(),
        "[repealed]" | "[omitted]" | "repealed" | "omitted"
    )
}

fn is_placeholder_row(section: Option<&str>, heading: Option<&str>, text: &str) -> bool {
    let t = trim_ws(text);
    if is_placeholder_token(t) {
        return true;
    }
    if !t.is_empty() {
        return false;
    }
    let h = trim_ws(heading.unwrap_or(""));
    let s = trim_ws(section.unwrap_or(""));
    let h_body = if !s.is_empty()
        && h.len() > s.len()
        && h.is_char_boundary(s.len())
        && h[..s.len()].eq_ignore_ascii_case(s)
        && h[s.len()..].starts_with(WS)
    {
        trim_ws(&h[s.len()..])
    } else {
        h
    };
    is_placeholder_token(h_body)
}

fn col_idx(table: &Value, name: &str) -> usize {
    table["columns"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c == name)
        .unwrap()
}

fn missing_provision(
    table: &Value,
    target: &str,
    kind: &str,
    key: &str,
    part: Option<&str>,
) -> Option<&'static str> {
    let column = match kind {
        "section" => "section_key",
        "division" => "division_key",
        "subdivision" => "subdivision_key",
        _ => return Some("missing_provision"),
    };
    let key_col = col_idx(table, column);
    let rid = col_idx(table, "register_id");
    let part_key = col_idx(table, "part_key");
    let section = col_idx(table, "section");
    let heading = col_idx(table, "heading");
    let text = col_idx(table, "text");
    let mut found = false;
    for row in table["rows"].as_array().expect("snapshot rows") {
        if row[rid] != target || row[key_col] != key {
            continue;
        }
        if kind == "division" && part.is_some() && row[part_key].as_str() != part {
            continue;
        }
        found = true;
        if !is_placeholder_row(
            row[section].as_str(),
            row[heading].as_str(),
            row[text].as_str().unwrap_or(""),
        ) {
            return None;
        }
    }
    Some(if found {
        "repealed_or_omitted"
    } else {
        "missing_provision"
    })
}

fn expected_unmatched_citations(want: &Value) -> Vec<Value> {
    let rows = &want["tables"]["rows"];
    let refs_tbl = &want["tables"]["refs"];
    let f_from = col_idx(refs_tbl, "from_row_id");
    let f_kind = col_idx(refs_tbl, "kind");
    let f_torid = col_idx(refs_tbl, "to_register_id");
    let f_tokey = col_idx(refs_tbl, "to_key");
    let f_topart = col_idx(refs_tbl, "to_part_key");
    let f_act = col_idx(refs_tbl, "cited_act");
    let f_cite = col_idx(refs_tbl, "citation");

    let mut out = Vec::new();
    for r in refs_tbl["rows"].as_array().unwrap() {
        let kind = r[f_kind].as_str().unwrap();
        let to_rid = r[f_torid].as_str();
        let to_key = r[f_tokey].as_str().unwrap();
        let to_part = r[f_topart].as_str();
        let cited_act = r[f_act].as_str();
        let reason = match to_rid {
            Some(target) => missing_provision(rows, target, kind, to_key, to_part),
            None if cited_act.is_some() => Some("unheld_act"),
            None => None,
        };
        if let Some(reason) = reason {
            out.push(json!([
                r[f_from], r[f_kind], r[f_torid], r[f_tokey], r[f_act], r[f_cite], reason
            ]));
        }
    }
    out.sort_by(|a, b| {
        let cmp = |i: usize| a[i].as_str().cmp(&b[i].as_str());
        (0..7).fold(std::cmp::Ordering::Equal, |acc, i| acc.then_with(|| cmp(i)))
    });
    out
}

fn insert_column(table: &mut Value, index: usize, name: &str, cell: impl Fn(&Value) -> Value) {
    table["columns"]
        .as_array_mut()
        .expect("column names")
        .insert(index, json!(name));
    for row in table["rows"].as_array_mut().expect("snapshot rows") {
        let value = cell(row);
        row.as_array_mut().expect("row fields").insert(index, value);
    }
}

fn add_index_columns(tables: &mut Value, snapshot_key: &str) {
    // The base fixtures have no captured supersession date or qualified Division citation.
    let titles = &mut tables["titles"];
    let after_retrieved = col_idx(titles, "retrieved") + 1;
    insert_column(titles, after_retrieved, "superseded_from", |_| Value::Null);

    // Only the second Act in case 17 sits under Part 1.
    let rows = &mut tables["rows"];
    let rid = col_idx(rows, "register_id");
    let before_division = col_idx(rows, "division_key");
    insert_column(rows, before_division, "part_key", |row| {
        if snapshot_key == "17:index.sqlite" && row[rid] == "C2099A00002" {
            json!("1")
        } else {
            Value::Null
        }
    });
    // Only case 4 has a row under the second Division heading in a title.
    let division = col_idx(rows, "division_key");
    insert_column(rows, division + 1, "division_id", |row| {
        match (snapshot_key, row[rid].as_str(), row[division].as_str()) {
            (_, _, None) => Value::Null,
            ("4:index.sqlite", Some("C2099A00001"), Some("2")) => json!(2),
            _ => json!(1),
        }
    });
    let refs = &mut tables["refs"];
    let after_key = col_idx(refs, "to_key") + 1;
    insert_column(refs, after_key, "to_part_key", |_| Value::Null);
}

fn extend_schema(schema: &mut Vec<Value>, porter: &Value) {
    for object in schema.iter_mut() {
        if object[1] == "titles" {
            object[3] = json!(object[3].as_str().unwrap().replace(
                "retrieved TEXT, register_page",
                "retrieved TEXT, superseded_from TEXT, register_page"
            ));
        } else if object[1] == "rows" {
            object[3] = json!(object[3].as_str().unwrap().replace(
                "division_key TEXT, subdivision_key TEXT",
                "part_key TEXT, division_key TEXT, division_id INTEGER, subdivision_key TEXT"
            ));
        } else if object[1] == "refs" {
            object[3] = json!(object[3].as_str().unwrap().replace(
                "to_key TEXT NOT NULL, cited_act TEXT",
                "to_key TEXT NOT NULL, to_part_key TEXT, cited_act TEXT"
            ));
        }
    }
    schema.push(json!([
        "table",
        "unmatched_citations",
        "unmatched_citations",
        "CREATE TABLE unmatched_citations (\n  from_row_id TEXT NOT NULL REFERENCES rows (row_id), kind TEXT NOT NULL,\n  to_register_id TEXT, to_key TEXT NOT NULL, cited_act TEXT, citation TEXT NOT NULL,\n  reason TEXT NOT NULL CHECK (reason IN ('missing_provision', 'repealed_or_omitted', 'unheld_act')))"
    ]));
    schema.extend(porter["schema"].as_array().unwrap().iter().cloned());
    schema.sort_by(|a, b| (a[0].as_str(), a[1].as_str()).cmp(&(b[0].as_str(), b[1].as_str())));
}

fn expected(snapshot_key: &str, base: &Value) -> Value {
    let mut want = base.clone();
    let porter = want
        .as_object_mut()
        .expect("snapshot")
        .remove("porter")
        .expect("Porter data");
    add_index_columns(&mut want["tables"], snapshot_key);
    let unmatched = expected_unmatched_citations(&want);
    let meta_rows = want["tables"]["meta"]["rows"].as_array_mut().unwrap();
    for row in meta_rows.iter_mut() {
        if row[0] == "schema" {
            assert_eq!(row[1], "2", "the oracle must remain the base Python schema");
            row[1] = json!("6");
        }
    }
    meta_rows.push(json!([
        "unmatched_citations_count",
        unmatched.len().to_string()
    ]));
    meta_rows.sort_by(|a, b| (a[0].as_str(), a[1].as_str()).cmp(&(b[0].as_str(), b[1].as_str())));
    extend_schema(want["schema"].as_array_mut().expect("schema"), &porter);
    let tables = want["tables"].as_object_mut().unwrap();
    tables.extend(porter["tables"].as_object().unwrap().clone());
    tables.insert(
        "unmatched_citations".into(),
        json!({
            "columns": [
                "from_row_id",
                "kind",
                "to_register_id",
                "to_key",
                "cited_act",
                "citation",
                "reason"
            ],
            "rows": unmatched
        }),
    );
    want
}

/// None means this is not one of the independently replayed valid indexes;
/// callers must retain its original file hash check, including malformed files.
pub fn check(index: u64, relative: &str, path: &Path) -> Option<Result<(), String>> {
    let key = format!("{index}:{relative}");
    let base = ORACLE["snapshots"].get(&key)?;
    Some(snapshot(path).and_then(|actual| {
        let want = expected(&key, base);
        if actual == want {
            return Ok(());
        }
        let tables: Vec<_> = actual["tables"]
            .as_object()
            .unwrap()
            .keys()
            .chain(want["tables"].as_object().unwrap().keys())
            .filter(|name| actual["tables"][*name] != want["tables"][*name])
            .collect();
        Err(format!(
            "Python logical oracle differs: schema={}, tables={tables:?}",
            actual["schema"] != want["schema"]
        ))
    }))
}
