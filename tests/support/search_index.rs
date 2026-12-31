// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Schema-6 search indexes against the independently replayed base Python data.
//! Only the version, captured-window column, Porter objects, `unmatched_citations`
//! audit table/count and `Part` precision columns (`rows.part_key`, `refs.to_part_key`)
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

fn expected_unmatched_citations(want: &Value) -> Vec<Value> {
    let rows_tbl = &want["tables"]["rows"];
    let r_rid = col_idx(rows_tbl, "register_id");
    let r_sec = col_idx(rows_tbl, "section");
    let r_skey = col_idx(rows_tbl, "section_key");
    let r_pkey = col_idx(rows_tbl, "part_key");
    let r_dkey = col_idx(rows_tbl, "division_key");
    let r_sdkey = col_idx(rows_tbl, "subdivision_key");
    let r_head = col_idx(rows_tbl, "heading");
    let r_text = col_idx(rows_tbl, "text");
    let indexed_rows = rows_tbl["rows"].as_array().unwrap();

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
        let reason = if to_rid.is_none() && cited_act.is_some() {
            Some("unheld_act")
        } else if let Some(target_rid) = to_rid {
            let key_col = match kind {
                "section" => Some(r_skey),
                "division" => Some(r_dkey),
                "subdivision" => Some(r_sdkey),
                _ => None,
            };
            let mut matched = false;
            let mut substantive = false;
            if let Some(col) = key_col {
                for cand in indexed_rows {
                    let part_ok =
                        kind != "division" || to_part.is_none() || cand[r_pkey].as_str() == to_part;
                    if cand[r_rid].as_str() == Some(target_rid)
                        && cand[col].as_str() == Some(to_key)
                        && part_ok
                    {
                        matched = true;
                        if !is_placeholder_row(
                            cand[r_sec].as_str(),
                            cand[r_head].as_str(),
                            cand[r_text].as_str().unwrap_or(""),
                        ) {
                            substantive = true;
                            break;
                        }
                    }
                }
            }
            if !matched {
                Some("missing_provision")
            } else if !substantive {
                Some("repealed_or_omitted")
            } else {
                None
            }
        } else {
            None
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

fn expected(snapshot_key: &str, base: &Value) -> Value {
    let mut want = base.clone();
    let porter = want.as_object_mut().unwrap().remove("porter").unwrap();
    // These explicit additions leave every original column, value and FTS
    // posting checked. The original fixtures have no captured supersession date.
    let titles = &mut want["tables"]["titles"];
    let column = titles["columns"]
        .as_array()
        .unwrap()
        .iter()
        .position(|name| name == "retrieved")
        .unwrap()
        + 1;
    titles["columns"]
        .as_array_mut()
        .unwrap()
        .insert(column, json!("superseded_from"));
    for row in titles["rows"].as_array_mut().unwrap() {
        row.as_array_mut().unwrap().insert(column, Value::Null);
    }
    // Schema 6 adds `part_key` to `rows` (only case 17's `C2099A00002` sits under
    // `## Part 1—Preliminary`) and `to_part_key` to `refs` (none of the base fixtures
    // cite a Division with a Part).
    let rows_tbl = &mut want["tables"]["rows"];
    let r_rid = col_idx(rows_tbl, "register_id");
    let part_col = col_idx(rows_tbl, "division_key");
    rows_tbl["columns"]
        .as_array_mut()
        .unwrap()
        .insert(part_col, json!("part_key"));
    for row in rows_tbl["rows"].as_array_mut().unwrap() {
        let part_val =
            if snapshot_key == "17:index.sqlite" && row[r_rid].as_str() == Some("C2099A00002") {
                json!("1")
            } else {
                Value::Null
            };
        row.as_array_mut().unwrap().insert(part_col, part_val);
    }
    let refs_tbl = &mut want["tables"]["refs"];
    let to_part_col = col_idx(refs_tbl, "to_key") + 1;
    refs_tbl["columns"]
        .as_array_mut()
        .unwrap()
        .insert(to_part_col, json!("to_part_key"));
    for row in refs_tbl["rows"].as_array_mut().unwrap() {
        row.as_array_mut().unwrap().insert(to_part_col, Value::Null);
    }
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
    let schema = want["schema"].as_array_mut().unwrap();
    for object in schema.iter_mut() {
        if object[1] == "titles" {
            object[3] = json!(object[3].as_str().unwrap().replace(
                "retrieved TEXT, register_page",
                "retrieved TEXT, superseded_from TEXT, register_page"
            ));
        } else if object[1] == "rows" {
            object[3] = json!(object[3].as_str().unwrap().replace(
                "division_key TEXT, subdivision_key TEXT",
                "part_key TEXT, division_key TEXT, subdivision_key TEXT"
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
