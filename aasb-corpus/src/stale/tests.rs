// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Group the original fixtures and tests by subject.

use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// Answers each request on a local port with `reply(base, path)`, a status line and
/// headers, and records each request line. A long `Content-Length` with no body shows
/// that the client never reads one.
fn serve(reply: fn(&str, &str) -> String) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (seen, origin) = (Arc::clone(&requests), base.clone());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(std::result::Result::ok) {
            let mut lines = BufReader::new(&stream)
                .lines()
                .map_while(std::result::Result::ok);
            let request = lines.next().unwrap_or_default();
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
            seen.lock().unwrap().push(request);
            let head = reply(&origin, &path);
            let _ = write!(
                stream,
                "HTTP/1.1 {head}\r\nContent-Length: 1142680\r\nConnection: close\r\n\r\n"
            );
        }
    });
    (base, requests)
}

fn publisher(base: &str, path: &str) -> String {
    match path {
        "/old.pdf" => "200 OK\r\nLast-Modified: Mon, 13 Sep 2021 02:54:11 GMT".into(),
        "/new.pdf" => "200 OK\r\nLast-Modified: Thu, 15 Oct 2026 13:00:01 GMT".into(),
        "/moved.pdf" => format!("301 Moved Permanently\r\nLocation: {base}/folder/moved.pdf"),
        "/elsewhere.pdf" => format!("301 Moved Permanently\r\nLocation: {base}/home"),
        "/case.pdf" => format!("301 Moved Permanently\r\nLocation: {base}/CASE.pdf"),
        "/query.pdf" => format!("301 Moved Permanently\r\nLocation: {base}/query.pdf?v=2#top"),
        "/folder/moved.pdf" | "/home" | "/CASE.pdf" | "/query.pdf?v=2" => {
            "200 OK\r\nLast-Modified: Mon, 13 Sep 2021 02:54:11 GMT".into()
        }
        "/tagged.pdf" => {
            "200 OK\r\nETag: \"b\"\r\nLast-Modified: Mon, 13 Sep 2021 02:54:11 GMT".into()
        }
        "/busy.pdf" => "503 Service Unavailable".into(),
        _ => "404 Not Found".into(),
    }
}

fn snapshot(files: &[(&str, Option<&str>)], retrieved: Option<&str>) -> std::path::PathBuf {
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/test-data/stale-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(root.join("source")).unwrap();
    let files: Vec<Value> = files
        .iter()
        .map(|(url, etag)| {
            let mut file =
                json!({"filename":"a.pdf","source_url":url,"sha256":"0".repeat(64),"page_count":1});
            if let Some(etag) = etag {
                file["etag"] = json!(etag);
            }
            file
        })
        .collect();
    let manifest = json!({"retrieved_date":retrieved,"files":files});
    std::fs::write(root.join("source/manifest.json"), manifest.to_string()).unwrap();
    let catalogue = json!({"versions":[{"standard":"AASB 101","version_label":"Fabricated","download_url":files.first().map(|f| &f["source_url"])}]});
    std::fs::write(root.join("catalogue.json"), catalogue.to_string()).unwrap();
    root
}

fn bare_source() -> Source {
    serde_json::from_value(json!({"filename":"a.pdf","source_url":"u","sha256":"0","page_count":1}))
        .unwrap()
}

fn dated(date: &str, status: u16) -> Head {
    Head {
        status,
        last_modified: Some(date.into()),
        etag: None,
        content_type: None,
        url: "u".into(),
    }
}

mod dates;
mod publisher;
mod timeout;
