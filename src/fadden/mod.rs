// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! The corpus builder stages ported from the Python `fadden` package.
//!
//! Each stage keeps its Python command line: the program name, arguments,
//! messages and exit statuses of `python -m fadden <stage>`, which forwards a
//! ported stage to this binary. A Python exception a stage did not catch
//! printed a traceback and exited 1; here it prints the traceback's last line,
//! `<Exception>: <message>`, and exits 1.
pub mod as_at;
pub mod authorities;
pub mod capture_register;
pub mod check_current;
pub mod cli;
pub mod compare_builds;
pub mod compilations;
pub mod corpus_paths;
pub mod diff;
pub mod discover;
pub mod dist;
pub mod dist_verify;
pub mod download;
pub mod epub;
pub mod extract;
pub mod extract_doc;
pub mod finalize;
pub mod http;
pub mod iso;
pub mod live_evidence;
pub mod monitor_contract;
pub mod pii;
pub mod pii_scan;
pub mod probe13;
pub mod publication_bundles;
pub mod quick;
pub mod quotes;
pub mod rates;
pub mod retry13;
pub mod rulings;
pub mod rulings_dist;
pub mod rulings_targets;
pub mod search;
pub mod stage3a_diagnostics;
pub mod state;
pub mod state_robots;
pub mod state_tas;
pub mod state_xml;
pub mod versions;
pub mod witness;

use crate::py;
use crate::pyjson::{Json, PyStr};
use crate::pyos::{OsError, Style};
use crate::pypath::PyPath;
use crate::pyvalue::{self, type_name};
use num_bigint::BigInt;

pub use crate::sha256_hex;

pub(crate) fn pts(text: &str) -> Vec<u32> {
    text.chars().map(u32::from).collect()
}

pub(crate) fn write_new(path: &PyPath, bytes: &[u8]) -> Result<(), Exc> {
    use std::io::Write;
    let mut file = crate::pyos::create_new(&path.display(), false)?;
    file.write_all(bytes)
        .map_err(OsError::with(None, Style::Errno))?;
    Ok(())
}

/// `int(value)` for a truthy decoded JSON value.
pub(crate) fn py_int(value: &Json) -> Result<BigInt, Exc> {
    match value {
        Json::Float(f) if f.is_nan() => Err(Exc::value("cannot convert float NaN to integer")),
        Json::Float(f) if f.is_infinite() => Err(Exc::Overflow(
            "cannot convert float infinity to integer".into(),
        )),
        Json::Float(f) => Ok(pyvalue::float_to_int(f.trunc())),
        Json::Str(PyStr::Text(s)) => py::parse_int(s, 10).map_err(Exc::value),
        Json::Str(PyStr::Lone(cps)) => Err(Exc::value(py::invalid_int_literal(
            10,
            &pyvalue::repr_points(cps),
        ))),
        Json::Array(_) | Json::Object(_) | Json::Null => Err(Exc::Type(format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{}'",
            type_name(value)
        ))),
        Json::Bool(b) => Ok(BigInt::from(u8::from(*b))),
        Json::Int(i) => Ok(i.clone()),
    }
}

/// `len(value)`.
pub(crate) fn py_len(value: &Json) -> Result<usize, Exc> {
    match value {
        Json::Array(items) => Ok(items.len()),
        Json::Object(pairs) => Ok(pairs.len()),
        Json::Str(s) => Ok(s.code_points().len()),
        other => Err(Exc::Type(format!(
            "object of type '{}' has no len()",
            type_name(other)
        ))),
    }
}

/// A Python exception a stage raises.
#[derive(Debug)]
pub enum Exc {
    /// `ValueError` or a subclass, named by `class`.
    Value {
        class: &'static str,
        message: String,
    },
    Os(OsError),
    Type(String),
    Attribute(String),
    Key(String),
    Runtime(String),
    UnicodeEncode(String),
    Overflow(String),
    /// `sqlite3.Error`, which the stages catch.
    Sqlite(String),
    /// `RecursionError`, a `RuntimeError` no stage catches.
    Recursion(String),
    /// `shutil.Error` or `shutil.SpecialFileError`, named by `class`.
    Shutil {
        class: &'static str,
        message: String,
    },
    /// Any other exception, named by `class`, that callers catch only as
    /// `Exception` (`DownloadError`, `zipfile.BadZipFile`).
    Other {
        class: &'static str,
        message: String,
    },
    /// An exception with the notes `add_note` gave it, which a traceback
    /// prints after the message, one per line.
    Noted(Box<Exc>, Vec<String>),
}

impl Exc {
    pub fn value(message: impl Into<String>) -> Exc {
        Exc::class_value("ValueError", message)
    }

    /// The `ValueError` subclass named `class`.
    pub fn class_value(class: &'static str, message: impl Into<String>) -> Exc {
        Exc::Value {
            class,
            message: message.into(),
        }
    }

    /// The message, if this is the `ValueError` subclass named `class`.
    pub fn value_message(&self, class: &str) -> Option<&str> {
        match self {
            Exc::Value { class: c, message } if *c == class => Some(message),
            _ => None,
        }
    }

    /// The exception's class as a traceback's last line names it.
    pub fn class(&self) -> &str {
        match self {
            Exc::Value { class, .. } => class,
            Exc::Os(error) => error.class(),
            Exc::Type(_) => "TypeError",
            Exc::Attribute(_) => "AttributeError",
            Exc::Key(_) => "KeyError",
            Exc::Runtime(_) => "RuntimeError",
            Exc::UnicodeEncode(_) => "UnicodeEncodeError",
            Exc::Overflow(_) => "OverflowError",
            Exc::Sqlite(_) => "sqlite3.Error",
            Exc::Recursion(_) => "RecursionError",
            Exc::Shutil { class, .. } | Exc::Other { class, .. } => class,
            Exc::Noted(error, _) => error.class(),
        }
    }

    pub fn is_value(&self) -> bool {
        matches!(self, Exc::Value { .. })
    }

    /// `self.add_note(note)`.
    pub fn noted(self, note: String) -> Exc {
        match self {
            Exc::Noted(error, mut notes) => {
                notes.push(note);
                Exc::Noted(error, notes)
            }
            error => Exc::Noted(Box::new(error), vec![note]),
        }
    }
}

impl std::fmt::Display for Exc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Exc::Value { message, .. }
            | Exc::Type(message)
            | Exc::Attribute(message)
            | Exc::Runtime(message)
            | Exc::UnicodeEncode(message)
            | Exc::Overflow(message)
            | Exc::Sqlite(message)
            | Exc::Recursion(message)
            | Exc::Shutil { message, .. }
            | Exc::Other { message, .. } => f.write_str(message),
            Exc::Key(message) => f.write_str(message),
            Exc::Os(error) => f.write_str(&error.text),
            Exc::Noted(error, notes) => {
                write!(f, "{error}")?;
                notes.iter().try_for_each(|note| write!(f, "\n{note}"))
            }
        }
    }
}

impl From<OsError> for Exc {
    fn from(error: OsError) -> Self {
        Exc::Os(error)
    }
}

impl From<crate::pyos::NotUnicode> for Exc {
    fn from(error: crate::pyos::NotUnicode) -> Self {
        Exc::value(format!(
            "file name is not valid Unicode: {}",
            crate::py::repr_str(&error.0)
        ))
    }
}

impl From<crate::pyio::ReadError> for Exc {
    fn from(error: crate::pyio::ReadError) -> Self {
        match error {
            crate::pyio::ReadError::Os(error) => Exc::Os(error),
            crate::pyio::ReadError::Decode(message) => Exc::Value {
                class: "UnicodeDecodeError",
                message,
            },
        }
    }
}

/// The `RecursionError` `json.dump` raises at a stage's depth limit. Its
/// encoder is pure Python, one frame per nested container, so each stage's
/// limit follows its call stack under `python -m fadden`.
pub fn too_deep() -> Exc {
    Exc::Recursion("maximum recursion depth exceeded".into())
}

/// `json.dump`'s recursion stop as CPython 3.15 raises it: the pure-Python
/// encoder takes a frame per container, so a container `limit` levels down
/// raises `RecursionError`, and each enclosing list or dict adds a note naming
/// the item, innermost first. Items are visited in encoding order, so the
/// first too-deep container is the one Python meets.
pub fn refuse_deeper_than(value: &Json, limit: usize) -> Result<(), Exc> {
    fn walk(value: &Json, level: usize, limit: usize) -> Result<(), Exc> {
        match value {
            Json::Array(_) | Json::Object(_) if level >= limit => Err(too_deep()),
            Json::Array(items) => items.iter().enumerate().try_for_each(|(i, item)| {
                walk(item, level + 1, limit)
                    .map_err(|e| e.noted(format!("when serializing list item {i}")))
            }),
            Json::Object(pairs) => pairs.iter().try_for_each(|(key, item)| {
                walk(item, level + 1, limit).map_err(|e| {
                    let key = crate::pyvalue::repr_points(&key.code_points());
                    e.noted(format!("when serializing dict item {key}"))
                })
            }),
            _ => Ok(()),
        }
    }
    walk(value, 0, limit)
}

/// A JSON text `json.loads` refused, as its exception.
pub fn json_error(error: crate::pyjson::DecodeError) -> Exc {
    match error {
        crate::pyjson::DecodeError::Invalid(message)
            if message.starts_with("Exceeds the limit") =>
        {
            Exc::value(message)
        }
        crate::pyjson::DecodeError::Invalid(message) => Exc::Value {
            class: "json.decoder.JSONDecodeError",
            message,
        },
        crate::pyjson::DecodeError::Duplicate => Exc::value("duplicate JSON member"),
        crate::pyjson::DecodeError::Recursion(kind) => Exc::Recursion(format!(
            "maximum recursion depth exceeded while decoding a JSON {kind} from a unicode string"
        )),
    }
}

/// What a stage printed and the status it exited with.
#[derive(Default)]
pub struct Run {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub code: i32,
    /// Set by the binary: `flush` then writes to the process's stdout.
    pub live: bool,
}

impl Run {
    /// `print(..., flush=True)`: in the binary, what the stage has printed
    /// reaches stdout now rather than at exit; elsewhere it stays collected.
    pub fn flush(&mut self) {
        if self.live {
            cli::write_stdout(&std::mem::take(&mut self.stdout));
        }
    }

    /// `print(..., file=sys.stderr, flush=True)`: in the binary, what the
    /// stage has written reaches stderr now rather than at exit.
    pub fn eflush(&mut self) {
        if self.live {
            cli::write_stderr(&std::mem::take(&mut self.stderr));
        }
    }

    /// `print(text)` to stdout; a surrogate stdout cannot encode stops the run.
    pub fn print_points(&mut self, points: &[u32]) -> Result<(), Exc> {
        let bytes = crate::pyvalue::encode_print(points).map_err(Exc::UnicodeEncode)?;
        self.stdout.extend_from_slice(&bytes);
        self.stdout.push(b'\n');
        Ok(())
    }

    pub fn print(&mut self, text: &str) {
        self.stdout.extend_from_slice(text.as_bytes());
        self.stdout.push(b'\n');
    }

    pub fn eprint(&mut self, text: &str) {
        self.stderr.extend_from_slice(text.as_bytes());
        self.stderr.push(b'\n');
    }

    /// An exception the stage did not catch: the traceback's last line, exit 1.
    pub fn uncaught(&mut self, error: &Exc) -> i32 {
        self.eprint(&format!("{}: {error}", error.class()));
        1
    }
}

/// `value.get(field)` on a dict, or the AttributeError `.get` raises otherwise.
pub fn get<'a>(title: &'a Json, field: &str) -> Result<Option<&'a Json>, Exc> {
    match title {
        Json::Object(_) => Ok(title.get(field)),
        other => Err(Exc::Attribute(format!(
            "'{}' object has no attribute 'get'",
            type_name(other)
        ))),
    }
}

/// The items `for item in value` sees.
pub fn iterate(titles: &Json) -> Result<Vec<Json>, Exc> {
    match titles {
        Json::Array(items) => Ok(items.clone()),
        // A dict iterates its keys and a str its characters, all strs.
        Json::Object(pairs) => Ok(pairs.iter().map(|(k, _)| Json::Str(k.clone())).collect()),
        Json::Str(s) => Ok(s
            .code_points()
            .into_iter()
            .map(|cp| Json::Str(crate::pyjson::PyStr::from_code_points(vec![cp])))
            .collect()),
        other => Err(Exc::Type(format!(
            "'{}' object is not iterable",
            type_name(other)
        ))),
    }
}

/// `value[key]` for a str key, with the exception Python raises otherwise.
pub fn getitem<'a>(value: &'a Json, key: &str) -> Result<&'a Json, Exc> {
    match value {
        Json::Object(_) => value
            .get(key)
            .ok_or_else(|| Exc::Key(crate::py::repr_str(key))),
        Json::Array(_) => Err(Exc::Type(
            "list indices must be integers or slices, not str".into(),
        )),
        Json::Str(_) => Err(Exc::Type(
            "string indices must be integers, not 'str'".into(),
        )),
        other => Err(Exc::Type(format!(
            "'{}' object is not subscriptable",
            type_name(other)
        ))),
    }
}

/// First `n` Unicode scalars of `text`, matching Python `text[:n]`.
pub(crate) fn head_str(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

/// `value[:n]`, or the exception slicing raises.
pub fn head(value: &Json, n: usize) -> Result<Json, Exc> {
    match value {
        Json::Str(s) => Ok(Json::Str(crate::pyjson::PyStr::from_code_points(
            s.code_points().into_iter().take(n).collect(),
        ))),
        Json::Array(items) => Ok(Json::Array(items.iter().take(n).cloned().collect())),
        Json::Object(_) => Err(Exc::Key(format!("slice(None, {n}, None)"))),
        other => Err(Exc::Type(format!(
            "'{}' object is not subscriptable",
            type_name(other)
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_helpers_cover_containers_rounding_and_duplicate_json_error() {
        assert_eq!(
            json_error(crate::pyjson::DecodeError::Duplicate).to_string(),
            "duplicate JSON member"
        );
        assert_eq!(
            iterate(&Json::str("ab")).unwrap(),
            vec![Json::str("a"), Json::str("b")]
        );
        assert!(iterate(&Json::Int(1.into())).is_err());
        assert!(getitem(&Json::Array(vec![]), "k").is_err());
        assert!(getitem(&Json::str("a"), "k").is_err());
        assert_eq!(
            head(&Json::Array(vec![Json::Null, Json::Bool(true)]), 1).unwrap(),
            Json::Array(vec![Json::Null])
        );
        assert!(head(&Json::obj([]), 1).is_err());
        assert!(head(&Json::Int(1.into()), 1).is_err());
    }
}
