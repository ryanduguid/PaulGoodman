// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The PaulGoodman tooling ported from Python.
pub mod argparse;
mod argtheme;
pub mod fadden;
pub mod html;
pub mod htmlparser;
pub mod py;
pub mod pydatetime;
pub mod pyio;
pub mod pyjson;
pub mod pyos;
pub mod pypath;
pub mod pyre;
pub mod pysort;
mod pytext;
mod pyunicode;
pub mod pyurl;
pub mod pyvalue;
pub mod pyzlib;
pub mod radar;
mod termsize;
mod textwrap;

use sha2::{Digest, Sha256};

/// `hashlib.sha256(bytes).hexdigest()`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
