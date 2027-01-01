// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move ranking logic into its own module.

use super::{
    Connection, DEFAULT_SEARCH_LIMIT, QueryOptions, Result, SearchCache, Value,
    attach_dated_validity, document_bounds, json, params,
};

struct HitRow {
    sha: String,
    page: u32,
    snippet: String,
    detail: String,
    ordinal: i64,
    needs_review: bool,
}

fn build_search_hit(
    connection: &Connection,
    row: HitRow,
    sources: &Value,
    version_metadata: &[Value],
    options: &QueryOptions,
) -> Result<Value> {
    let mut hit = json!({"document_sha256":row.sha,"pdf_page":row.page,"snippet":row.snippet,
        "needs_review":row.needs_review,
        "sources":sources,"version_metadata":version_metadata});
    if options.paragraphs {
        hit["paragraph"] = json!(row.detail);
        hit["ordinal"] = json!(row.ordinal);
    } else {
        hit["provenance"] = json!(row.detail);
    }
    if let Some(day) = options.as_at.as_deref() {
        attach_dated_validity(connection, &row.sha, version_metadata, day, &mut hit)?;
    }
    Ok(hit)
}

fn search_sql(table: &str, options: &QueryOptions, compare: bool) -> String {
    // Paragraph hits name their label and position; page hits their provenance.
    let (content, page, detail, position) = if options.paragraphs {
        ("paragraphs", "p.pdf_page", "p.label,p.ordinal", "p.ordinal")
    } else {
        ("pages", "p.page", "p.provenance,0", "p.page")
    };
    let fields = format!(
        "p.document_sha256,{page},
        snippet({table},0,'[',']',' … ',40),{detail},p.needs_review,d.aliases,d.metadata"
    );
    if options.version.is_some() {
        let body = if compare {
            format!(",p.text,bm25({table}) AS score")
        } else {
            String::new()
        };
        let order = if compare {
            "score".to_owned()
        } else {
            format!("bm25({table})")
        };
        // Limit FTS to the document's row range passed as ?5 and ?6. The hash
        // still excludes unrelated rows in snapshots where documents are interleaved.
        return format!(
            "SELECT {fields}{body} FROM {table} JOIN {content} p ON p.id={table}.rowid
            JOIN documents d ON d.sha256=p.document_sha256
            WHERE {table} MATCH ?1 AND p.document_sha256=?2 AND {table}.rowid BETWEEN ?5 AND ?6
            ORDER BY {order},p.document_sha256,{position} LIMIT ?3 OFFSET ?4"
        );
    }
    let filter = if options.standard.is_some() {
        " AND p.document_sha256 IN (SELECT value FROM json_each(?2))"
    } else {
        ""
    };
    // Rank narrow rows first. Keep the second MATCH on the selected rowids
    // so snippet() sees the same query without rendering discarded results.
    format!(
        "WITH hits AS MATERIALIZED (
            SELECT p.id,bm25({table}) AS score,p.document_sha256 AS sha,{position} AS pos
            FROM {table} JOIN {content} p ON p.id={table}.rowid
            WHERE {table} MATCH ?1{filter}
            ORDER BY score,sha,pos LIMIT ?3 OFFSET ?4
        )
        SELECT {fields}
        FROM hits CROSS JOIN {table} CROSS JOIN {content} p
        JOIN documents d ON d.sha256=p.document_sha256
        WHERE {table}.rowid=hits.id AND {table} MATCH ?1 AND p.id=hits.id
        ORDER BY hits.score,hits.sha,hits.pos"
    )
}

const PROTECTED_HITS: usize = 3;
const SHORTLIST: usize = 5;
const MAX_ORDER_TERMS: usize = 8;

// Only compare wording for short, plain queries within one version.
pub(super) fn order_terms<'a>(query: &'a str, options: &QueryOptions) -> Option<Vec<&'a str>> {
    let (start, end) = if options.stem {
        (PROTECTED_HITS, DEFAULT_SEARCH_LIMIT as usize)
    } else {
        (SHORTLIST - 1, SHORTLIST + 1)
    };
    if !options.paragraphs
        || options.version.is_none()
        || options.offset >= end as i64
        || options.offset + i64::from(options.limit) <= start as i64
    {
        return None;
    }
    let words: Vec<_> = query
        .split_ascii_whitespace()
        .take(MAX_ORDER_TERMS + 1)
        .collect();
    ((3..=MAX_ORDER_TERMS).contains(&words.len())
        && words.iter().enumerate().all(|(i, word)| {
            word.bytes().all(|b| b.is_ascii_alphabetic())
                && !matches!(*word, "AND" | "OR" | "NOT")
                && !words[..i].iter().any(|t| t.eq_ignore_ascii_case(word))
        }))
    .then_some(words)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Wording {
    StemOnly,
    Literal(usize),
    InOrder(usize),
}

pub(super) fn wording(text: &str, terms: &[&str]) -> Wording {
    let mut first_mask = 0u32;
    for term in terms {
        first_mask |= 1u32 << ((term.as_bytes()[0] | 0x20) - b'a');
    }
    let mut seen = [false; MAX_ORDER_TERMS];
    let mut found = 0;
    let mut start = 0;
    let mut ordered = true;
    let words = text.split(|ch: char| !ch.is_alphanumeric());
    for (pos, word) in words.filter(|s| !s.is_empty()).enumerate() {
        let b0 = word.as_bytes()[0] | 0x20;
        if b0.is_ascii_lowercase()
            && (first_mask & (1u32 << (b0 - b'a'))) != 0
            && let Some(index) = terms
                .iter()
                .position(|term| term.eq_ignore_ascii_case(word))
            && !seen[index]
        {
            if found == 0 {
                start = pos;
            }
            seen[index] = true;
            ordered &= index == found;
            found += 1;
            if found == terms.len() {
                return if ordered {
                    Wording::InOrder(pos - start)
                } else {
                    Wording::Literal(pos - start)
                };
            }
        }
    }
    Wording::StemOnly
}

pub(super) fn wording_swap(matches: &[Wording]) -> Option<(usize, usize)> {
    let preferred = matches
        .iter()
        .position(|m| matches!(m, Wording::InOrder(_)))
        .or_else(|| {
            matches
                .iter()
                .position(|m| matches!(m, Wording::Literal(_)))
        })?;
    let earlier = (PROTECTED_HITS..preferred).find(|&i| matches[i] == Wording::StemOnly)?;
    Some((earlier, preferred))
}

fn close_score([fifth, sixth]: [f64; 2]) -> bool {
    fifth > sixth && sixth >= 0.995 * fifth
}

// Compare the spans of the first occurrences at the shortlist boundary.
// Equal scores retain source order.
pub(super) fn near_tie(pair: &[Wording], scores: [f64; 2]) -> bool {
    use Wording::{InOrder, Literal};
    close_score(scores)
        && matches!(
            pair,
            [Literal(wide) | InOrder(wide), InOrder(narrow)] if narrow < wide
        )
}

struct SearchWindow {
    sql_offset: i64,
    skip: i64,
    window: usize,
    fifth: usize,
    limit: i64,
}

fn search_window(options: &QueryOptions, compare: bool) -> SearchWindow {
    // Rank the same window for every page size. Stemmed queries check rows
    // 0..20; exact queries only need rows 4 and 5, so keep the SQL offset up to 4.
    let (sql_offset, skip, window, fifth) = match (compare, options.stem) {
        (true, true) => (
            0,
            options.offset,
            DEFAULT_SEARCH_LIMIT as usize,
            SHORTLIST - 1,
        ),
        (true, false) => {
            let start = options.offset.min((SHORTLIST - 1) as i64);
            let fifth = (SHORTLIST - 1) - start as usize;
            (start, options.offset - start, fifth + 2, fifth)
        }
        (false, _) => (options.offset, 0, 0, 0),
    };
    let mut limit = i64::from(options.limit) + 1 + skip;
    if compare && options.stem {
        limit = limit.max(window as i64);
    }
    SearchWindow {
        sql_offset,
        skip,
        window,
        fifth,
        limit,
    }
}

fn read_hit_row(
    row: &rusqlite::Row<'_>,
    docs: &mut std::collections::HashMap<String, (Value, Vec<Value>)>,
) -> Result<HitRow> {
    let sha: String = row.get(0)?;
    if !docs.contains_key(&sha) {
        let aliases: Value = serde_json::from_str(row.get_ref(6)?.as_str()?)?;
        let metadata: Vec<Value> = serde_json::from_str(row.get_ref(7)?.as_str()?)?;
        docs.insert(sha.clone(), (aliases, metadata));
    }
    Ok(HitRow {
        sha,
        page: row.get(1)?,
        snippet: row.get(2)?,
        detail: row.get(3)?,
        ordinal: row.get(4)?,
        needs_review: row.get(5)?,
    })
}

fn reorder_hits(
    hits: &mut [HitRow],
    matches: &[Wording],
    scores: [f64; 2],
    fifth: usize,
    stem: bool,
) {
    if stem && let Some((earlier, preferred)) = wording_swap(matches) {
        hits.swap(earlier, preferred);
    } else if near_tie(matches.get(fifth..=fifth + 1).unwrap_or(&[]), scores) {
        hits.swap(fifth, fifth + 1);
    }
}

fn record_wording(
    row: &rusqlite::Row<'_>,
    words: &[&str],
    w: &SearchWindow,
    stem: bool,
    scores: &mut [f64; 2],
    matches: &mut Vec<Wording>,
) -> Result<()> {
    let i = matches.len();
    if i == w.fifth || i == w.fifth + 1 {
        scores[i - w.fifth] = -row.get::<_, f64>(9)?;
    }
    let needed = stem || i == w.fifth || (i == w.fifth + 1 && close_score(*scores));
    matches.push(if needed {
        wording(row.get_ref(8)?.as_str()?, words)
    } else {
        Wording::StemOnly
    });
    Ok(())
}

pub(super) fn search_hits(
    connection: &Connection,
    content: &str,
    table: &str,
    query: &str,
    selected: Option<&str>,
    options: &QueryOptions,
    mut cache: Option<&mut SearchCache>,
) -> Result<Vec<Value>> {
    let terms = order_terms(query, options);
    let mut statement = connection.prepare_cached(&search_sql(table, options, terms.is_some()))?;
    let w = search_window(options, terms.is_some());
    let bounds = match selected.filter(|_| options.version.is_some()) {
        Some(sha) => document_bounds(connection, content, sha, cache.as_deref_mut())?,
        None => None,
    };
    let mut local_docs = std::collections::HashMap::new();
    let docs = cache.map_or(&mut local_docs, |c| &mut c.documents);
    let mut rows = if options.version.is_some() {
        let (lo, hi) = bounds.unzip();
        statement.query(params![query, selected, w.limit, w.sql_offset, lo, hi])?
    } else {
        statement.query(params![query, selected, w.limit, w.sql_offset])?
    };
    let (mut hits, mut matches, mut scores) = (Vec::new(), Vec::new(), [0.0; 2]);
    while let Some(row) = rows.next()? {
        if let Some(words) = &terms
            && hits.len() < w.window
        {
            record_wording(row, words, &w, options.stem, &mut scores, &mut matches)?;
        }
        hits.push(read_hit_row(row, docs)?);
    }
    reorder_hits(&mut hits, &matches, scores, w.fifth, options.stem);
    hits.into_iter()
        .skip(usize::try_from(w.skip)?)
        .take(options.limit as usize + 1)
        .map(|row| {
            let (sources, metadata) = &docs[&row.sha];
            build_search_hit(connection, row, sources, metadata, options)
        })
        .collect()
}
