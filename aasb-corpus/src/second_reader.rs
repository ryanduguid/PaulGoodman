// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move second reader logic into its own module.

use super::{
    BufRead, BufReader, Deserialize, Digest, Document, File, HashMap, HashSet, MAX_MANIFEST_BYTES,
    Path, PathBuf, Result, Sha256, Sources, filename, hash, pages_match, parse_manifest,
    read_bounded, read_json, valid_sha,
};

#[derive(Deserialize)]
pub(super) struct SecondReader {
    pub(super) schema_version: u32,
    pub(super) reader: String,
    pub(super) reader_version: String,
    pub(super) source_manifest_sha256: String,
    pub(super) documents: Vec<Document>,
    pub(super) failures: Vec<ReaderFailure>,
}
#[derive(Deserialize)]
pub(super) struct ReaderFailure {
    pub(super) sha256: String,
}
#[derive(Deserialize)]
struct Reading {
    page: u32,
    text: String,
}

pub(super) struct SecondReaderIndex {
    pub(super) reader_label: String,
    pub(super) folder: PathBuf,
    pub(super) documents: HashMap<String, (u32, String)>,
    pub(super) failures: HashSet<String>,
}

pub(super) fn check_second_reader(root: &Path, manifest: &SecondReader) -> Result<()> {
    if manifest.schema_version != 1
        || manifest.reader != "pypdf"
        || manifest.reader_version.trim().is_empty()
    {
        return Err("unsupported second-reader manifest".into());
    }
    let source_bytes = read_bounded(&root.join("source/manifest.json"), MAX_MANIFEST_BYTES)?;
    if hash(&source_bytes) != manifest.source_manifest_sha256 {
        return Err("second reading was made from a different source manifest".into());
    }
    let sources: Sources = parse_manifest(&source_bytes)?;
    let mut expected = HashMap::with_capacity(sources.files.len());
    for source in &sources.files {
        filename(&source.filename)?;
        valid_sha(&source.sha256)?;
        let count = expected
            .entry(source.sha256.as_str())
            .or_insert(source.page_count);
        if source.page_count == 0 || *count != source.page_count {
            return Err("invalid or conflicting source page count".into());
        }
    }
    let recorded = manifest.documents.iter().map(|d| d.sha256.as_str());
    let failed = manifest.failures.iter().map(|f| f.sha256.as_str());
    if !recorded
        .chain(failed)
        .all(|digest| expected.remove(digest).is_some())
        || !expected.is_empty()
    {
        return Err("second reading does not cover each source document exactly once".into());
    }
    Ok(())
}

impl SecondReaderIndex {
    pub(super) fn load(root: &Path) -> Result<Option<Self>> {
        let folder = root.join("second-reader");
        if !folder.exists() {
            return Ok(None);
        }
        let manifest: SecondReader = read_json(&folder.join("manifest.json"))?;
        check_second_reader(root, &manifest)?;
        let reader_label = format!("{} {}", manifest.reader, manifest.reader_version);
        let documents = manifest
            .documents
            .into_iter()
            .map(|d| (d.sha256, (d.page_count, d.pages_sha256)))
            .collect();
        let failures = manifest.failures.into_iter().map(|f| f.sha256).collect();
        Ok(Some(Self {
            reader_label,
            folder,
            documents,
            failures,
        }))
    }

    pub(super) fn reading(
        &self,
        sha: &str,
        page_count: usize,
    ) -> Result<Option<(String, Vec<String>)>> {
        if self.failures.contains(sha) {
            return Ok(None);
        }
        let (expected_pages, expected_sha) = self
            .documents
            .get(sha)
            .ok_or("document is not in the second reading")?;
        let path = self.folder.join(sha).join("pages.jsonl");
        let mut reader = BufReader::with_capacity(65_536, File::open(&path)?);
        let mut hasher = Sha256::new();
        let mut line = String::new();
        let mut pages = Vec::new();
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                break;
            }
            hasher.update(line.as_bytes());
            let reading: Reading = serde_json::from_str(&line)?;
            if reading.page as usize != pages.len() + 1 {
                return Err("second reading has a missing, duplicated or reordered page".into());
            }
            pages.push(reading.text);
        }
        if !pages_match(&path, hasher, expected_sha)? {
            return Err("second-reader pages changed".into());
        }
        if pages.len() != page_count || *expected_pages as usize != page_count {
            return Err("second-reader page coverage differs".into());
        }
        Ok(Some((self.reader_label.clone(), pages)))
    }
}

/// Loads one PDF's independent page texts from `tools/second_reader.py`. `None` means the
/// snapshot has no `second-reader` folder or pypdf's failure on this PDF is recorded; a
/// changed, stale, incomplete or unknown reading is an error.
pub(super) fn second_reading(
    root: &Path,
    sha: &str,
    page_count: usize,
) -> Result<Option<(String, Vec<String>)>> {
    match SecondReaderIndex::load(root)? {
        Some(index) => index.reading(sha, page_count),
        None => Ok(None),
    }
}
