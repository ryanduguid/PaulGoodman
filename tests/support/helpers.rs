// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Independent test digest and resolved temp-directory helpers.
#![allow(dead_code)]

use sha2::{Digest, Sha256};

/// Lower-case SHA-256 hex digest computed independently from `src/fadden`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn sha256_id(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(bytes))
}

/// A temporary directory under the resolved temp path: macOS keeps `$TMPDIR` behind
/// the `/var` link, and stages refuse paths with a link among their ancestors.
pub fn tempdir() -> tempfile::TempDir {
    let base = std::env::temp_dir();
    // Windows resolves to a `\?\` path no stage accepts, and has no link to resolve.
    let base = if cfg!(windows) {
        base
    } else {
        base.canonicalize().unwrap()
    };
    tempfile::Builder::new().tempdir_in(base).unwrap()
}
