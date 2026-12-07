//! `open(path, encoding="utf-8")` as CPython 3.15 reads it.
//!
//! Text mode decodes strictly and translates `\r\n` and `\r` to `\n`. Reading
//! line by line decodes 8,192-byte chunks, carrying an incomplete trailing
//! sequence into the next chunk, so a decoding error is raised only when the
//! line reader reaches its chunk, and its position counts from that chunk's
//! input. Reading the whole file decodes it at once.
use std::fs::File;
use std::io::{self, Read};

use sha2::{Digest as _, Sha256};

use crate::py;
use crate::pyos::{OsError, Style};

const CHUNK: usize = 8192;

/// Why a text read failed: Python's `OSError` or `UnicodeDecodeError`.
#[derive(Debug)]
pub enum ReadError {
    Os(OsError),
    Decode(String),
}

/// `open(path)` for reading, refusing a directory as `FileIO` does.
pub fn open(path: &str) -> Result<File, OsError> {
    let file = File::open(path).map_err(|e| OsError::new(&e, Some(path), Style::Errno))?;
    #[cfg(unix)]
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        let error = io::Error::from_raw_os_error(libc::EISDIR);
        return Err(OsError::new(&error, Some(path), Style::Errno));
    }
    Ok(file)
}

fn read_error(error: &io::Error) -> ReadError {
    ReadError::Os(OsError::new(error, None, Style::Errno))
}

/// Text mode's universal newlines.
fn translate(text: &str) -> String {
    py::universal_newlines(text)
}

/// The size and SHA-256 of the bytes a read consumed.
#[derive(Clone, Debug, PartialEq)]
pub struct Digest {
    pub bytes: u64,
    pub sha256: [u8; 32],
}

impl Digest {
    pub fn of(data: &[u8]) -> Digest {
        Digest {
            bytes: data.len() as u64,
            sha256: Sha256::digest(data).into(),
        }
    }

    pub fn hex(&self) -> String {
        self.sha256.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// `open(path, encoding="utf-8").read()`.
pub fn read_text(path: &str) -> Result<String, ReadError> {
    read_text_hashed(path).map(|(text, _)| text)
}

/// `read_text`, with the digest of the bytes it decoded.
pub fn read_text_hashed(path: &str) -> Result<(String, Digest), ReadError> {
    let mut bytes = Vec::new();
    open(path)
        .map_err(ReadError::Os)?
        .read_to_end(&mut bytes)
        .map_err(|e| read_error(&e))?;
    let text = py::decode_utf8(&bytes).map_err(|e| ReadError::Decode(e.to_string()))?;
    Ok((translate(&text), Digest::of(&bytes)))
}

/// `for line in open(path, encoding="utf-8")`.
pub struct Lines {
    file: File,
    pending: Vec<u8>,
    pending_cr: bool,
    text: String,
    pos: usize,
    eof: bool,
    read: Option<(u64, Sha256)>,
}

fn read_chunk(reader: &mut dyn Read, chunk: &mut [u8]) -> Result<usize, ReadError> {
    let mut read = 0;
    while read < chunk.len() {
        match reader.read(&mut chunk[read..]) {
            Ok(0) => break,
            Ok(n) => read += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(read_error(&e)),
        }
    }
    Ok(read)
}

impl Lines {
    pub fn open(path: &str) -> Result<Lines, OsError> {
        Ok(Lines {
            file: open(path)?,
            pending: Vec::new(),
            pending_cr: false,
            text: String::new(),
            pos: 0,
            eof: false,
            read: None,
        })
    }

    /// `open`, keeping a digest of the bytes read.
    pub fn open_hashed(path: &str) -> Result<Lines, OsError> {
        let mut lines = Lines::open(path)?;
        lines.read = Some((0, Sha256::new()));
        Ok(lines)
    }

    /// For `open_hashed`, the digest of the bytes read so far: the whole
    /// file's once `next_line` has returned None.
    pub fn digest(&self) -> Option<Digest> {
        let (bytes, hasher) = self.read.as_ref()?;
        Some(Digest {
            bytes: *bytes,
            sha256: hasher.clone().finalize().into(),
        })
    }

    /// Decode the next chunk into the text buffer.
    fn fill(&mut self) -> Result<(), ReadError> {
        let mut chunk = vec![0; CHUNK];
        let read = read_chunk(&mut self.file, &mut chunk)?;
        chunk.truncate(read);
        if let Some((bytes, hasher)) = &mut self.read {
            *bytes += read as u64;
            hasher.update(&chunk);
        }
        let last = read == 0;
        let mut input = std::mem::take(&mut self.pending);
        input.extend_from_slice(&chunk);
        let decoded = match std::str::from_utf8(&input) {
            Ok(text) => text.to_string(),
            Err(e) if e.error_len().is_none() && !last => {
                let valid = e.valid_up_to();
                self.pending = input[valid..].to_vec();
                String::from_utf8_lossy(&input[..valid]).into_owned()
            }
            Err(_) => {
                let error = py::decode_utf8(&input).expect_err("invalid input");
                return Err(ReadError::Decode(error.to_string()));
            }
        };
        let mut text = String::with_capacity(decoded.len() + 1);
        if std::mem::take(&mut self.pending_cr) {
            text.push('\r');
        }
        text.push_str(&decoded);
        if !last && text.ends_with('\r') {
            text.pop();
            self.pending_cr = true;
        }
        self.text.push_str(&translate(&text));
        self.eof = last;
        Ok(())
    }

    /// The next line with its `\n`, or None at the end of the file.
    pub fn next_line(&mut self) -> Option<Result<String, ReadError>> {
        loop {
            let unread = &self.text[self.pos..];
            if let Some(end) = unread.find('\n') {
                let line = unread[..=end].to_owned();
                self.pos += end + 1;
                if self.pos == self.text.len() {
                    self.text.clear();
                    self.pos = 0;
                }
                return Some(Ok(line));
            }
            if self.eof {
                let tail = &self.text[self.pos..];
                let line = (!tail.is_empty()).then(|| tail.to_owned());
                self.text.clear();
                self.pos = 0;
                return line.map(Ok);
            }
            if self.pos > 0 {
                self.text.drain(..self.pos);
                self.pos = 0;
            }
            if let Err(error) = self.fill() {
                self.eof = true;
                self.text.clear();
                self.pos = 0;
                return Some(Err(error));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_read_that_fails_after_opening_is_an_os_error() {
        assert!(matches!(read_text("/proc/self/mem"), Err(ReadError::Os(_))));
    }

    fn err_text(error: ReadError) -> String {
        match error {
            ReadError::Decode(m) => m,
            ReadError::Os(e) => e.text,
        }
    }

    fn lines(bytes: &[u8]) -> Vec<Result<String, String>> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.txt");
        std::fs::write(&path, bytes).unwrap();
        let mut reader = Lines::open(&path.to_string_lossy()).unwrap();
        let mut out = Vec::new();
        while let Some(line) = reader.next_line() {
            out.push(line.map_err(err_text));
        }
        out
    }

    #[test]
    fn read_chunk_retries_interrupted_and_wraps_os_errors() {
        struct Scripted(Vec<io::Result<&'static [u8]>>);
        impl Read for Scripted {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                match self.0.remove(0) {
                    Ok(src) => {
                        buf[..src.len()].copy_from_slice(src);
                        Ok(src.len())
                    }
                    Err(e) => Err(e),
                }
            }
        }
        let mut ok_reader = Scripted(vec![
            Err(io::Error::new(io::ErrorKind::Interrupted, "retry")),
            Ok(b"hi"),
            Ok(b""),
        ]);
        let mut buf = [0u8; 8];
        assert_eq!(read_chunk(&mut ok_reader, &mut buf).unwrap(), 2);
        assert_eq!(&buf[..2], b"hi");

        let mut err_reader = Scripted(vec![Err(io::Error::other("disk"))]);
        assert_eq!(
            read_chunk(&mut err_reader, &mut buf).map_err(err_text),
            Err("disk".into())
        );
    }

    #[test]
    fn decode_errors_count_from_their_chunk() {
        let mut data = vec![b'a'; 10_000];
        data.push(0xff);
        assert_eq!(
            lines(&data).last().unwrap().as_ref().unwrap_err(),
            "'utf-8' codec can't decode byte 0xff in position 1808: invalid start byte"
        );
        let mut data = b"x\n".repeat(5000);
        data.extend_from_slice(b"\xe2\x82");
        assert_eq!(
            lines(&data).last().unwrap().as_ref().unwrap_err(),
            "'utf-8' codec can't decode bytes in position 0-1: unexpected end of data"
        );
        let mut data = vec![b'y'; 8191];
        data.extend_from_slice(b"\xe2\x82\xac\xff");
        assert_eq!(
            lines(&data).last().unwrap().as_ref().unwrap_err(),
            "'utf-8' codec can't decode byte 0xff in position 3: invalid start byte"
        );
    }

    #[test]
    fn newlines_are_universal_across_chunks() {
        let mut data = vec![b'a'; 8191];
        data.extend_from_slice(b"\r\nb\rc");
        let got: Vec<String> = lines(&data).into_iter().map(Result::unwrap).collect();
        assert_eq!(got.len(), 3);
        assert!(got[0].ends_with("a\n"));
        assert_eq!(got[1..], ["b\n".to_string(), "c".to_string()]);
    }

    #[test]
    fn cursor_preserves_multiline_tail_without_trailing_newline_and_across_chunks() {
        assert_eq!(
            lines(b"first\nsecond\nthird"),
            vec![
                Ok("first\n".to_string()),
                Ok("second\n".to_string()),
                Ok("third".to_string()),
            ]
        );
        let mut spanning = b"prefix\n".to_vec();
        spanning.extend(vec![b'a'; 8190]);
        spanning.extend_from_slice(b"\nmid\ntail");
        let got: Vec<String> = lines(&spanning).into_iter().map(Result::unwrap).collect();
        assert_eq!(got.len(), 4);
        assert_eq!(got[0], "prefix\n");
        assert_eq!(got[1].len(), 8191);
        assert_eq!(&got[2..], ["mid\n".to_string(), "tail".to_string()]);
    }
}
