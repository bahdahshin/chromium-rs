// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's components/history/core/browser and of
//! the subresource filter files of components/subresource_filter.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/history/core/browser/web_history_service.{h,cc}`:
//!   [`web_history_service`]. The whole class is here, with its requests.
//! - `components/subresource_filter/content/renderer/filter_utils.{h,cc}`:
//!   [`filter_utils`].
//! - `components/subresource_filter/tools/rule_parser/rule_parser.{h,cc}`:
//!   [`rule_parser`].
//!
//! ## Not ported
//!
//! - The `WebHistoryService` is not a `KeyedService` and does not observe a
//!   `SyncService` itself. The caller calls its `shutdown` and forwards the
//!   sync state changes to it (see [`web_history_service::WebHistoryService`]).
//!
//! ## Tests not ported
//!
//! Every TEST of `web_history_service_unittest.cc` is ported in
//! `web_history_service/tests.rs`: `QueryHistoryValid`, `QueryHistoryError`,
//! `QueryHistoryMalformedResponse`, `QueryHistoryInvalidOrMissingFields`,
//! `QueryHistoryUrlConstruction`, `QueryWebAndAppActivityEnabled`,
//! `QueryWebAndAppActivityDisabled`, `QueryWebAndAppActivityError`,
//! `QueryWebAndAppActivityMalformedResponse`, `QueryWebAndAppActivityMisnamedField`,
//! `ExpireHistoryValid`, `ExpireHistoryValidNoVersionInfo`, `ExpireHistoryError`
//! and `ExpireHistoryMalformedResponse`. As in C++, they replace the request
//! with a test request that gives a fixed response.
//!
//! Every TEST of `rule_parser_unittest.cc` is ported in `rule_parser/tests.rs`.
//! `filter_utils` has no unit test in the C++ tree.
//!
//! ## Differences from the C++
//!
//! - Requests are shared by an `Rc`. The completion callbacks hold `Weak`
//!   references. Dropping a request cancels it, as in C++, and its callback
//!   does not run.
//! - The class is built with [`web_history_service::WebHistoryService::new`],
//!   which returns an `Rc`. Its dependencies are the traits
//!   [`web_history_service::WebHistoryIdentityManager`],
//!   [`web_history_service::WebHistorySyncService`] and
//!   [`web_history_service::WebHistoryEnvironment`], and the parameters of
//!   [`web_history_service::WebHistoryDeps`]. The UMA histograms are a
//!   [`chromium_base::metrics::Histograms`].
//! - The URL loader is `SimpleURLLoader` of `services-network-s7`. Its
//!   environment is per thread: the requests fail with `ERR_FAILED` if the
//!   thread has no `SimpleURLLoader` environment. C++ has one for each process.
//! - The client id of the requests is read from the environment when a request
//!   is made. C++ reads `GaiaUrls::GetInstance()` in the same place.
//! - `Request` methods take `&self`, because the request is shared. Its
//!   `response_body` returns a copy.
//! - The text of a query is converted from UTF-16 with invalid units replaced
//!   by U+FFFD, as `base::Value` converts a `std::u16string`.
//! - `QueryHistoryResult::Visit` is [`web_history_service::QueryHistoryVisit`].
//! - `ReadResponse` is the function `read_response`. It does not log the
//!   `DLOG(WARNING)` of the C++ code.
//! - `History.WebHistory.QueryHistoryResultsCount` is recorded with its sample
//!   only. `Histograms::record` takes no bucket bounds, so the bounds of the
//!   C++ custom counts (0 to 150, 50 buckets) are not passed.
//! - The response headers are read with `HttpResponseHeaders::new` and a
//!   `ResponseHeadersDeps` that returns nothing. Only the response code is
//!   read, and C++ reads it from headers that are already parsed.
//! - `OnSyncShutdown` is `NOTREACHED()` in C++. The Rust method panics, as
//!   `NOTREACHED()` does. The service does not observe a sync service that is
//!   shut down, so it is never called.
//! - `RuleParser::ParseError::error_index` is `Option<usize>`. The C++ uses
//!   `std::string::npos` for "no position".
//! - `RuleParser::rule_type()` is `RULE_TYPE_UNSPECIFIED` before the first
//!   `parse` call, as the C++ comment says. The C++ constructor does not set
//!   it.

pub mod filter_utils;
pub mod rule_parser;
pub mod web_history_service;
