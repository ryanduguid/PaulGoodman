// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Split the workspace member into modules and stream local JSON files.

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

mod browse;
mod checklist;
use checklist::gap_check;
mod derived;
#[cfg(feature = "extract")]
mod extract;
mod mcp;
mod paragraphs;
mod stale;
use aasb_corpus::Page;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
struct Sources {
    retrieved_date: Option<String>,
    files: Vec<Source>,
}
#[derive(Deserialize)]
struct Source {
    filename: String,
    source_url: String,
    sha256: String,
    page_count: u32,
    etag: Option<String>,
}
#[derive(Deserialize)]
struct Extraction {
    source_manifest_sha256: String,
    documents: Vec<Document>,
    failures: Vec<Value>,
}
#[derive(Deserialize, serde::Serialize)]
struct Document {
    sha256: String,
    page_count: u32,
    pages_sha256: String,
}
fn hex_digest(digest: impl AsRef<[u8]>) -> String {
    digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
fn hash(bytes: &[u8]) -> String {
    hex_digest(Sha256::digest(bytes))
}
fn file_hash(path: &Path) -> Result<String> {
    let mut reader = BufReader::with_capacity(65_536, File::open(path)?);
    let mut hasher = Sha256::new();
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(hex_digest(hasher.finalize()));
        }
        let len = chunk.len();
        hasher.update(chunk);
        reader.consume(len);
    }
}
/// Upper bound for `source/manifest.json` so an oversized manifest cannot exhaust memory.
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(format!("Download manifest exceeds {limit} bytes").into());
    }
    Ok(bytes)
}

// Serde also accepts positional arrays for structs. A manifest must be one named object.
fn parse_manifest<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if !bytes.trim_ascii_start().starts_with(b"{") {
        return Err("download manifest must be a JSON object".into());
    }
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let manifest = T::deserialize(&mut de)?;
    de.end()?;
    Ok(manifest)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let reader = BufReader::new(File::open(path)?);
    let mut de = serde_json::Deserializer::from_reader(reader);
    let value = T::deserialize(&mut de)?;
    de.end()?;
    Ok(value)
}

fn filename(value: &str) -> Result<&str> {
    if value.is_empty()
        || value.contains(['/', '\\', ':'])
        || !matches!(
            Path::new(value).components().next(),
            Some(Component::Normal(_))
        )
        || Path::new(value).components().count() != 1
    {
        return Err("source filename must be a single relative filename".into());
    }
    Ok(value)
}
fn valid_sha(value: &str) -> Result<()> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("invalid SHA-256 identifier".into());
    }
    Ok(())
}

// Adapted from fadden/as_at.py::_literal and quote_in_text at the recorded upstream revision.
fn literal(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    text.nfkc().collect::<String>().replace('\u{2010}', "-")
}

fn schema_version(connection: &Connection) -> Result<i64> {
    Ok(connection
        .prepare_cached("PRAGMA user_version")?
        .query_row([], |row| row.get(0))?)
}

/// The refusal every command and MCP tool gives when `root` has no index, naming the
/// commands that build one.
fn snapshot_missing(root: &Path) -> Option<String> {
    let built = root.join("index.sqlite3").is_file();
    let root = root.display();
    (!built).then(|| {
        format!(
            "snapshot_missing: {root} has no index.sqlite3. Build it with `aasb-corpus build {root}`; \
             if {root} has no extracted/ folder yet, first run `aasb-corpus extract {root}` \
             (built with `--features extract`) and `python -X utf8 tools/second_reader.py {root}` \
             from a Python environment with pypdf (README, 'Rebuild a new snapshot')."
        )
    })
}

fn open(root: &Path) -> Result<Connection> {
    if let Some(guidance) = snapshot_missing(root) {
        return Err(guidance.into());
    }
    let connection =
        Connection::open_with_flags(root.join("index.sqlite3"), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // Version 1 lacks the stem table and version 2 the paragraph table; both stay usable,
    // so citations keep their index digests.
    if !(1..=4).contains(&schema_version(&connection)?) {
        return Err("unsupported corpus schema".into());
    }
    // Let SQLite read up to 256 MiB of this read-only snapshot through the
    // OS page cache. The build connection never maps the file for writing.
    connection.execute_batch("PRAGMA mmap_size=268435456;")?;
    Ok(connection)
}

fn stats(connection: &Connection) -> Result<Value> {
    let count = |sql: &str| -> Result<i64> { Ok(connection.query_row(sql, [], |row| row.get(0))?) };
    let mut empty_pages = 0;
    let mut statement = connection.prepare("SELECT text FROM pages WHERE needs_review=1")?;
    for text in statement.query_map([], |row| row.get::<_, String>(0))? {
        if text?.trim().is_empty() {
            empty_pages += 1;
        }
    }
    let mut result = json!({"documents":count("SELECT count(*) FROM documents")?,
        "pages":count("SELECT count(*) FROM pages")?,
        "review_pages":count("SELECT count(*) FROM pages WHERE needs_review=1")?,
        "empty_pages":empty_pages});
    if schema_version(connection)? >= 3 {
        result["paragraphs"] = json!(count("SELECT count(*) FROM paragraphs")?);
    }
    Ok(result)
}

const DEFAULT_SEARCH_LIMIT: u32 = 20;

#[derive(Debug)]
struct QueryOptions {
    standard: Option<String>,
    version: Option<String>,
    as_at: Option<String>,
    limit: u32,
    offset: i64,
    stem: bool,
    paragraphs: bool,
}

impl Default for QueryOptions {
    fn default() -> Self {
        Self {
            standard: None,
            version: None,
            as_at: None,
            limit: DEFAULT_SEARCH_LIMIT,
            offset: 0,
            stem: false,
            paragraphs: false,
        }
    }
}

const AS_AT_BOUNDARY: &str = "superseded and validity restate catalogue period text against as_at; null means the source did not state a readable period or rows disagreed. superseded_by lists versions starting at applies_before regardless of as_at. They do not decide reporting-period applicability.";

impl QueryOptions {
    fn parse(arguments: &[String]) -> Result<Self> {
        let mut options = Self::default();
        let mut seen = std::collections::BTreeSet::new();
        let (pairs, remainder) = arguments.as_chunks::<2>();
        for pair in pairs {
            if !seen.insert(pair[0].as_str()) {
                return Err(format!("duplicate option: {}", pair[0]).into());
            }
            match pair[0].as_str() {
                "--standard" if !pair[1].trim().is_empty() => {
                    options.standard = Some(pair[1].clone())
                }
                "--version" => {
                    valid_sha(&pair[1])?;
                    options.version = Some(pair[1].clone());
                }
                "--as-at" => {
                    options.as_at = Some(parse_as_at(&pair[1])?);
                }
                "--limit" => options.limit = pair[1].parse()?,
                "--offset" => options.offset = pair[1].parse()?,
                _ => return Err(format!("invalid option: {}", pair[0]).into()),
            }
        }
        if !remainder.is_empty() {
            return Err("each option requires a value".into());
        }
        options.validate()?;
        Ok(options)
    }

    fn validate(&self) -> Result<()> {
        if !(1..=100).contains(&self.limit)
            || self.offset < 0
            || self.offset.checked_add(i64::from(self.limit)).is_none()
        {
            return Err("limit must be 1..100 and offset a non-negative supported integer".into());
        }
        Ok(())
    }

    fn filters(&self) -> Value {
        let mut filters = json!({"standard": self.standard, "version": self.version});
        if let Some(as_at) = &self.as_at {
            filters["as_at"] = json!(as_at);
        }
        filters
    }
}

fn standard_key(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect()
}

fn matches_standard(metadata: &[Value], wanted_key: &str) -> bool {
    metadata.iter().any(|m| {
        m["standard"]
            .as_str()
            .is_some_and(|s| standard_key(s) == wanted_key)
    })
}

fn matching_documents(connection: &Connection, options: &QueryOptions) -> Result<Vec<Value>> {
    let sql = if options.version.is_some() {
        "SELECT sha256,page_count,aliases,metadata FROM documents WHERE sha256=?1"
    } else {
        "SELECT sha256,page_count,aliases,metadata FROM documents ORDER BY sha256"
    };
    let wanted = options.standard.as_deref().map(standard_key);
    let mut statement = connection.prepare_cached(sql)?;
    let rows = statement.query_map(rusqlite::params_from_iter(options.version.iter()), |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u32>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })?;
    let mut documents = Vec::new();
    let mut version_exists = options.version.is_none();
    for row in rows {
        let (sha, count, aliases, metadata) = row?;
        version_exists = true;
        let metadata: Vec<Value> = serde_json::from_str(&metadata)?;
        if wanted
            .as_deref()
            .is_some_and(|w| !matches_standard(&metadata, w))
        {
            continue;
        }
        let mut document = json!({"document_sha256":sha,"page_count":count,
            "sources":serde_json::from_str::<Value>(&aliases)?,"version_metadata":&metadata});
        attach_document_facts(
            connection,
            &sha,
            &metadata,
            options.as_at.as_deref(),
            &mut document,
        )?;
        documents.push(document);
    }
    if !version_exists {
        return Err("version is not present in this snapshot".into());
    }
    Ok(documents)
}

fn catalogue(connection: &Connection, options: &QueryOptions) -> Result<Value> {
    let documents = matching_documents(connection, options)?;
    let total = documents.len();
    let results: Vec<_> = documents
        .into_iter()
        .skip(usize::try_from(options.offset).unwrap_or(usize::MAX))
        .take(options.limit as usize)
        .collect();
    let has_more = i128::from(options.offset) + i128::from(options.limit) < total as i128;
    let boundary = if options.as_at.is_some() {
        "Version identifiers are exact PDF hashes. Catalogue dates do not determine applicability; validity restates them against as_at. Standard filters select principal documents, not related amendments."
    } else {
        "Version identifiers are exact PDF hashes. Catalogue dates do not determine applicability; validity only restates them against the catalogue's retrieval date. Standard filters select principal documents, not related amendments."
    };
    let mut result = json!({"results":results,"filters":options.filters(),"total_documents":total,
        "limit":options.limit,"offset":options.offset,"has_more":has_more,
        "next_offset":has_more.then_some(options.offset + i64::from(options.limit)),
        "boundary":boundary});
    if options.as_at.is_some() {
        result["as_at_boundary"] = json!(AS_AT_BOUNDARY);
    }
    Ok(result)
}

#[derive(Default)]
struct SearchCache {
    schema_version: Option<i64>,
    known_versions: std::collections::HashSet<String>,
    pages: std::collections::HashMap<String, Option<(i64, i64)>>,
    paragraphs: std::collections::HashMap<String, Option<(i64, i64)>>,
    documents: std::collections::HashMap<String, (Value, Vec<Value>)>,
    standards: std::collections::HashMap<String, String>,
}

#[cfg(feature = "extract")]
fn extract_command(root: &Path) -> Result<Value> {
    extract::command(root, &extract::PdfInspector::from_env()?)
}
#[cfg(not(feature = "extract"))]
fn extract_command(_: &Path) -> Result<Value> {
    Err(
        "extract is not in this build; build with `cargo build --release --features extract`"
            .into(),
    )
}

fn run_search(connection: &Connection, query: &str, raw_flags: &[String]) -> Result<Value> {
    let mut words = raw_flags.to_vec();
    let stem = take_flag(&mut words, "--stem");
    let paragraphs = take_flag(&mut words, "--paragraphs");
    let mut options = QueryOptions::parse(&words)?;
    options.stem = stem;
    options.paragraphs = paragraphs;
    search(connection, query, &options)
}

fn run_verify_quote(root: &Path, connection: &Connection, arguments: &[String]) -> Result<Value> {
    let (positional, as_at) = if arguments.len() >= 4 && arguments[arguments.len() - 2] == "--as-at"
    {
        (
            &arguments[..arguments.len() - 2],
            Some(parse_as_at(&arguments[arguments.len() - 1])?),
        )
    } else {
        (arguments, None)
    };
    match positional {
        [sha, quote] => verify_quote(root, connection, sha, None, quote, as_at.as_deref()),
        [sha, page_arg, quote] => verify_quote(
            root,
            connection,
            sha,
            Some(page_arg.parse()?),
            quote,
            as_at.as_deref(),
        ),
        _ => Err("invalid command or arguments".into()),
    }
}

const USAGE: &str = "usage: aasb-corpus <extract|build|stats|catalogue|browse|search|paragraph|page|verify-quote|verify|checklist|gap-check|mcp|stale> SNAPSHOT [arguments]";

fn immediate_output(arguments: &[String]) -> Option<String> {
    match arguments
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--version"] => Some(format!("aasb-corpus {}", env!("CARGO_PKG_VERSION"))),
        ["--help"] | ["-h"] => Some(USAGE.to_owned()),
        _ => None,
    }
}

fn run(arguments: &[String]) -> Result<Value> {
    if arguments.len() < 2 || arguments[0].starts_with('-') {
        return Err(USAGE.into());
    }
    let root = Path::new(&arguments[1]);
    match (arguments[0].as_str(), arguments.len()) {
        ("extract", 2) => return extract_command(root),
        ("build", 2) => return build(root),
        ("stale", _) => return stale::command(root, &arguments[2..]),
        _ => {}
    }
    let connection = open(root)?;
    run_indexed(root, &connection, arguments)
}

fn run_indexed(root: &Path, connection: &Connection, arguments: &[String]) -> Result<Value> {
    match arguments
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["stats", _] => stats(connection),
        ["catalogue", _, ..] => catalogue(connection, &QueryOptions::parse(&arguments[2..])?),
        ["browse", _, ..] => {
            let mut flags = arguments[2..].to_vec();
            let references = take_flag(&mut flags, "--references");
            QueryOptions::parse(&flags)
                .and_then(|options| browse::document(connection, &options, references))
        }
        ["search", _, query, ..] => run_search(connection, query, &arguments[3..]),
        ["paragraph", _, doc, label, ..] => {
            let (context, as_at) = paragraph_options(&arguments[4..])?;
            paragraph(root, connection, doc, label, context, as_at.as_deref())
        }
        ["page", _, doc, num, ..] => {
            let as_at = optional_as_at_arg(&arguments[4..])?;
            page(connection, doc, num.parse()?, as_at.as_deref())
        }
        ["verify", _] => verify(root, connection),
        ["checklist", _, doc] => checklist::checklist(connection, doc),
        ["gap-check", _, doc, path] => gap_check(connection, doc, path),
        ["verify-quote", _, _, _, ..] => run_verify_quote(root, connection, &arguments[2..]),
        _ => Err("invalid command or arguments".into()),
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let Some(output) = immediate_output(&arguments) {
        println!("{output}");
        return;
    }
    // The server owns stdout, so it prints no result of its own.
    let outcome = if arguments.len() == 2 && arguments[0] == "mcp" {
        mcp::serve(Path::new(&arguments[1])).map(|()| None)
    } else {
        run(&arguments).map(Some)
    };
    match outcome {
        Ok(Some(value)) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&value).expect("JSON output")
            );
            if arguments[0] == "stale" {
                std::process::exit(stale::exit_code(&value));
            }
            if arguments[0] == "verify-quote" && value["grade"] == "none" {
                std::process::exit(1);
            }
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

mod quote;
use quote::{MAX_QUOTE_CHARS, MAX_QUOTE_WORDS, PreparedQuote, QuoteScratch, grade_rank};
mod build;
use build::{build, metadata_for, pages_match, paragraph_rows};
mod facts;
use facts::{
    CitationRow, DERIVED_BOUNDARY, citation_rows, cited_by, derive_facts, document_facts,
    insert_facts,
};
mod search;
use search::{
    apply_as_at, attach_dated_validity, attach_document_facts, attach_optional_as_at,
    document_bounds, parse_as_at, search, search_with_cache,
};
mod ranking;
use ranking::search_hits;
mod second_reader;
use second_reader::{SecondReaderIndex, second_reading};
mod lookup;
use lookup::{
    aliases_metadata, document_pages, optional_as_at_arg, page, paragraph, paragraph_options,
    require_paragraph_table, take_flag,
};
mod evidence;
use evidence::{source_problems, verify_quote};
mod verify;
use verify::{check_integrity, verify};

#[cfg(test)]
mod tests;
