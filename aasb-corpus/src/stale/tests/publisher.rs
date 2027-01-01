// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn http_dates_read_only_the_imf_fixdate() {
    assert_eq!(
        http_date("Mon, 13 Sep 2021 02:54:11 GMT").as_deref(),
        Some("2021-09-13T02:54:11Z")
    );
    assert_eq!(
        http_date("Wed, 31 Dec 2025 23:59:60 GMT").as_deref(),
        Some("2025-12-31T23:59:60Z")
    );
    for text in [
        "Mon, 13 Sep 2021 02:54:11 UTC",
        "Mon, 13 Sept 2021 02:54:11 GMT",
        "Mon, 3 Sep 2021 02:54:11 GMT",
        "Mon, 13 Sep 21 02:54:11 GMT",
        "Mon, 13 Sep 2021 02:54 GMT",
        "Mon, 13 Sep 2021 2:54:11 GMT",
        "Monday, 13-Sep-21 02:54:11 GMT",
        "Mon, 00 Oct 2026 13:00:01 GMT",
        "Mon, 29 Feb 2027 02:54:11 GMT",
        "Mon, 13 Sep 2021 24:00:00 GMT",
        "Mon, 13 Sep 2021 02:60:11 GMT",
        "Mon, 13 Sep 2021 02:54:60 GMT",
        "Fri, 16 Oct 2026 23:59:60 GMT",
        "Tue, 30 Dec 2025 23:59:60 GMT",
    ] {
        assert_eq!(http_date(text), None, "{text}");
    }
}

#[test]
fn each_response_gets_a_status_and_only_head_is_sent() {
    let (base, requests) = serve(publisher);
    let urls: Vec<String> = ["old", "new", "moved", "tagged", "gone", "busy"]
        .iter()
        .map(|name| format!("{base}/{name}.pdf"))
        .collect();
    let mut files: Vec<(&str, Option<&str>)> = urls.iter().map(|u| (u.as_str(), None)).collect();
    files[3].1 = Some("\"a\"");
    let root = snapshot(&files, Some("2026-10-15"));
    let result = check(&root, Duration::from_secs(5), Duration::from_secs(60)).unwrap();
    let sources = result["sources"].as_array().unwrap();
    let statuses = sources.iter().map(|s| json!([s["status"], s["reason"]]));
    assert_eq!(
        Value::Array(statuses.collect()),
        json!([
            ["current", "not modified since 2026-10-15"],
            [
                "may_be_stale",
                "modified Thu, 15 Oct 2026 13:00:01 GMT, after the 2026-10-15 retrieval"
            ],
            ["current", "not modified since 2026-10-15"],
            ["may_be_stale", "ETag \"b\" differs from \"a\""],
            [
                "may_be_stale",
                "the publisher no longer serves this URL (HTTP 404)"
            ],
            ["unchecked", "HTTP 503"],
        ])
    );
    assert_eq!(
        sources[0]["versions"],
        json!([{"standard":"AASB 101","version_label":"Fabricated"}])
    );
    assert_eq!(sources[1]["versions"], json!([]));
    assert_eq!(
        sources[2]["final_url"],
        json!(format!("{base}/folder/moved.pdf"))
    );
    assert!(sources[0].get("final_url").is_none());
    assert_eq!(sources[3]["etag"], "\"b\"");
    assert_eq!(result["may_be_stale"], 3);
    assert_eq!(result["unchecked"], 1);
    assert_eq!(result["offline"], false);
    assert_eq!(exit_code(&result), 2);
    assert_head_requests(&requests.lock().unwrap());
}

fn assert_head_requests(requests: &[String]) {
    assert_eq!(requests.len(), 7, "{requests:?}");
    assert!(
        requests.iter().all(|r| r.starts_with("HEAD ")),
        "{requests:?}"
    );
}

#[test]
fn a_matching_etag_or_an_earlier_date_is_current() {
    let (base, _) = serve(publisher);
    let (old, tagged) = (format!("{base}/old.pdf"), format!("{base}/tagged.pdf"));
    let root = snapshot(
        &[(&old, Some("\"z\"")), (&tagged, Some("\"b\""))],
        Some("2026-10-15"),
    );
    let result = check(&root, Duration::from_secs(5), Duration::from_secs(60)).unwrap();
    // The publisher sends no ETag for old.pdf, so its date decides.
    assert_eq!(
        result["sources"][0]["reason"],
        "not modified since 2026-10-15"
    );
    assert_eq!(result["sources"][1]["reason"], "ETag unchanged");
    assert_eq!(result["causes"], json!({"unchanged":2}));
    assert_eq!(exit_code(&result), 0);
}

#[test]
fn a_redirect_to_another_file_name_is_unchecked_but_a_kept_name_is_judged() {
    let (base, _) = serve(publisher);
    let urls: Vec<String> = ["elsewhere", "case", "query"]
        .iter()
        .map(|name| format!("{base}/{name}.pdf"))
        .collect();
    let files: Vec<(&str, Option<&str>)> = urls.iter().map(|u| (u.as_str(), None)).collect();
    let root = snapshot(&files, Some("2026-10-15"));
    let result = check(&root, Duration::from_secs(5), Duration::from_secs(60)).unwrap();
    let sources = result["sources"].as_array().unwrap();
    assert_eq!(
        sources[0]["reason"],
        json!(format!("redirected to {base}/home, which is not this file"))
    );
    assert_eq!(sources[2]["reason"], "not modified since 2026-10-15");
    let [elsewhere, case] = [0, 1].map(|i| sources[i]["status"].clone());
    assert_eq!([elsewhere, case], ["unchecked", "unchecked"]);
    assert_eq!(result["unchecked"], 2);
    assert_eq!(exit_code(&result), 3);
}

#[test]
fn an_outage_is_unchecked_and_never_hides_a_removed_url() {
    // Every date but the removed URL's would read as current.
    let (base, _) = serve(|base, path| {
        let date = "Last-Modified: Mon, 13 Sep 2021 02:54:11 GMT";
        match path {
            "/" => format!("200 OK\r\n{date}"),
            "/busy.pdf" => format!("503 Service Unavailable\r\n{date}"),
            "/head.pdf" => format!("405 Method Not Allowed\r\n{date}"),
            "/notice.pdf" => format!("200 OK\r\nContent-Type: text/html\r\n{date}"),
            "/gone.pdf" => "410 Gone".into(),
            _ => format!("302 Found\r\nLocation: {base}/"),
        }
    });
    let urls = ["home", "busy", "head", "notice", "gone"].map(|n| format!("{base}/{n}.pdf"));
    let files = urls.each_ref().map(|url| (url.as_str(), None));
    let run = |files| {
        let root = snapshot(files, Some("2026-10-15"));
        check(&root, Duration::from_secs(5), Duration::from_secs(60)).unwrap()
    };
    let outage = run(&files[..4]);
    let sources = outage["sources"].as_array().unwrap();
    let told = sources
        .iter()
        .map(|s| json!([s["status"], s["cause"], s["http_status"], s["reason"]]));
    let home = format!("redirected to {base}/, which is not this file");
    assert_eq!(
        Value::Array(told.collect()),
        json!([
            ["unchecked", "redirected", 200, home],
            ["unchecked", "server_error", 503, "HTTP 503"],
            ["unchecked", "refused", 405, "HTTP 405"],
            [
                "unchecked",
                "web_page",
                200,
                "expected a PDF, got Content-Type text/html"
            ],
        ])
    );
    assert_eq!(outage["offline"], false);
    assert_eq!(exit_code(&outage), 3);
    let mixed = run(&files);
    assert_eq!(
        mixed["causes"],
        json!({"redirected":1,"refused":1,"removed":1,"server_error":1,"web_page":1})
    );
    assert_eq!(exit_code(&mixed), 2);
}

#[test]
fn a_status_without_the_file_is_never_current() {
    // The date alone would read as current.
    let at = |status| {
        let head = dated("Mon, 13 Sep 2021 02:54:11 GMT", status);
        let (status, cause, _) = judge(&bare_source(), "2026-10-15", &head);
        (status, cause)
    };
    for status in [200, 206, 299] {
        assert_eq!(at(status), ("current", "unchanged"), "{status}");
    }
    for status in [404, 410] {
        assert_eq!(at(status), ("may_be_stale", "removed"), "{status}");
    }
    for status in [500, 502, 503, 504, 522, 530] {
        assert_eq!(at(status), ("unchecked", "server_error"), "{status}");
    }
    for status in [199, 300, 304, 401, 403, 405, 408, 429, 451, 499] {
        assert_eq!(at(status), ("unchecked", "refused"), "{status}");
    }
}

#[test]
fn a_text_answer_is_a_web_page_whatever_its_date_or_etag() {
    let source = Source {
        etag: Some("\"a\"".into()),
        ..bare_source()
    };
    let at = |kind: Option<&str>| {
        let head = Head {
            etag: Some("\"a\"".into()),
            content_type: kind.map(str::to_owned),
            ..dated("Mon, 13 Sep 2021 02:54:11 GMT", 200)
        };
        let (status, cause, _) = judge(&source, "2026-10-15", &head);
        (status, cause)
    };
    for kind in ["text/html", "Text/HTML; charset=utf-8", "text/plain"] {
        assert_eq!(at(Some(kind)), ("unchecked", "web_page"), "{kind}");
    }
    for kind in [
        None,
        Some("application/pdf"),
        Some("application/octet-stream"),
    ] {
        assert_eq!(at(kind), ("current", "unchanged"), "{kind:?}");
    }
}
