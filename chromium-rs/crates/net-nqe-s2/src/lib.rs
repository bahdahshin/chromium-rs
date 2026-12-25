// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `net/nqe` (the network quality estimator)
//! and of `net/log/net_log_util`.
//!
//! C++ files covered:
//!
//! - `net/log/net_log_util.h` and `net/log/net_log_util.cc` as [`net_log_util`]
//!   (the file is not complete: see "Not ported" below)
//! - `net/nqe/network_quality_estimator.h` and
//!   `net/nqe/network_quality_estimator.cc` as [`network_quality_estimator`]
//!   (the observer interfaces and the functions that depend only on their
//!   arguments)
//!
//! ## Not ported
//!
//! - `net/nqe/network_quality_estimator.h` and `.cc`: the class
//!   `NetworkQualityEstimator` and its members. The class is not written in this
//!   crate yet. Its members, the observation buffer, the network quality store,
//!   the throughput analyzer and the socket watcher factory, are in
//!   `net-nqe-s1`. Each method is marked `missing` in `PORTED.tsv`.
//! - `net/nqe/network_quality_estimator.cc`: the feature flags
//!   `kNetworkQualityEstimatorAsyncNotifyStartTransaction` and
//!   `kNetworkQualityEstimatorAsyncNotifyHeadersReceived` with their params, the
//!   ChromeOS network id task runner, and the trace events.
//! - `net/log/net_log_util.cc`: the URLRequestContext and URLRequest types are
//!   not ported. The functions take them through the traits
//!   [`net_log_util::UrlRequestContext`] and
//!   [`net_log_util::UrlRequestForNetLog`], which the caller implements.
//! - `net/log/net_log_util.cc`: the tables of `net/cert/cert_status_flags_list.h`,
//!   `net/cert/cert_verify_proc.h` flags, the QUIC error codes and the secure DNS
//!   modes have no crate. They come from [`net_log_util::NetConstantsTables`].
//! - `net/log/net_log_util.cc`: the DoH provider list (`DohProviderEntry`) and
//!   the host cache have no crate. The caller supplies the disabled providers
//!   and the cache contents through [`net_log_util::UrlRequestContext`].
//! - `net/log/net_log_util.cc`: the reporting and network error logging status
//!   (`ReportingService`, `NetworkErrorLoggingService`) are supplied by the
//!   caller through [`net_log_util::UrlRequestContext`].
//!
//! ## Tests not ported
//!
//! - `net/log/net_log_util_unittest.cc`: the smoke test `GetNetConstants` is
//!   covered by `net_ok_is_zero_in_net_error` and
//!   `tracing_mode_has_no_field_trials`, which call it on a fake context.
//!   `GetNetInfo`, which needs a real
//!   URLRequestContextBuilder and HTTP cache backend, and
//!   `CreateNetLogEntriesForActiveObjectsRedactsCredentials`, which needs
//!   `URLRequest::GetStateAsValue`. The other tests use real contexts too. Their
//!   checks are ported against fake contexts in [`net_log_util`]:
//!   `GetNetConstantsOkInNetError` as `net_ok_is_zero_in_net_error`,
//!   `GetNetInfoIncludesFieldTrials` and `GetNetInfoIncludesDisabledDohProviders`
//!   as `net_info_includes_field_trials_and_disabled_doh_providers`, and the
//!   `CreateNetLogEntriesForActiveObjects` tests as
//!   `active_entries_are_sorted_by_creation_time_then_source_id`,
//!   `active_entries_span_multiple_contexts` and `no_requests_gives_no_entries`.
//! - `net/nqe/network_quality_estimator_unittest.cc`: needs the estimator, which
//!   is not ported.
//!
//! ## Differences from the C++
//!
//! - The start times `GetHTTPStartTime`, `GetTransportStartTime` and
//!   `GetEndToEndStartTime` take the feature list and the current time. C++
//!   reads the thresholds once per process, and this port reads them on each
//!   call.
//! - `RecordFallbackSuccess` records to [`chromium_base::metrics::Histograms`],
//!   which takes the place of `base::UmaHistogramBoolean`.
//! - `GetNetConstants`, `GetNetInfo` and `CreateNetLogEntriesForActiveObjects`
//!   take the state of the context through traits. The logic that builds the
//!   dictionaries and the request order is ported.
//! - The time tick offset of `GetNetConstants` is computed from a
//!   [`chromium_base::time::Clock`] that the caller gives.
//! - `NetLogWithSourceToFlow` returns [`net_log_util::Flow`], which holds the
//!   flow id. `perfetto::Flow` is not ported.
//! - Statistics and other strings from the disk cache are converted with
//!   `String::from_utf8_lossy`, because a `base::Value` string must be UTF-8 in
//!   this port.
//! - The estimator functions take the values that the C++ methods read from the
//!   estimator, such as the last connection change, instead of the estimator.
//! - DCHECKs are `debug_assert!`s.
//! - The observers take `&self`, as in `net-nqe-s1`.

pub mod net_log_util;
pub mod network_quality_estimator;
