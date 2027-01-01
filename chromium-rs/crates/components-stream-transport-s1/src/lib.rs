// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's stream transport, with files of other
//! components that are in the same slice.
//!
//! ## State
//!
//! This crate has not been accepted, because no reviewer has compared all of
//! its files with the C++ yet.
//!
//! ## Ported
//!
//! - `components/stream_transport/internal/downstream_message_sequencer.{h,cc}`:
//!   [`downstream_message_sequencer`]. Generic over the message type, which
//!   needs only its sequence number.
//! - `components/stream_transport/internal/upstream_replay_buffer.{h,cc}`:
//!   [`upstream_replay_buffer`]. Generic over the envelope type, which needs
//!   its sequence number and serialized size. The clock is a
//!   `chromium_base::time::Clock`.
//! - `components/stream_transport/public/payload_type_mapping.h`:
//!   [`payload_type_mapping`].
//! - `components/stream_transport/public/proto_stream/stream_connection_delegate.{h,cc}`:
//!   [`stream_connection_delegate`].
//! - `components/gwp_asan/common/extreme_lightweight_detector_util.h`:
//!   [`extreme_lightweight_detector_util`].
//! - `components/gwp_asan/client/decaying_bloom_filter.h`:
//!   [`decaying_bloom_filter`], with `base::FastHash` as CityHash64 of
//!   `base/third_party/cityhash`, in the same module. It has no per-process
//!   seed, which the C++ mixes in only when `DCHECK_IS_ON()`.
//! - `components/supervised_user/core/browser/proto_fetcher_metrics.{h,cc}`:
//!   [`proto_fetcher_metrics`].
//! - `components/shared_highlighting/core/common/fragment_directives_utils.{h,cc}`:
//!   [`fragment_directives_utils`].
//! - `components/one_time_tokens/core/browser/gmail_otp_sender_domain_matcher.{h,cc}`:
//!   [`gmail_otp_sender_domain_matcher`].
//! - `components/critical_actions/core/browser/critical_action_redirect_metrics_recorder.{h,cc}`:
//!   [`critical_action_redirect_metrics_recorder`].
//! - `components/sync_sessions/session_sync_prefs.{h,cc}`:
//!   [`session_sync_prefs`].
//! - `components/sync_sessions/session_sync_service.{h,cc}`:
//!   [`session_sync_service`], the trait of the service.
//!
//! ## Not ported
//!
//! - `components/stream_transport/internal/upstream_replay_buffer.h`: the
//!   `UpstreamReplayEvictionReason` and `RecordUpstream*` functions are in
//!   `components-page-content-annotations-s1`, as in C++.
//! - `components/stream_transport/public/proto_stream/stream_connection_delegate.h`
//!   is ported against the `services-network-s6` `ResourceRequest`, and the
//!   `network::ResourceRequest` include is not needed in Rust.
//! - `components/sync_sessions/session_sync_service.h`: the types of the
//!   interface that are not ported, `syncer::GlobalIdMapper` and
//!   `sync_sessions::OpenTabsUIDelegate`, are associated types of the trait.
//!   No implementation of the trait is in this crate.
//!
//! ## Tests not ported
//!
//! None of the C++ tests of the ported files are left out. The tests are in
//! [`downstream_message_sequencer_tests`], [`upstream_replay_buffer_tests`],
//! `proto_fetcher_metrics_tests`, `fragment_directives_utils_tests`,
//! `gmail_otp_sender_domain_matcher_tests`,
//! `critical_action_redirect_metrics_recorder_tests`,
//! `decaying_bloom_filter_tests` and `session_sync_prefs_tests`, and at the end
//! of the other modules. The C++ `session_sync_service` has no test.
//!
//! ## Differences from the C++
//!
//! - The proto types `browser_actuator::ActuatorDownstreamMessage`,
//!   `ActuatorUpstreamMessage`, `ActuatorDownstreamPayloadType` and
//!   `ControlCommand::UpstreamUnavailable::Reason` are generated and not in
//!   `chromium-proto`. The ported code takes the fields it uses as traits or
//!   as its own types: `SequencedDownstreamMessage`, `UpstreamEnvelope`,
//!   `ActuatorDownstreamPayloadType` (an open number with the proto values)
//!   and `UnavailableReason`.
//! - `UpstreamReplayBuffer` takes the serialized size from
//!   `UpstreamEnvelope::byte_size()`, in place of `ByteSizeLong()`.
//! - `DVLOG` logging is not ported.
//! - Messages, bodies and URLs of the fragment functions are `&[u8]` and
//!   `Vec<u8>`: binary data stays bytes.
//! - `UpstreamReplayBuffer` records its histograms on a
//!   `chromium_base::metrics::Histograms` handle that is passed to it. The
//!   metrics modules `proto_fetcher_metrics` and
//!   `critical_action_redirect_metrics_recorder` record on a thread-local
//!   handle, returned by their `histograms()` function.
//! - `ElapsedTimer` and `ProtoFetcherMetrics` take an `Rc<dyn Clock>`, in place
//!   of a raw pointer. `proto_fetcher_metrics::SystemClock` is the clock for
//!   the real time, as `chromium-base` has no clock of its own.
//! - Retry counts of `CumulativeProtoFetcherMetrics::record_retry_count` are
//!   clamped to 0..=100. The C++ test expects a count of 101 in the bucket 100.
//! - The `DataError` status has the label `DataError`, as in C++. No test
//!   covers it, because `ProtoFetcherStatus` has no constructor for that
//!   state.
//! - `GmailOtpSenderDomainMatcher` takes its `WwwStripper` and `Idna` as
//!   parameters, in place of the global state of `url_formatter`.
//!   `GmailOtpSenderDomainMatcher::new` takes the `Rc<DomainRelationChecker>`
//!   that the C++ constructors take as a `raw_ref` or a `unique_ptr`.
//! - `fragment_directives_utils` takes the URL as `GURL` values and bytes, and
//!   does not use global state. `SplitUrlTextFragmentDirective` returns false
//!   and changes neither output when the directive starts past the end of the
//!   URL.
//! - `CriticalActionRedirectMetricsRecorder::new` asserts that the capacity is
//!   positive, in place of the C++ `CHECK`. The caches are a small LRU cache
//!   of this module, in place of `base::LRUCache`.
//! - `SessionSyncPrefs` holds its pref service as an `Rc<PrefService>`, which the
//!   pref change registrar needs too. `is_device_tab_visibility_enabled` takes
//!   the `FeatureList` to read from, as `chromium-base` has no global feature
//!   list. It is false on Android and iOS, as in C++.
//! - `SessionSyncPrefs::garbage_collect_unknown_hidden_sessions` takes a
//!   `BTreeSet<String>`, in place of `std::set<std::string>`.
//! - `SessionSyncService` is a trait. The C++ constructor and destructor are
//!   empty, and are not needed. `get_global_id_mapper` returns an `Option`,
//!   as the C++ returns a pointer. The data type controller delegate is
//!   returned as a `Weak<RefCell<_>>`, in place of `base::WeakPtr`.
//!
//! Sizes and Rust limits of the C++ CHECKs are `assert!` calls. Each one is
//! documented with a `# Panics` section where it is reachable from the public
//! API.

pub mod critical_action_redirect_metrics_recorder;
#[cfg(test)]
mod critical_action_redirect_metrics_recorder_tests;
pub mod decaying_bloom_filter;
#[cfg(test)]
mod decaying_bloom_filter_tests;
pub mod downstream_message_sequencer;
#[cfg(test)]
mod downstream_message_sequencer_tests;
pub mod extreme_lightweight_detector_util;
pub mod fragment_directives_utils;
#[cfg(test)]
mod fragment_directives_utils_tests;
pub mod gmail_otp_sender_domain_matcher;
#[cfg(test)]
mod gmail_otp_sender_domain_matcher_tests;
pub mod payload_type_mapping;
pub mod proto_fetcher_metrics;
#[cfg(test)]
mod proto_fetcher_metrics_tests;
pub mod session_sync_prefs;
#[cfg(test)]
mod session_sync_prefs_tests;
pub mod session_sync_service;
pub mod stream_connection_delegate;
pub mod upstream_replay_buffer;
#[cfg(test)]
mod upstream_replay_buffer_tests;
