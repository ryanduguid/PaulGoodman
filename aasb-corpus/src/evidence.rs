// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move evidence logic into its own module.

use super::{
    Connection, MAX_QUOTE_CHARS, MAX_QUOTE_WORDS, Path, PreparedQuote, QuoteScratch, Result, Value,
    aliases_metadata, attach_optional_as_at, file_hash, filename, grade_rank, hash, json, literal,
    params,
};

/// Rehashes each source file recorded for a PDF and returns one reason per faulty file;
/// empty when every file is unchanged.
pub(super) fn source_problems(root: &Path, sha: &str, aliases: &Value) -> Result<Vec<String>> {
    let names = aliases.as_array().map(Vec::as_slice).unwrap_or_default();
    if names.is_empty() {
        return Ok(vec![
            "No source PDF file is recorded for this document.".into(),
        ]);
    }
    let mut problems = Vec::new();
    for alias in names {
        let name = filename(alias["filename"].as_str().unwrap_or_default())?;
        match file_hash(&root.join("source").join(name)) {
            Err(_) => problems.push(format!("Source PDF file {name} is missing or unreadable.")),
            Ok(digest) if digest != sha => problems.push(format!(
                "Source PDF file {name} no longer matches the document hash."
            )),
            Ok(_) => {}
        }
    }
    Ok(problems)
}

fn graded_pages(
    connection: &Connection,
    sha: &str,
    number: Option<u32>,
    quote: &str,
    norm: &str,
    words: &[&str],
) -> Result<Vec<Value>> {
    let attempt = connection.prepare(
        "SELECT page,text,text_sha256,provenance,needs_review FROM pages
        WHERE document_sha256=?1 AND (?2 IS NULL OR page=?2) ORDER BY page",
    );
    let mut statement = attempt?;
    let mut prepared: Option<PreparedQuote<'_>> = None;
    let mut scratch = QuoteScratch::new(words.len());
    let mut pages = Vec::new();
    for row in statement.query_map(params![sha, number], |r| {
        Ok((
            r.get::<_, u32>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, bool>(4)?,
        ))
    })? {
        let (page, text, digest, provenance, needs_review) = row?;
        if hash(text.as_bytes()) != digest {
            return Err("indexed text digest differs".into());
        }
        let quote_data = match prepared.take() {
            Some(p) => p,
            None => PreparedQuote::new(quote, norm, words)?,
        };
        let mut result = quote_data.grade(&text, &mut scratch)?;
        prepared = Some(quote_data);
        result["pdf_page"] = json!(page);
        result["page_text_sha256"] = json!(digest);
        result["provenance"] = json!(provenance);
        result["needs_review"] = json!(needs_review);
        pages.push(result);
    }
    if pages.is_empty() {
        return Err("page is not present in this document".into());
    }
    Ok(pages)
}

/// Only an exact match on a named native page, with every source PDF file unchanged, is
/// verified; `unverified_reasons` lists every condition that is not met.
pub(super) fn verify_quote(
    root: &Path,
    connection: &Connection,
    sha: &str,
    number: Option<u32>,
    quote: &str,
    as_at: Option<&str>,
) -> Result<Value> {
    if quote.chars().count() > MAX_QUOTE_CHARS {
        return Err(
            "a quotation over 16,384 characters is not graded; quote a shorter passage".into(),
        );
    }
    let norm = literal(quote);
    let words: Vec<&str> = norm.split_whitespace().collect();
    if words.len() > MAX_QUOTE_WORDS {
        return Err("a quotation over 2,048 words is not graded; quote a shorter passage".into());
    }
    let (aliases, metadata, _) = aliases_metadata(connection, sha)?;
    let mut pages = graded_pages(connection, sha, number, quote, &norm, &words)?;
    let best = pages.iter().map(grade_rank).max().unwrap_or_default();
    let mut result = if number.is_some() {
        pages.swap_remove(0)
    } else {
        let located: Vec<_> = pages
            .into_iter()
            .filter(|page| best.0 > 0 && grade_rank(page) == best)
            .collect();
        json!({"pdf_page":null,"grade":(["none","partial","normalised","exact"][best.0]),
            "located_page_count":located.len(),"pages_truncated":located.len() > 20,
            "pages":located.into_iter().take(20).collect::<Vec<_>>()})
    };
    let sources: Value = serde_json::from_str(&aliases)?;
    let reasons = verify_quote_reasons(root, sha, number, &result, &sources)?;
    let verified = reasons.is_empty();
    result["verified"] = json!(verified);
    result["unverified_reasons"] = json!(reasons);
    result["matches"] = json!(verified);
    result["document_sha256"] = json!(sha);
    result["sources"] = sources;
    let version_metadata: Vec<Value> = serde_json::from_str(&metadata)?;
    attach_optional_as_at(connection, sha, &version_metadata, as_at, &mut result)?;
    result["version_metadata"] = json!(version_metadata);
    result["boundary"] = json!(
        "Only an exact match on a named native page of the selected PDF, with its source files unchanged, is verified. Normalised and partial grades, OCR or review pages and searches without a page locate candidates for review. A text match does not establish accounting applicability."
    );
    Ok(result)
}

fn verify_quote_reasons(
    root: &Path,
    sha: &str,
    number: Option<u32>,
    result: &Value,
    sources: &Value,
) -> Result<Vec<String>> {
    let mut reasons: Vec<String> = Vec::new();
    if number.is_none() {
        reasons.push("No page was named; a search only locates candidate pages.".into());
    }
    if result["grade"] != "exact" {
        reasons.push("The quotation is not an exact match.".into());
    }
    if number.is_some() && (result["provenance"] != "native" || result["needs_review"] != false) {
        reasons.push("The page is OCR text or flagged for review.".into());
    }
    reasons.extend(source_problems(root, sha, sources)?);
    Ok(reasons)
}
