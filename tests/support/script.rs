// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: Apache-2.0

//! Scripted `Http` double shared by stage integration tests.
#![allow(dead_code)]

use tax_radar_au::fadden::http::{Failure, Http, Request, Response};

/// Answers each request with the next scripted body; records requests and waits.
#[derive(Default)]
pub struct Script {
    pub bodies: Vec<Result<String, Failure>>,
    pub events: Vec<String>,
}

impl Http for Script {
    fn get(
        &mut self,
        url: &str,
        _limit: Option<usize>,
        _request: &mut Request,
    ) -> Result<Response, Failure> {
        self.events.push(format!("GET {url}"));
        let next = if self.bodies.is_empty() {
            Err(Failure::Transport("URLError".into()))
        } else {
            self.bodies.remove(0)
        };
        next.map(|body| Response {
            url: url.into(),
            content_type: "application/json".into(),
            body: body.into_bytes(),
        })
    }

    fn sleep(&mut self, seconds: f64) {
        self.events.push(format!("sleep {seconds}"));
    }

    fn today(&mut self) -> String {
        "2099-02-01".into()
    }
}
