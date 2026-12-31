// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Index selection, literal definition lookups and inbound reference order.
use super::*;

fn query_plan(conn: &Connection, sql: &str, params: &[Sql]) -> String {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let lines: Vec<String> = stmt
        .query_map(params_from_iter(params.iter().cloned()), |r| r.get(3))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    lines.join(" | ")
}

fn definitions_fixture() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA_SQL).unwrap();
    conn.execute(
        "INSERT INTO titles VALUES \
         ('C2099A00001','Test','Act','1','2099-01-01',1,'2099-01-01',NULL,\
          'https://example.invalid','https://example.invalid/a.epub',1,'a','b')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO rows VALUES \
         (1,'C2099A00001:0001:1','C2099A00001','1','1',NULL,NULL,NULL,NULL,'1 Dict',NULL,'text')",
        [],
    )
    .unwrap();
    for (pos, term, key) in [
        (1, "approved widget", "approved widget"),
        (2, "approved!other", "approved!other"),
        (3, "a_b%c\\d item", "a_b%c\\d item"),
    ] {
        conn.execute(
            "INSERT INTO definitions VALUES (?,?,?,?,?)",
            rusqlite::params![term, key, "C2099A00001:0001:1", pos, "meaning"],
        )
        .unwrap();
    }
    conn
}

#[test]
fn exact_and_prefix_queries_use_the_definitions_key_index() {
    let conn = definitions_fixture();
    let exact_plan = query_plan(
        &conn,
        DEFINE_EXACT_SQL,
        &[Sql::Text("x".into()), Sql::Null, Sql::Null],
    );
    assert!(exact_plan.contains("definitions_key"), "{exact_plan}");
    assert!(!exact_plan.contains("SCAN d"), "{exact_plan}");
    let prefix_plan = query_plan(
        &conn,
        DEFINE_PREFIX_SQL,
        &[
            Sql::Text("approved ".into()),
            Sql::Text("approved!".into()),
            Sql::Null,
            Sql::Null,
        ],
    );
    assert!(prefix_plan.contains("definitions_key"), "{prefix_plan}");
    assert!(!prefix_plan.contains("SCAN d"), "{prefix_plan}");
}

#[test]
fn definition_prefixes_match_whole_words_and_literal_metacharacters() {
    let conn = definitions_fixture();
    let hits = define(&conn, "approved", None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].at("term").as_str(), Some("approved widget"));
    let special = define(&conn, "a_b%c\\d", None).unwrap();
    assert_eq!(special.len(), 1);
    assert_eq!(special[0].at("term").as_str(), Some("a_b%c\\d item"));
    assert!(define(&conn, "aXb%c\\d", None).unwrap().is_empty());
}

fn inbound_fixture() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA_SQL).unwrap();
    conn.execute(
        "INSERT INTO titles VALUES \
         ('C2099A00001','Test','Act','1','2099-01-01',1,'2099-01-01',NULL,\
          'https://example.invalid','https://example.invalid/a.epub',2,'a','b')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO rows VALUES \
         (1,'C2099A00001:0001:1','C2099A00001','1','1',NULL,'7',1,'7-A','1 A',NULL,'target')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO rows VALUES \
         (2,'C2099A00001:0002:2','C2099A00001','2','2',NULL,NULL,NULL,NULL,'2 B',NULL,'source')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO refs VALUES \
         ('C2099A00001:0002:2','section','C2099A00001','1',NULL,NULL,'section 1'),\
         ('C2099A00001:0002:2','subdivision','C2099A00001','7-A',NULL,NULL,'subdivision 7-A'),\
         ('C2099A00001:0002:2','division','C2099A00001','7',NULL,NULL,'division 7')",
        [],
    )
    .unwrap();
    conn
}

#[test]
fn refs_inbound_keeps_kind_order_when_one_row_cites_all_three_levels() {
    let report = refs(&inbound_fixture(), "C2099A00001:0001:1").unwrap();
    let Json::Array(rows) = report.at("cited_by") else {
        panic!("expected a list of inbound references");
    };
    let kinds: Vec<_> = rows
        .iter()
        .map(|r| r.at("kind").as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["division", "section", "subdivision"]);
}

#[test]
fn inbound_citations_of_the_same_kind_keep_first_appearance_order() {
    let conn = inbound_fixture();
    conn.execute_batch(
        "INSERT INTO refs VALUES \
         ('C2099A00001:0002:2','section','C2099A00001','1',NULL,NULL,'section 1(2)'),\
         ('C2099A00001:0002:2','section','C2099A00001','1',NULL,NULL,'section 1');\
         CREATE INDEX by_citation ON refs \
         (to_register_id, kind, to_key, citation DESC, from_row_id);",
    )
    .unwrap();
    let report = refs(&conn, "C2099A00001:0001:1").unwrap();
    let Json::Array(rows) = report.at("cited_by") else {
        panic!("expected a list of inbound references");
    };
    let citations: Vec<_> = rows
        .iter()
        .map(|r| r.at("citation").as_str().unwrap())
        .collect();
    assert_eq!(
        citations,
        ["division 7", "section 1", "section 1(2)", "subdivision 7-A"]
    );
}

#[test]
fn refs_inbound_uses_composite_refs_to_index() {
    let conn = inbound_fixture();
    let joined = query_plan(
        &conn,
        REFS_INBOUND_SQL,
        &[
            Sql::Text("C2099A00001".into()),
            Sql::Text("7".into()),
            Sql::Null,
            Sql::Integer(1),
            Sql::Text("C2099A00001".into()),
            Sql::Text("1".into()),
            Sql::Text("C2099A00001".into()),
            Sql::Text("7-A".into()),
            Sql::Text("C2099A00001:0001:1".into()),
        ],
    );
    let full_index = "refs_to (to_register_id=? AND kind=? AND to_key=?)";
    assert_eq!(joined.matches(full_index).count(), 3, "{joined}");
}
