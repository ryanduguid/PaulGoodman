//! `stale SNAPSHOT`: one HEAD request for each source PDF asks the publisher whether its copy
//! changed after the snapshot recorded it. No content is downloaded and nothing is written.

// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Move source freshness tests to dedicated modules.

use super::{Result, Source, Sources, metadata_for, read_json};
use crate::derived::days_in_month;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use ureq::ResponseExt;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Each request's whole budget, redirects included.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
/// The whole run's budget; a source not yet requested when it ends is `unchecked`.
pub(crate) const DEADLINE: Duration = Duration::from_secs(180);
/// Requests in flight at once, few enough to stay polite to the publisher.
const WORKERS: usize = 4;

/// What the publisher's HEAD response says about one URL.
struct Head {
    status: u16,
    last_modified: Option<String>,
    etag: Option<String>,
    content_type: Option<String>,
    url: String,
}

/// `part` as a number of exactly `len` digits.
fn digits(part: &str, len: usize) -> Option<u32> {
    (part.len() == len && part.bytes().all(|b| b.is_ascii_digit()))
        .then(|| part.parse().ok())
        .flatten()
}

/// True when `year`, `month` (1 to 12) and `day` name a day of the Gregorian calendar.
fn calendar(year: &str, month: usize, day: &str) -> bool {
    let (Some(year), Some(day)) = (digits(year, 4), digits(day, 2)) else {
        return false;
    };
    (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day)
}

/// An IMF-fixdate such as `Mon, 13 Sep 2021 02:54:11 GMT` as `2021-09-13T02:54:11Z`, which
/// sorts as it orders in time.
fn http_date(text: &str) -> Option<String> {
    let [_, day, month, year, time, "GMT"] = text.split_whitespace().collect::<Vec<_>>()[..] else {
        return None;
    };
    let month = crate::derived::MONTHS
        .iter()
        .position(|m| &m[..3] == month)?
        + 1;
    let clock: Vec<_> = time.split(':').map(|part| digits(part, 2)).collect();
    // Second 60 is only a leap second, inserted at 23:59:60 UTC on a month's last day.
    let valid_clock = match clock[..] {
        [Some(0..=23), Some(0..=59), Some(0..=59)] => true,
        [Some(23), Some(59), Some(60)] => digits(year, 4)
            .zip(digits(day, 2))
            .is_some_and(|(year, day)| day == days_in_month(year, month)),
        _ => false,
    };
    (calendar(year, month, day) && valid_clock).then(|| format!("{year}-{month:02}-{day}T{time}Z"))
}

/// The day before a valid `YYYY-MM-DD` date, in the same form.
fn day_before(date: &str) -> String {
    let [year, month, day] = [&date[..4], &date[5..7], &date[8..]].map(|n| digits(n, n.len()));
    let (year, month, day) = match (year.unwrap_or(0), month.unwrap_or(1), day.unwrap_or(1)) {
        (year, 1, 1) => (year - 1, 12, 31),
        (year, month, 1) => (year, month - 1, days_in_month(year, month as usize - 1)),
        (year, month, day) => (year, month, day - 1),
    };
    format!("{year:04}-{month:02}-{day:02}")
}

/// The day of month (1 to 7) of the first Sunday in April (`4`) or October (`10`).
fn first_sunday(year: u32, month: u32) -> u32 {
    // Tomohiko Sakamoto's weekday offset for the 1st of April (5) and October (6).
    let offset = if month == 4 { 5 } else { 6 };
    let weekday = (year + year / 4 - year / 100 + year / 400 + offset + 1) % 7;
    1 + (7 - weekday) % 7
}

/// The UTC `(start, end)` bounds of `date` (`YYYY-MM-DD`) in `Australia/Sydney`
/// (rule in force from 2008). Under NSW daylight saving time, clocks fall back to
/// AEST (UTC+10) on the first Sunday in April at 03:00 AEDT and spring forward to
/// AEDT (UTC+11) on the first Sunday in October at 02:00 AEST, so midnight is
/// 13:00 UTC in AEDT and 14:00 UTC in AEST on the prior day.
fn sydney_day_utc(date: &str) -> (String, String) {
    let year = digits(&date[..4], 4).unwrap_or(0);
    let month = digits(&date[5..7], 2).unwrap_or(1);
    let day = digits(&date[8..], 2).unwrap_or(1);
    let (april_sunday, october_sunday) = (first_sunday(year, 4), first_sunday(year, 10));
    let hour = |end: bool| {
        let shift = u32::from(!end);
        let aest = (5..=9).contains(&month)
            || (month == 4 && day >= april_sunday + shift)
            || (month == 10 && day < october_sunday + shift);
        if aest { 14 } else { 13 }
    };
    (
        format!("{}T{}:00:00Z", day_before(date), hour(false)),
        format!("{date}T{}:00:00Z", hour(true)),
    )
}

/// The last path segment of `url`, without any query or fragment.
fn file_name(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/').next().unwrap_or(path)
}

/// Why a 404 or 410 answer may mean a stale source, naming the path a redirect reached when
/// it is not the source's.
fn removed(source: &Source, head: &Head) -> String {
    let status = head.status;
    if file_name(&head.url) == file_name(&source.source_url) {
        format!("the publisher no longer serves this URL (HTTP {status})")
    } else {
        let url = &head.url;
        format!("redirected to {url}, which the publisher no longer serves (HTTP {status})")
    }
}

/// The `text/*` media type when a `Content-Type` header names text rather than a PDF.
fn text_media_type(content_type: Option<&str>) -> Option<&str> {
    let media = content_type?.split(';').next()?.trim();
    media
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("text/"))
        .then_some(media)
}

/// A source's `status`, `cause` and `reason`.
type Verdict = (&'static str, &'static str, String);

/// The verdict on an answer that does not deliver the file, or `None` when it does. A 404 or
/// 410 means the source URL no longer leads to the file, even when it is reached after a
/// redirect, so it may be stale. Any other such answer, as during a publisher's outage, says
/// nothing about the file and is `unchecked`: a failing server (5xx), a refused request, a
/// redirect to a path that no longer ends in the source URL's file name (case-sensitive), or
/// a web page in the PDF's place. The headers of those last 2 describe some other page.
fn undelivered(source: &Source, head: &Head) -> Option<Verdict> {
    let (cause, reason) = match head.status {
        404 | 410 => return Some(("may_be_stale", "removed", removed(source, head))),
        status @ 500.. => ("server_error", format!("HTTP {status}")),
        status if !(200..300).contains(&status) => ("refused", format!("HTTP {status}")),
        _ if file_name(&head.url) != file_name(&source.source_url) => (
            "redirected",
            format!("redirected to {}, which is not this file", head.url),
        ),
        _ => {
            let media = text_media_type(head.content_type.as_deref())?.to_ascii_lowercase();
            (
                "web_page",
                format!("expected a PDF, got Content-Type {media}"),
            )
        }
    };
    Some(("unchecked", cause, reason))
}

/// The verdict on one source. An answer that does not deliver the file is `undelivered`'s. A
/// recorded strong ETag decides when the publisher sends a strong one; otherwise a
/// `Last-Modified` after the retrieval date ends in `Australia/Sydney` (from 13:00 UTC that
/// day in AEDT or 14:00 UTC in AEST) marks the source as possibly stale. One on the retrieval
/// date itself is `unchecked`: the manifest records no time, so whether the change came before
/// or after the download is not known. A weak ETag (`W/`) can match changed bytes, so it never
/// decides.
fn judge(source: &Source, retrieved: &str, head: &Head) -> Verdict {
    if let Some(verdict) = undelivered(source, head) {
        return verdict;
    }
    if let (Some(recorded), Some(current)) = (&source.etag, &head.etag)
        && !recorded.starts_with("W/")
        && !current.starts_with("W/")
    {
        return if recorded == current {
            ("current", "unchanged", "ETag unchanged".into())
        } else {
            let reason = format!("ETag {current} differs from {recorded}");
            ("may_be_stale", "changed", reason)
        };
    }
    let Some(text) = &head.last_modified else {
        let reason = "no Last-Modified or recorded ETag".into();
        return ("unchecked", "undecided", reason);
    };
    let (start, end) = sydney_day_utc(retrieved);
    match http_date(text) {
        Some(modified) if modified >= end => (
            "may_be_stale",
            "changed",
            format!("modified {text}, after the {retrieved} retrieval"),
        ),
        Some(modified) if modified >= start => (
            "unchecked",
            "undecided",
            format!(
                "modified {text}, on the {retrieved} retrieval date: before or after the download is not known"
            ),
        ),
        Some(_) => (
            "current",
            "unchanged",
            format!("not modified since {retrieved}"),
        ),
        None => (
            "unchecked",
            "undecided",
            format!("Last-Modified not read: {text}"),
        ),
    }
}

fn head(
    agent: &ureq::Agent,
    url: &str,
    timeout: Duration,
) -> std::result::Result<Head, ureq::Error> {
    let response = agent
        .head(url)
        .config()
        .timeout_global(Some(timeout))
        .build()
        .call()?;
    let header = |name| {
        let value = response.headers().get(name)?;
        value.to_str().ok().map(str::to_owned)
    };
    Ok(Head {
        status: response.status().as_u16(),
        last_modified: header("last-modified"),
        etag: header("etag"),
        content_type: header("content-type"),
        url: response.get_uri().to_string(),
    })
}

/// One source's result within `timeout`, and whether the publisher answered at all. A zero
/// `timeout` sends no request.
fn source_result(
    agent: &ureq::Agent,
    catalogue: &Value,
    source: &Source,
    retrieved: &str,
    timeout: Duration,
) -> (Value, bool) {
    let versions: Vec<Value> = metadata_for(catalogue, &[source])
        .iter()
        .map(|row| json!({"standard":row["standard"],"version_label":row["version_label"]}))
        .collect();
    let mut result = json!({"filename":source.filename,"source_url":source.source_url,
        "sha256":source.sha256,"versions":versions});
    if timeout.is_zero() {
        result["status"] = json!("unchecked");
        result["cause"] = json!("not_requested");
        result["reason"] = json!("not requested: the run's deadline had passed");
        return (result, false);
    }
    let head = match head(agent, &source.source_url, timeout) {
        Ok(head) => head,
        Err(error) => {
            result["status"] = json!("unchecked");
            result["cause"] = json!("request_failed");
            result["reason"] = json!(error.to_string());
            return (result, false);
        }
    };
    let (status, cause, reason) = judge(source, retrieved, &head);
    result["status"] = json!(status);
    result["cause"] = json!(cause);
    result["http_status"] = json!(head.status);
    result["reason"] = json!(reason);
    result["last_modified"] = json!(head.last_modified);
    result["etag"] = json!(head.etag);
    if head.url != source.source_url {
        result["final_url"] = json!(head.url);
    }
    (result, true)
}

/// An agent on the system's TLS and certificate store that returns every HTTP status.
fn agent() -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .tls_config(tls)
        .build()
        .into()
}

/// `stale SNAPSHOT`, which takes no further arguments.
pub(crate) fn command(root: &Path, extra: &[String]) -> Result<Value> {
    if !extra.is_empty() {
        return Err("usage: aasb-corpus stale SNAPSHOT".into());
    }
    check(root, TIMEOUT, DEADLINE)
}

/// How many sources have each cause.
fn causes(results: &[Value]) -> BTreeMap<&str, usize> {
    let mut causes = BTreeMap::new();
    for cause in results.iter().filter_map(|result| result["cause"].as_str()) {
        *causes.entry(cause).or_insert(0) += 1;
    }
    causes
}

/// Checks every source URL in the snapshot's manifest, `WORKERS` at a time, each within
/// `timeout` and all within `deadline`. Results keep the manifest's order.
pub(crate) fn check(root: &Path, timeout: Duration, deadline: Duration) -> Result<Value> {
    let sources: Sources = read_json(&root.join("source/manifest.json"))?;
    let retrieved = sources
        .retrieved_date
        .as_deref()
        .filter(|date| match date.split('-').collect::<Vec<_>>()[..] {
            [year, month, day] => {
                digits(month, 2).is_some_and(|month| calendar(year, month as usize, day))
            }
            _ => false,
        })
        .ok_or("the source manifest records no retrieved_date as YYYY-MM-DD")?;
    let catalogue: Value = read_json(&root.join("catalogue.json"))?;
    let agent = agent();
    let (next, deadline) = (AtomicUsize::new(0), Instant::now() + deadline);
    let worker = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(source) = sources.files.get(index) else {
                return done;
            };
            let left = deadline.saturating_duration_since(Instant::now());
            let timeout = timeout.min(left);
            done.push((
                index,
                source_result(&agent, &catalogue, source, retrieved, timeout),
            ));
        }
    };
    let mut done: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS).map(|_| scope.spawn(worker)).collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    done.sort_unstable_by_key(|(index, _)| *index);
    let (results, answers): (Vec<Value>, Vec<bool>) = done.into_iter().map(|(_, r)| r).unzip();
    let answered = answers.contains(&true);
    let count = |status: &str| results.iter().filter(|r| r["status"] == status).count();
    Ok(
        json!({"retrieved_date":retrieved,"offline":!answered && !results.is_empty(),
        "documents":results.len(),"may_be_stale":count("may_be_stale"),
        "unchecked":count("unchecked"),"causes":causes(&results),"sources":results}),
    )
}

/// 2 when any source may be stale, 3 when none may be but some could not be checked, else 0.
pub(crate) fn exit_code(result: &Value) -> i32 {
    if result["may_be_stale"] != 0 {
        2
    } else if result["unchecked"] != 0 {
        3
    } else {
        0
    }
}

#[cfg(test)]
mod tests;
