// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn judge_ignores_query_and_fragment_and_a_scheme_or_folder_change() {
    let source = Source {
        source_url: "http://a.test/x/f.pdf?v=1".into(),
        ..bare_source()
    };
    let at = |url: &str| {
        let head = Head {
            url: url.into(),
            ..dated("Mon, 13 Sep 2021 02:54:11 GMT", 200)
        };
        judge(&source, "2026-10-15", &head).0
    };
    assert_eq!(at("https://a.test/y/f.pdf#p=2"), "current");
    assert_eq!(at("https://a.test/"), "unchecked");
    assert_eq!(at("https://a.test/x/F.pdf"), "unchecked");
}

#[test]
fn a_change_on_the_retrieval_date_is_unchecked() {
    let (source, head) = (bare_source(), dated);
    let at = |retrieved, date| judge(&source, retrieved, &head(date, 200));
    // In Australia/Sydney the retrieval date runs between local midnights (13:00 UTC in
    // AEDT and 14:00 UTC in AEST on the prior day); the manifest records no time, so a
    // change within it may follow the download.
    for (retrieved, date, status) in [
        ("2026-10-15", "Wed, 14 Oct 2026 12:59:59 GMT", "current"),
        ("2026-10-15", "Wed, 14 Oct 2026 13:00:00 GMT", "unchecked"),
        ("2026-10-15", "Thu, 15 Oct 2026 12:59:59 GMT", "unchecked"),
        (
            "2026-10-15",
            "Thu, 15 Oct 2026 13:00:00 GMT",
            "may_be_stale",
        ),
        ("2026-03-01", "Sat, 28 Feb 2026 12:59:59 GMT", "current"),
        ("2026-03-01", "Sat, 28 Feb 2026 13:00:00 GMT", "unchecked"),
        ("2027-01-01", "Thu, 31 Dec 2026 12:59:59 GMT", "current"),
        ("2027-01-01", "Thu, 31 Dec 2026 13:00:00 GMT", "unchecked"),
    ] {
        assert_eq!(at(retrieved, date).0, status, "{date} for {retrieved}");
    }
    assert_eq!(
        at("2026-10-15", "Thu, 15 Oct 2026 04:00:00 GMT").2,
        concat!(
            "modified Thu, 15 Oct 2026 04:00:00 GMT, on the 2026-10-15 retrieval date: ",
            "before or after the download is not known"
        )
    );
}

#[test]
fn sydney_dst_transitions_set_the_utc_day_bounds() {
    let source = bare_source();
    let at = |retrieved, date| judge(&source, retrieved, &dated(date, 200)).0;
    for (retrieved, date, status) in [
        // Summer (AEDT, UTC+11): 2026-01-14T13:00Z .. 2026-01-15T13:00Z.
        ("2026-01-15", "Wed, 14 Jan 2026 12:59:59 GMT", "current"),
        ("2026-01-15", "Wed, 14 Jan 2026 13:00:00 GMT", "unchecked"),
        ("2026-01-15", "Thu, 15 Jan 2026 12:59:59 GMT", "unchecked"),
        (
            "2026-01-15",
            "Thu, 15 Jan 2026 13:00:00 GMT",
            "may_be_stale",
        ),
        // Winter (AEST, UTC+10): 2026-06-30T14:00Z .. 2026-07-01T14:00Z.
        ("2026-07-01", "Tue, 30 Jun 2026 13:59:59 GMT", "current"),
        ("2026-07-01", "Tue, 30 Jun 2026 14:00:00 GMT", "unchecked"),
        ("2026-07-01", "Wed, 01 Jul 2026 13:00:00 GMT", "unchecked"),
        ("2026-07-01", "Wed, 01 Jul 2026 13:59:59 GMT", "unchecked"),
        (
            "2026-07-01",
            "Wed, 01 Jul 2026 14:00:00 GMT",
            "may_be_stale",
        ),
        // First Sunday in April (25-hour day): starts AEDT, ends AEST.
        ("2026-04-05", "Sat, 04 Apr 2026 12:59:59 GMT", "current"),
        ("2026-04-05", "Sat, 04 Apr 2026 13:00:00 GMT", "unchecked"),
        ("2026-04-05", "Sun, 05 Apr 2026 13:00:00 GMT", "unchecked"),
        ("2026-04-05", "Sun, 05 Apr 2026 13:59:59 GMT", "unchecked"),
        (
            "2026-04-05",
            "Sun, 05 Apr 2026 14:00:00 GMT",
            "may_be_stale",
        ),
        // First Sunday in October (23-hour day): starts AEST, ends AEDT.
        ("2026-10-04", "Sat, 03 Oct 2026 13:00:00 GMT", "current"),
        ("2026-10-04", "Sat, 03 Oct 2026 13:59:59 GMT", "current"),
        ("2026-10-04", "Sat, 03 Oct 2026 14:00:00 GMT", "unchecked"),
        ("2026-10-04", "Sun, 04 Oct 2026 12:59:59 GMT", "unchecked"),
        (
            "2026-10-04",
            "Sun, 04 Oct 2026 13:00:00 GMT",
            "may_be_stale",
        ),
        // First Sunday on the 1st of the month (weekday == 0) keeps day 1.
        ("2029-04-01", "Sun, 01 Apr 2029 13:59:59 GMT", "unchecked"),
        // Month boundaries (May and September are AEST; April 6 stays AEST; Nov 1 is AEDT).
        ("2026-04-06", "Mon, 06 Apr 2026 13:59:59 GMT", "unchecked"),
        ("2026-05-01", "Thu, 30 Apr 2026 13:59:59 GMT", "current"),
        ("2026-09-30", "Wed, 30 Sep 2026 13:59:59 GMT", "unchecked"),
        ("2026-11-01", "Sat, 31 Oct 2026 13:00:00 GMT", "unchecked"),
    ] {
        assert_eq!(at(retrieved, date), status, "{date} for {retrieved}");
    }
}

#[test]
fn an_unread_date_or_no_date_is_unchecked_and_a_removed_url_may_be_stale() {
    let (source, head) = (bare_source(), dated);
    let at = |date| judge(&source, "2026-10-15", &head(date, 200)).0;
    assert_eq!(at("15 Oct 2026"), "unchecked");
    // An impossible date would sort before the retrieval date; it is not read.
    assert_eq!(at("Mon, 00 Oct 2026 13:00:01 GMT"), "unchecked");
    assert_eq!(
        judge(&source, "2026-10-15", &head("x", 410)).0,
        "may_be_stale"
    );
    let moved = Head {
        url: "https://a.test/home".into(),
        ..head("x", 404)
    };
    assert_eq!(
        judge(&source, "2026-10-15", &moved),
        (
            "may_be_stale",
            "removed",
            "redirected to https://a.test/home, which the publisher no longer serves (HTTP 404)"
                .into()
        )
    );
    let silent = Head {
        last_modified: None,
        ..head("x", 200)
    };
    assert_eq!(
        judge(&source, "2026-10-15", &silent),
        (
            "unchecked",
            "undecided",
            "no Last-Modified or recorded ETag".into()
        )
    );
}

#[test]
fn outage_status_codes_and_redirects_are_unchecked() {
    let url = "https://www.aasb.gov.au/admin/file/AASB16.pdf";
    let source = Source {
        source_url: url.into(),
        ..bare_source()
    };
    for status in [403, 429, 500, 502, 503, 504, 526] {
        let head = dated("Fri, 25 Dec 2026 01:00:00 GMT", status);
        let (told, _, reason) = judge(&source, "2026-10-15", &head);
        assert_eq!((told, reason), ("unchecked", format!("HTTP {status}")));
    }
    let redirect = Head {
        url: "https://www.era.gov.au/".into(),
        content_type: Some("text/html; charset=utf-8".into()),
        ..dated("Thu, 24 Dec 2026 03:16:40 GMT", 200)
    };
    assert_eq!(
        judge(&source, "2026-10-15", &redirect),
        (
            "unchecked",
            "redirected",
            "redirected to https://www.era.gov.au/, which is not this file".into()
        )
    );
}

#[test]
fn html_interstitials_are_unchecked_even_with_matching_etag() {
    let url = "https://www.aasb.gov.au/admin/file/AASB16.pdf";
    let source = Source {
        source_url: url.into(),
        etag: Some("\"same\"".into()),
        ..bare_source()
    };
    let want = (
        "unchecked",
        "web_page",
        "expected a PDF, got Content-Type text/html".into(),
    );
    let new_html = Head {
        url: url.into(),
        content_type: Some("TEXT/HTML; charset=utf-8".into()),
        ..dated("Fri, 25 Dec 2026 01:00:00 GMT", 200)
    };
    assert_eq!(judge(&source, "2026-10-15", &new_html), want);
    let old_html = Head {
        url: url.into(),
        etag: Some("\"same\"".into()),
        content_type: Some("text/html; charset=utf-8".into()),
        ..dated("Mon, 13 Sep 2021 02:54:11 GMT", 200)
    };
    assert_eq!(judge(&source, "2026-10-15", &old_html), want);
    let pdf = Head {
        url: url.into(),
        content_type: Some("application/pdf".into()),
        ..dated("Mon, 13 Sep 2021 02:54:11 GMT", 200)
    };
    assert_eq!(judge(&source, "2026-10-15", &pdf).0, "current");
}

#[test]
fn http_head_extracts_content_type_for_outage_pages() {
    let (base, _) = serve(|_, path| {
        match path {
            "/outage.pdf" => {
                "200 OK\r\nContent-Type: text/html; charset=utf-8\r\nLast-Modified: Fri, 25 Dec 2026 01:00:00 GMT".into()
            }
            _ => "200 OK\r\nContent-Type: application/pdf\r\nLast-Modified: Mon, 13 Sep 2021 02:54:11 GMT".into(),
        }
    });
    let outage_url = format!("{base}/outage.pdf");
    let ok_url = format!("{base}/ok.pdf");
    let root = snapshot(&[(&outage_url, None), (&ok_url, None)], Some("2026-10-15"));
    let result = check(&root, Duration::from_secs(5), Duration::from_secs(60)).unwrap();
    assert_eq!(result["sources"][0]["status"], "unchecked");
    assert_eq!(
        result["sources"][0]["reason"],
        "expected a PDF, got Content-Type text/html"
    );
    assert_eq!(result["sources"][1]["status"], "current");
    assert_eq!(exit_code(&result), 3);
}

#[test]
fn a_weak_etag_on_either_side_leaves_the_date_to_decide() {
    // A weak ETag can match changed bytes, so the later date decides.
    let source = |etag: &str| Source {
        etag: Some(etag.into()),
        ..bare_source()
    };
    let head = |etag: &str| Head {
        etag: Some(etag.into()),
        ..dated("Fri, 16 Oct 2026 01:00:00 GMT", 200)
    };
    for (recorded, served) in [
        ("W/\"x\"", "W/\"x\""),
        ("W/\"x\"", "\"x\""),
        ("\"x\"", "W/\"x\""),
    ] {
        let (status, cause, reason) = judge(&source(recorded), "2026-10-15", &head(served));
        assert_eq!((status, cause), ("may_be_stale", "changed"));
        assert!(reason.starts_with("modified"), "{recorded} then {served}");
    }
    assert_eq!(
        judge(&source("\"y\""), "2026-10-15", &head("\"x\"")),
        (
            "may_be_stale",
            "changed",
            "ETag \"x\" differs from \"y\"".into()
        )
    );
}
