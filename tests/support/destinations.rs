// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The things that can appear at a path a no-replace rename must not overwrite.
#![allow(dead_code)]

use std::path::Path;

/// How to make a destination at a path that does not exist.
pub type Make = fn(&Path);

/// Each kind of destination, with how to make one at a path that does not exist.
pub fn kinds() -> Vec<(&'static str, Make)> {
    let mut kinds: Vec<(&'static str, Make)> = vec![
        ("empty directory", |p| std::fs::create_dir(p).unwrap()),
        ("file", |p| std::fs::write(p, b"keep").unwrap()),
        ("non-empty directory", |p| {
            std::fs::create_dir(p).unwrap();
            std::fs::write(p.join("keep"), b"keep").unwrap();
        }),
    ];
    #[cfg(unix)]
    kinds.push(("symlink", |p| {
        std::os::unix::fs::symlink("elsewhere", p).unwrap();
    }));
    kinds
}

/// What is at `path`, without following a link.
pub fn describe(path: &Path) -> String {
    let details = std::fs::symlink_metadata(path).unwrap();
    if details.is_symlink() {
        format!("link {:?}", std::fs::read_link(path).unwrap())
    } else if details.is_dir() {
        let mut names: Vec<_> = std::fs::read_dir(path)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        format!("dir {names:?}")
    } else {
        format!("file {:?}", std::fs::read(path).unwrap())
    }
}
