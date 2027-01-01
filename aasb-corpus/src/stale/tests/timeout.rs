// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Ryan Duguid
// See LICENSE and NOTICE.
// Adapted from https://github.com/ryanduguid/aasb-corpus by Ryan Duguid (Apache-2.0).
// Moved these tests into a separate module for the PaulGoodman workspace.

use super::*;

#[test]
fn an_unreachable_publisher_is_offline_and_a_slow_one_times_out() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let refused = format!("http://{}/a.pdf", closed.local_addr().unwrap());
    drop(closed);
    let root = snapshot(&[(&refused, None)], Some("2026-10-15"));
    let result = check(&root, Duration::from_secs(5), Duration::from_secs(60)).unwrap();
    assert_eq!(result["sources"][0]["status"], "unchecked");
    assert_eq!(result["offline"], true);
    assert_eq!(result["causes"], json!({"request_failed":1}));
    assert!(result["sources"][0].get("http_status").is_none());
    assert_eq!(exit_code(&result), 3);

    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow = format!("http://{}/a.pdf", silent.local_addr().unwrap());
    let root = snapshot(&[(&slow, None)], Some("2026-10-15"));
    let started = std::time::Instant::now();
    let result = check(&root, Duration::from_millis(300), Duration::from_secs(60)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(result["sources"][0]["status"], "unchecked");
    assert!(
        result["sources"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("timeout"),
        "{result}"
    );
    drop(silent);
}

#[test]
fn slow_answers_overlap_at_most_4_at_a_time_and_keep_the_manifest_order() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (open, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (open_seen, most_seen) = (Arc::clone(&open), Arc::clone(&most));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(std::result::Result::ok) {
            let (open, most) = (Arc::clone(&open_seen), Arc::clone(&most_seen));
            std::thread::spawn(move || {
                let request = BufReader::new(&stream).lines().next().unwrap().unwrap();
                most.fetch_max(open.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                // A later source answers sooner, so answers arrive out of order.
                let index: u64 = request[6..7].parse().unwrap();
                std::thread::sleep(Duration::from_millis(600 - 50 * index));
                open.fetch_sub(1, Ordering::SeqCst);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nLast-Modified: Mon, 13 Sep 2021 02:54:11 GMT\r\n\
                         Content-Length: 0\r\nConnection: close\r\n\r\n"
                );
            });
        }
    });
    let urls: Vec<String> = (0..8).map(|i| format!("{base}/{i}.pdf")).collect();
    let files: Vec<_> = urls.iter().map(|u| (u.as_str(), None)).collect();
    let root = snapshot(&files, Some("2026-10-15"));
    let started = Instant::now();
    let result = check(&root, Duration::from_secs(5), Duration::from_secs(60)).unwrap();
    // One at a time the 8 answers take over 3.4 s; 4 at a time about 1 s.
    assert!(started.elapsed() < Duration::from_secs(2), "{result}");
    assert_eq!(most.load(Ordering::SeqCst), WORKERS);
    let order: Vec<Value> = result["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["source_url"].clone())
        .collect();
    assert_eq!(order, urls.iter().map(|u| json!(u)).collect::<Vec<_>>());
    assert_eq!(exit_code(&result), 0, "{result}");
}

#[test]
fn the_deadline_bounds_the_run_and_leaves_the_rest_unrequested() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/a.pdf", silent.local_addr().unwrap());
    let root = snapshot(&[(url.as_str(), None); 10], Some("2026-10-15"));
    let started = Instant::now();
    // Each request may take 20 s, but the run may take 0.5 s.
    let result = check(&root, TIMEOUT, Duration::from_millis(500)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(2), "{result}");
    let sources = result["sources"].as_array().unwrap();
    assert!(
        sources.iter().all(|s| s["status"] == "unchecked"),
        "{result}"
    );
    assert!(
        sources[0]["reason"].as_str().unwrap().contains("timeout"),
        "{result}"
    );
    assert_eq!(
        sources[9]["reason"],
        "not requested: the run's deadline had passed"
    );
    assert_eq!(sources[9]["cause"], "not_requested");
    assert_eq!(result["offline"], true);
    assert_eq!(exit_code(&result), 3);
    drop(silent);
}

#[test]
fn an_empty_manifest_is_neither_offline_nor_stale() {
    let result = check(
        &snapshot(&[], Some("2026-10-15")),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .unwrap();
    assert_eq!(
        (&result["documents"], &result["offline"]),
        (&json!(0), &json!(false))
    );
    assert_eq!(exit_code(&result), 0);
}

#[test]
fn a_manifest_without_a_retrieval_date_is_refused() {
    for date in [
        None,
        Some("15 October 2026"),
        Some("2026-10-1"),
        Some("2026-13-01"),
        Some("2026-02-29"),
        Some("2026-1x-01"),
    ] {
        let root = snapshot(&[("http://127.0.0.1:9/a.pdf", None)], date);
        let error = check(&root, Duration::from_secs(1), Duration::from_secs(60)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the source manifest records no retrieved_date as YYYY-MM-DD"
        );
    }
}
