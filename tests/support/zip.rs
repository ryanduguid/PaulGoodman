// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Synthetic ZIP/EPUB archive and checkout fixtures shared across fadden tests.
#![allow(dead_code)]

use std::path::PathBuf;

use tax_radar_au::pyzlib::crc32;

/// A ZIP archive of (name, method, stored bytes, uncompressed bytes) members.
pub fn zip_bytes(members: &[(&str, u16, &[u8], &[u8])]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for &(name, method, data, plain) in members {
        let name = name.as_bytes();
        let sizes = [crc32(plain, 0), data.len() as u32, plain.len() as u32];
        let offset = out.len() as u32;
        out.extend(b"PK\x03\x04");
        for v in [20u16, 0, method, 0, 33] {
            out.extend(v.to_le_bytes());
        }
        sizes.iter().for_each(|v| out.extend(v.to_le_bytes()));
        for v in [name.len() as u16, 0] {
            out.extend(v.to_le_bytes());
        }
        out.extend(name);
        out.extend(data);
        central.extend(b"PK\x01\x02");
        for v in [20u16, 20, 0, method, 0, 33] {
            central.extend(v.to_le_bytes());
        }
        sizes.iter().for_each(|v| central.extend(v.to_le_bytes()));
        for v in [name.len() as u16, 0, 0, 0, 0] {
            central.extend(v.to_le_bytes());
        }
        for v in [0u32, offset] {
            central.extend(v.to_le_bytes());
        }
        central.extend(name);
    }
    let (start, size, count) = (out.len() as u32, central.len() as u32, members.len() as u16);
    out.extend(central);
    out.extend(b"PK\x05\x06");
    for v in [0u16, 0, count, count] {
        out.extend(v.to_le_bytes());
    }
    for v in [size, start] {
        out.extend(v.to_le_bytes());
    }
    out.extend(0u16.to_le_bytes());
    out
}

/// Stored EPUB archive with each body written as `document_N.xhtml`.
pub fn epub_bytes(bodies: &[&str]) -> Vec<u8> {
    let names: Vec<String> = (1..=bodies.len())
        .map(|i| format!("document_{i}.xhtml"))
        .collect();
    let entries: Vec<(&str, u16, &[u8], &[u8])> = names
        .iter()
        .zip(bodies.iter())
        .map(|(n, b)| (n.as_str(), 0, b.as_bytes(), b.as_bytes()))
        .collect();
    zip_bytes(&entries)
}

/// Source-checkout directories shared by `download` and `retry13` tests.
pub struct Checkout {
    _dir: tempfile::TempDir,
    pub scratch: PathBuf,
    pub epub: PathBuf,
}

pub fn checkout() -> Checkout {
    let dir = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    let scratch = proj.join("fadden");
    let epub = proj.join("corpus").join("epub");
    std::fs::create_dir_all(&scratch).unwrap();
    std::fs::create_dir_all(&epub).unwrap();
    std::fs::write(proj.join("pyproject.toml"), "x\n").unwrap();
    std::fs::write(proj.join("VERSION"), "x\n").unwrap();
    Checkout {
        _dir: dir,
        scratch,
        epub,
    }
}
