// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/protocol_parser.h` and `protocol_parser.cc`.
//!
//! `ProtocolParser` owns the results and the error text. The format-specific
//! work is in a [`ProtocolParserImpl`], which is `DoParse` in C++.

use std::collections::BTreeMap;

use url_s2::gurl::GURL;

use crate::version::Version;

/// The result of parsing one `app` entity in an update check response.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Data {
    /// The `install_data_index` specified by the update check.
    pub install_data_index: String,
    /// The server data for the `name` and `install_data_index` pair.
    pub text: String,
}

/// `ProtocolParser::Operation`.
#[derive(Clone, Debug, Default)]
pub struct Operation {
    pub type_: String,
    pub sha256_in: String,
    pub sha256_out: String,
    pub sha256_previous: String,
    pub path: String,
    pub arguments: String,
    pub size: i64,
    pub urls: Vec<GURL>,
}

/// `ProtocolParser::Pipeline`.
#[derive(Clone, Debug, Default)]
pub struct Pipeline {
    pub pipeline_id: String,
    pub operations: Vec<Operation>,
}

/// `ProtocolParser::App`.
#[derive(Clone, Debug, Default)]
pub struct App {
    pub app_id: String,
    /// The outcome of the check. It is filled from the app node, or from the
    /// updatecheck node.
    pub status: String,
    /// App-specific additions in the updatecheck response, with the mandatory
    /// `_` prefix.
    pub custom_attributes: BTreeMap<String, String>,
    /// Values the server asked the client to set.
    pub cohort: Option<String>,
    pub cohort_name: Option<String>,
    pub cohort_hint: Option<String>,
    /// The data responses for the data elements of the update request.
    pub data: Vec<Data>,
    /// Filled when an update is available.
    pub nextversion: Version,
    pub pipelines: Vec<Pipeline>,
}

/// `ProtocolParser::kNoDaystart`.
pub const NO_DAYSTART: i32 = -1;

/// `ProtocolParser::Results`.
#[derive(Clone, Debug)]
pub struct Results {
    /// Zero or more, or `NO_DAYSTART` if the `daystart` element was absent.
    pub daystart_elapsed_days: i32,
    pub apps: Vec<App>,
}

impl Default for Results {
    fn default() -> Self {
        Self {
            daystart_elapsed_days: NO_DAYSTART,
            apps: Vec::new(),
        }
    }
}

/// `ProtocolParser::ParseError`: appends `details` to `errors`, separated from
/// earlier details by CRLF.
pub fn parse_error(errors: &mut String, details: &str) {
    if !errors.is_empty() {
        errors.push_str("\r\n");
    }
    errors.push_str(details);
}

/// The format-specific part of a parser: `ProtocolParser::DoParse`.
pub trait ProtocolParserImpl {
    /// Parses `response` into `results`, and appends to `errors` for each
    /// failure. Returns false if the response could not be parsed.
    fn do_parse(&self, response: &str, results: &mut Results, errors: &mut String) -> bool;
}

/// `ProtocolParser`. Results and errors are reset on each call to `parse`.
pub struct ProtocolParser<P: ProtocolParserImpl> {
    imp: P,
    results: Results,
    errors: String,
}

impl<P: ProtocolParserImpl> ProtocolParser<P> {
    /// `ProtocolParser()`, with the format-specific implementation `imp`.
    pub fn new(imp: P) -> Self {
        Self {
            imp,
            results: Results::default(),
            errors: String::new(),
        }
    }

    /// Parses an update response string. On success the results are available
    /// from `results()`. Failure details are available from `errors()`.
    pub fn parse(&mut self, response: &str) -> bool {
        self.results.daystart_elapsed_days = NO_DAYSTART;
        self.results.apps.clear();
        self.errors.clear();
        self.imp
            .do_parse(response, &mut self.results, &mut self.errors)
    }

    pub fn results(&self) -> &Results {
        &self.results
    }

    pub fn errors(&self) -> &str {
        &self.errors
    }
}
