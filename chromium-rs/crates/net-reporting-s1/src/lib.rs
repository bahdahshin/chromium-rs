// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/reporting.
//!
//! ## Files ported
//!
//! - `net/reporting/reporting_target_type.h`: [`reporting_target_type`]
//! - `net/reporting/reporting_endpoint.h` and `.cc`: [`reporting_endpoint`]
//! - `net/reporting/reporting_header_parser.h`: [`reporting_header_parser`]
//!   (an interface; the `.cc` is not in this crate)
//! - `net/reporting/reporting_report.h` and `.cc`: [`reporting_report`]
//! - `net/reporting/reporting_cache.h` and `.cc`: [`reporting_cache`] (an
//!   interface; the `.cc` only has `ReportingCache::Create`)
//! - `net/reporting/reporting_cache_observer.h` and `.cc`:
//!   [`reporting_cache_observer`]
//! - `net/reporting/reporting_uploader.h`: [`reporting_uploader`] (an
//!   interface)
//! - `net/reporting/reporting_service.h` and `.cc`: [`reporting_service`]
//!
//! [`reporting_context`] holds the interfaces to code outside this slice that
//! the service calls: `ReportingContext`, `ReportingDeliveryAgent` and
//! `ReportingBrowsingDataRemover`.
//!
//! ## Not ported
//!
//! - `ReportingCache::Create` (`reporting_cache.cc`), `ReportingUploader::Create`
//!   (declared in `reporting_uploader.h`) and `ReportingService::Create`
//!   (`reporting_service.cc`). They build the cache implementation, the
//!   uploader and the `ReportingContext`, which are not in this crate. The
//!   service takes its context from the caller through
//!   [`reporting_service::create_for_testing`].
//! - `ReportingHeaderParser` and `ParseReportingEndpoints`
//!   (`reporting_header_parser.h`): only the declarations are here. The
//!   implementation is in `reporting_header_parser.cc`, which is not in this
//!   crate, so the parser is the [`reporting_header_parser::ReportingHeaderParser`]
//!   trait.
//! - `ReportingReport::RecordReportDiscardedForNoURLRequestContext` and
//!   `ReportingReport::RecordReportDiscardedForNoReportingService`
//!   (`reporting_report.h`): declared only. Their definitions are not in the
//!   source files of this slice.
//! - `ReportingReport::ReportingReport()` (the default constructor, for mojo
//!   deserialization only). It needs an empty `UnguessableToken`, and
//!   `chromium-base` cannot make one.
//! - The `ReportingCacheObserver` constructors and destructors. They are
//!   `protected` in C++ and have no Rust counterpart.
//!
//! ## Tests not ported
//!
//! The four C++ unit tests test code that is not in this crate:
//!
//! - `reporting_cache_unittest.cc`: `ReportingCacheImpl`, through
//!   `ReportingCache::Create`.
//! - `reporting_header_parser_unittest.cc`: the header parser implementation.
//! - `reporting_service_unittest.cc`: `ReportingService::Create` with the full
//!   `ReportingContext`, delivery and the test utilities.
//! - `reporting_uploader_unittest.cc`: `ReportingUploader::Create` and the
//!   `URLRequestContext`.
//!
//! The behaviour of `reporting_service_unittest.cc` that does not depend on those
//! parts is tested in `reporting_service` with small fakes: queueing, the
//! backlog, a store that answers late, damaged headers and shutdown.
//!
//! The tests in this crate cover the types above, with expected values read from
//! the C++.
//!
//! ## Differences from the C++
//!
//! - Where C++ passes a `const ReportingReport*` list, the cache trait passes the
//!   report `id` tokens. A reference cannot be held across the calls that change
//!   the cache.
//! - `ReportingCacheObserver` methods take `&self`, and the observers are
//!   `Rc<dyn ReportingCacheObserver>`. Observers that count calls use `Cell`.
//! - The `ReportingService` trait has associated types `Policy` and `Context`,
//!   for `GetPolicy` and `GetContextForTesting`.
//! - `ReportingService::CreateForTesting` takes the `FeatureList` explicitly.
//!   The C++ reads the global feature list. It also takes the header parser and
//!   the browsing data remover as type parameters.
//! - The posted tasks of `ReportingServiceImpl` are values of a private enum,
//!   not closures that point back to the service.
//! - The state of the service is borrowed while it works. A cache observer,
//!   header parser or delivery agent must not call the service while the service
//!   is calling it.
//! - `ReportingService::get_reports` returns copies of the reports.
//! - The Report-To header is parsed with the 200-level nesting limit of
//!   `chromium-base`. Its depth is then checked against the limit from C++.
//!   The result is the same.
//! - The `DCHECK`s and `CHECK`s on a non-empty reporting source hold by
//!   construction: an `UnguessableToken` in Rust is never empty.
//! - The Report-To and Reporting-Endpoints headers are taken as text (`&str`).
//!   The caller converts the raw header bytes first. Structured-header values
//!   are ASCII, and the origin serialization used in the group key `Display`
//!   is converted lossily.

pub mod reporting_cache;
pub mod reporting_cache_observer;
pub mod reporting_context;
pub mod reporting_endpoint;
pub mod reporting_header_parser;
pub mod reporting_report;
pub mod reporting_service;
#[cfg(test)]
mod reporting_service_tests;
pub mod reporting_target_type;
pub mod reporting_uploader;
