// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move search logic into its own module.

use super::{
    AS_AT_BOUNDARY, Connection, OptionalExtension, QueryOptions, Result, SearchCache, Value,
    derived, document_facts, json, matches_standard, schema_version, search_hits, standard_key,
};

fn cached_schema_version(connection: &Connection, cache: Option<&mut SearchCache>) -> Result<i64> {
    if let Some(version) = cache.as_ref().and_then(|c| c.schema_version) {
        return Ok(version);
    }
    let version = schema_version(connection)?;
    if let Some(c) = cache {
        c.schema_version = Some(version);
    }
    Ok(version)
}

fn selected_version(
    connection: &Connection,
    sha: &str,
    standard: Option<&str>,
    cache: Option<&mut SearchCache>,
) -> Result<Option<String>> {
    let Some(standard) = standard else {
        if cache
            .as_ref()
            .is_some_and(|c| c.known_versions.contains(sha))
        {
            return Ok(Some(sha.to_owned()));
        }
        let mut statement = connection.prepare_cached("SELECT 1 FROM documents WHERE sha256=?1")?;
        if !statement.exists([sha])? {
            return Err("version is not present in this snapshot".into());
        }
        if let Some(c) = cache {
            c.known_versions.insert(sha.to_owned());
        }
        return Ok(Some(sha.to_owned()));
    };
    let wanted = standard_key(standard);
    if let Some((_, metadata)) = cache.as_ref().and_then(|c| c.documents.get(sha)) {
        return Ok(matches_standard(metadata, &wanted).then(|| sha.to_owned()));
    }
    let mut statement =
        connection.prepare_cached("SELECT metadata FROM documents WHERE sha256=?1")?;
    let attempt = statement
        .query_row([sha], |r| r.get::<_, String>(0))
        .optional();
    let Some(raw) = attempt? else {
        return Err("version is not present in this snapshot".into());
    };
    let metadata: Vec<Value> = serde_json::from_str(&raw)?;
    if let Some(c) = cache {
        c.known_versions.insert(sha.to_owned());
    }
    Ok(matches_standard(&metadata, &wanted).then(|| sha.to_owned()))
}

fn selected_standard(
    connection: &Connection,
    standard: &str,
    cache: Option<&mut SearchCache>,
) -> Result<String> {
    let wanted = standard_key(standard);
    if let Some(cached) = cache.as_ref().and_then(|c| c.standards.get(&wanted)) {
        return Ok(cached.clone());
    }
    let mut statement =
        connection.prepare_cached("SELECT sha256,metadata FROM documents ORDER BY sha256")?;
    let mut rows = statement.query([])?;
    let mut shas = Vec::new();
    while let Some(row) = rows.next()? {
        let sha: String = row.get(0)?;
        let matched = if let Some((_, meta)) = cache.as_ref().and_then(|c| c.documents.get(&sha)) {
            matches_standard(meta, &wanted)
        } else {
            let meta: Vec<Value> = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
            matches_standard(&meta, &wanted)
        };
        if matched {
            shas.push(sha);
        }
    }
    let encoded = serde_json::to_string(&shas)?;
    // Bound the cache to standards present in the snapshot.
    if !shas.is_empty()
        && let Some(c) = cache
    {
        c.standards.insert(wanted, encoded.clone());
    }
    Ok(encoded)
}

pub(super) fn selected_documents(
    connection: &Connection,
    options: &QueryOptions,
    cache: Option<&mut SearchCache>,
) -> Result<Option<String>> {
    match (options.version.as_deref(), options.standard.as_deref()) {
        (Some(sha), standard) => selected_version(connection, sha, standard, cache),
        (None, Some(standard)) => selected_standard(connection, standard, cache).map(Some),
        (None, None) => Ok(None),
    }
}

pub(super) fn document_bounds(
    connection: &Connection,
    content: &str,
    sha: &str,
    cache: Option<&mut SearchCache>,
) -> Result<Option<(i64, i64)>> {
    let map = cache.map(|c| {
        if content == "paragraphs" {
            &mut c.paragraphs
        } else {
            &mut c.pages
        }
    });
    if let Some(bounds) = map.as_ref().and_then(|m| m.get(sha)) {
        return Ok(*bounds);
    }
    let sql = format!("SELECT min(id),max(id) FROM {content} WHERE document_sha256=?1");
    let (lo, hi): (Option<i64>, Option<i64>) = connection
        .prepare_cached(&sql)?
        .query_row([sha], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let bounds = lo.zip(hi);
    if let Some(m) = map {
        m.insert(sha.to_owned(), bounds);
    }
    Ok(bounds)
}

pub(super) fn search(
    connection: &Connection,
    query: &str,
    options: &QueryOptions,
) -> Result<Value> {
    search_with_cache(connection, query, options, None)
}

fn check_search_tables(
    connection: &Connection,
    options: &QueryOptions,
    cache: Option<&mut SearchCache>,
) -> Result<()> {
    if options.stem || options.paragraphs {
        let version = cached_schema_version(connection, cache)?;
        if options.stem && version < 2 {
            return Err("this index has no stem table; rebuild it as the README describes".into());
        }
        if options.paragraphs && version < 3 {
            return Err(
                "this index has no paragraph table; rebuild it as the README describes".into(),
            );
        }
    }
    Ok(())
}

pub(super) fn search_with_cache(
    connection: &Connection,
    query: &str,
    options: &QueryOptions,
    mut cache: Option<&mut SearchCache>,
) -> Result<Value> {
    if query.trim().is_empty() {
        return Err("search query must not be blank".into());
    }
    check_search_tables(connection, options, cache.as_deref_mut())?;
    let unit = if options.paragraphs {
        "paragraphs"
    } else {
        "pages"
    };
    let table = format!("{unit}_{}", if options.stem { "stem" } else { "fts" });
    let selected = selected_documents(connection, options, cache.as_deref_mut())?;
    let mut hits = search_hits(
        connection,
        unit,
        &table,
        query,
        selected.as_deref(),
        options,
        cache,
    )?;
    let has_more = hits.len() > options.limit as usize;
    hits.truncate(options.limit as usize);
    let mut result = json!({"query":query,"results":hits,"limit":options.limit,"offset":options.offset,
        "filters":options.filters(),"has_more":has_more,
        "next_offset":has_more.then_some(options.offset + i64::from(options.limit)),
        "boundary":"Search covers captured versions; it does not determine reporting-period applicability."});
    if options.as_at.is_some() {
        result["as_at_boundary"] = json!(AS_AT_BOUNDARY);
    }
    if options.paragraphs {
        result["paragraphs"] = json!(true);
    }
    if options.stem {
        result["stemmed"] = json!(true);
        result["stem_boundary"] = json!(
            "Stemmed hits match word forms, not the query's words. Check any quotation with verify-quote."
        );
    }
    Ok(result)
}

pub(super) fn apply_as_at(stored: Option<&Value>, metadata: &[Value], day: &str, row: &mut Value) {
    let mut validity = derived::validity_at(Some(day), metadata);
    if let Some(stored_validity) = stored {
        validity["superseded_by"] = stored_validity["superseded_by"].clone();
    }
    row["superseded"] = json!(derived::superseded_flag(&validity));
    row["validity"] = validity;
}

/// Attaches stored schema-4 facts and, when `as_at` is set, dated validity and
/// `superseded` flags to a catalogue document in one query.
pub(super) fn attach_document_facts(
    connection: &Connection,
    sha: &str,
    metadata: &[Value],
    as_at: Option<&str>,
    document: &mut Value,
) -> Result<()> {
    let facts = document_facts(connection, sha)?;
    if let Some((validity, tier)) = &facts {
        document["validity"] = validity.clone();
        document["reporting_tier"] = tier.clone();
    }
    if let Some(day) = as_at {
        apply_as_at(facts.as_ref().map(|(v, _)| v), metadata, day, document);
    }
    Ok(())
}

pub(super) fn parse_as_at(day: &str) -> Result<String> {
    if !derived::valid_iso_date(day) {
        return Err("as_at must be a valid YYYY-MM-DD date".into());
    }
    Ok(day.into())
}

pub(super) fn attach_optional_as_at(
    connection: &Connection,
    sha: &str,
    metadata: &[Value],
    as_at: Option<&str>,
    result: &mut Value,
) -> Result<()> {
    if let Some(day) = as_at {
        attach_dated_validity(connection, sha, metadata, day, result)?;
        result["as_at_boundary"] = json!(AS_AT_BOUNDARY);
    }
    Ok(())
}

/// Evaluates catalogue period metadata at `day` and attaches `superseded` (`true`,
/// `false` or `null` when the source is silent) plus `validity` to a result row.
pub(super) fn attach_dated_validity(
    connection: &Connection,
    sha: &str,
    metadata: &[Value],
    day: &str,
    row: &mut Value,
) -> Result<()> {
    let facts = document_facts(connection, sha)?;
    apply_as_at(facts.as_ref().map(|(v, _)| v), metadata, day, row);
    Ok(())
}
