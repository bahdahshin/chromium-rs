// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/http, with the background tracing
//! rule files of services/tracing that are needed by the HTTP cache.
//!
//! ## C++ files covered
//!
//! - `net/http/bidirectional_stream_request_info.h`, `.cc`
//! - `net/http/cache_body_decompressor.h`, `.cc`
//! - `net/http/http_stream_pool_request_info.h`, `.cc`
//! - `net/http/partial_data.h`, `.cc`
//! - `net/http/proxy_fallback.h`, `.cc`
//! - `services/tracing/public/cpp/background_tracing/background_tracing_rule.h`, `.cc`
//! - `services/tracing/public/cpp/background_tracing/triggers_data_source.h`, `.cc`
//!
//! Each C++ file has a module with the same name: [`bidirectional_stream_request_info`],
//! [`cache_body_decompressor`], [`http_stream_pool_request_info`], [`partial_data`],
//! [`proxy_fallback`], [`background_tracing_rule`] and [`triggers_data_source`].
//!
//! ## Not ported
//!
//! - zstd. [`cache_body_decompressor`] calls it through
//!   [`cache_body_decompressor::ZstdDecompressorFactory`] and
//!   [`cache_body_decompressor::ZstdDCtx`]. The caller supplies them. A factory
//!   that returns `None` is a build without zstd.
//! - The perfetto protocol buffers. `TriggerRule` is a stand-in struct,
//!   [`background_tracing_rule::TriggerRule`], and so is the metadata message. The
//!   perfetto data source and its `StartArgs` and `StopArgs` are not ported.
//! - The hashes `HashFieldTrialName` and `HashMetricName`. They are digests, so
//!   the [`background_tracing_rule::RuleHost`] supplies them.
//! - The singletons: the `NamedTriggerManager`, `StatisticsRecorder` and the
//!   `TaskRunner`. The host supplies them too.
//! - Trace events. `TRACE_EVENT_INSTANT` in the histogram trigger is not written.
//! - The Windows, Mac, Android and Fuchsia branches. The trace clock is
//!   `CLOCK_MONOTONIC`, as on Linux.
//! - The zstd allocation hooks, `CustomCalloc` and `CustomFree`, which give
//!   zstd its memory. zstd is behind [`cache_body_decompressor::ZstdDecompressorFactory`],
//!   and the factory makes and frees the context. So these two functions are
//!   missing, and `cache_body_decompressor.cc` does not count as fully ported.
//!
//! ## Tests not ported
//!
//! - `net/http/proxy_fallback_unittest.cc`: all four tests are ported in
//!   [`proxy_fallback`].
//! - `background_tracing_rule_unittest.cc`: all 17 tests are ported in the
//!   `tests` module of [`background_tracing_rule`]. The C++ tests read their
//!   configs from text protos through `TestProtoLoader`. The same values are
//!   written as struct literals here. Their trigger times and triggers come from
//!   the test [`background_tracing_rule::RuleHost`].
//!
//! ## Differences from the C++
//!
//! - The C++ `CHECK`s on the caller's sequence of calls are `assert!`s, and their
//!   panics are in the `# Panics` section of each function. The
//!   `CacheBodyDecompressor` returns `ERR_CACHE_READ_FAILURE` when it has no zstd
//!   context, as a build without zstd does, where C++ would `CHECK`.
//! - `PartialData` takes the `ResponseHeadersDeps` that `HasStrongValidators`
//!   needs. `PrepareCacheValidation` does not take the entry, which the C++
//!   method does not use.
//! - `PartialData` keeps the start, the length and the callback of the cached
//!   range in an `Rc<RefCell<..>>`. The disk cache's callback holds it weakly, as
//!   the C++ code holds a `WeakPtr`.
//! - The range header values are printed as the C++ `GetHeaderValue` prints them
//!   in a release build, including for an invalid range.
//! - `HttpStreamPoolRequestInfo` takes the `FeatureList` that
//!   `NetworkAnonymizationKey::IsPartitioningEnabled()` reads in C++.
//! - Rules are `Rc<BackgroundTracingRule>` instead of `unique_ptr`. The timers
//!   and observers hold a `Weak` pointer to the rule. The trigger callback gets
//!   `&BackgroundTracingRule`, and runs on a clone of the callback, so it may
//!   uninstall the rule.
//! - `TriggersDataSource::emit_trigger` takes the trace session as an argument.
//!   With no session it writes nothing, as the C++ `Trace()` does when the data
//!   source is not started.
//! - `UpdateNextFireTime` and the other interval arithmetic use microseconds.
//!   `SnappedToNextTick` with a zero period returns `now`, where C++ divides by
//!   zero.

pub mod background_tracing_rule;
pub mod bidirectional_stream_request_info;
pub mod cache_body_decompressor;
pub mod http_stream_pool_request_info;
pub mod partial_data;
pub mod proxy_fallback;
pub mod triggers_data_source;
