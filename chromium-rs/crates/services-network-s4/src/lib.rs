// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `services/network` (slice 4).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/network/public/cpp/request_destination.{h,cc}`
//!   (module `request_destination`)
//! - `services/network/public/cpp/local_network_access_check_result.{h,cc}`
//!   (module `local_network_access_check_result`)
//! - `services/network/public/cpp/integrity_metadata.{h,cc}`
//!   (module `integrity_metadata`)
//! - `services/network/public/cpp/web_sandbox_flags.{h,cc}`
//!   (module `web_sandbox_flags`)
//! - `services/network/trust_tokens/types.{h,cc}` (module `trust_tokens_types`,
//!   the functions of namespace `network::internal`)
//! - `services/network/public/cpp/timing_allow_origin_parser.{h,cc}`
//!   (module `timing_allow_origin_parser`)
//! - `services/network/public/cpp/trust_token_parameterization.h`
//!   (module `trust_token_parameterization`)
//! - `services/network/shared_dictionary/shared_dictionary_writer.h`
//!   (module `shared_dictionary_writer`)
//! - `services/network/trust_tokens/trust_token_key_commitment_getter.h`
//!   (module `trust_token_key_commitment_getter`)
//! - `services/network/web_bundle/web_bundle_memory_quota_consumer.h`
//!   (module `web_bundle_memory_quota_consumer`)
//! - `services/network/public/cpp/url_loader_completion_status.{h,cc}`
//!   (module `url_loader_completion_status`)
//! - `services/network/p2p/socket_throttler.{h,cc}` (module `socket_throttler`)
//! - `services/network/public/cpp/empty_url_loader_client.{h,cc}`
//!   (module `empty_url_loader_client`)
//! - `services/network/trust_tokens/trust_token_operation_metrics_recorder.{h,cc}`
//!   (module `trust_token_operation_metrics_recorder`)
//! - `services/network/public/cpp/unencoded_digests.{h,cc}`
//!   (module `unencoded_digests`)
//! - `services/audio/ml_model_manager.h` (module `ml_model_manager`, the
//!   interfaces only)
//! - `services/network/file_opener_for_upload.{h,cc}` (module
//!   `file_opener_for_upload`)
//! - `services/network/net_log_proxy_sink.{h,cc}` (module `net_log_proxy_sink`)
//! - `services/network/public/cpp/data_pipe_to_source_stream.{h,cc}` (module
//!   `data_pipe_to_source_stream`)
//! - `services/network/public/cpp/network_connection_tracker.{h,cc}` (module
//!   `network_connection_tracker`)
//!
//! ## Not ported
//!
//! Every C++ file of this slice is ported, and every function has a row in
//! `PORTED.tsv` that names its Rust item.
//!
//! ## Tests not ported
//!
//! Every C++ test of this slice is ported:
//!
//! - `services/network/net_log_proxy_sink_unittest.cc` (2 tests). The sink
//!   takes the NetLog as an argument, so each test has a NetLog of its own,
//!   and the posted capture mode updates run when the test pumps them.
//! - `services/network/public/cpp/data_pipe_to_source_stream_unittest.cc`
//!   (3 tests, each run with the 8 parameter sets). The pipe has no two-phase
//!   reads, so the test consumer stages the bytes; see the differences below.
//! - `services/network/public/cpp/network_connection_tracker_unittest.cc`
//!   (6 tests, all ported under the same names in snake case). The test uses a
//!   fake `NetworkChangeManager` in place of the network service, and the mock
//!   notifier is the connection type that the fake sends. The Rust module has
//!   two more tests, which the C++ does not have: one for a call that waits
//!   until the type arrives, and one that checks that an observer is not
//!   called synchronously.
//!
//! The tests of the ported files are ported: request_destination_unittest.cc,
//! timing_allow_origin_parser_unittest.cc, trust_tokens/types_unittest.cc,
//! web_sandbox_flags_unittest.cc,
//! trust_tokens/trust_token_operation_metrics_recorder_unittest.cc,
//! public/cpp/unencoded_digests_unittest.cc and
//! public/cpp/empty_url_loader_client_unittest.cc.
//!
//! ## Differences from the C++
//!
//! - `mojom::WebSandboxFlags` is a flag set in C++, but a plain enum in Rust.
//!   `web_sandbox_flags::WebSandboxFlagSet` holds the bits, and converts
//!   from and to the mojom enum.
//! - Enum-like constants keep their C++ names (`kDownloads` and so on), so
//!   that later crates find them.
//! - `RequestDestinationSet` is a `BTreeSet` rather than a `base::EnumSet`.
//! - `ParseTimingAllowOrigin` takes bytes. Origins are stored as `String`,
//!   as the mojom type needs, so bytes that are not UTF-8 become U+FFFD.
//! - `ParseWebSandboxPolicy` takes a `&str`, so its input is UTF-8. The C++
//!   takes any bytes.
//! - `SharedDictionaryWriter` is a plain trait. The C++ `base::RefCounted`
//!   is not ported: the owner decides how the writer is shared.
//! - `URLLoaderCompletionStatus` is the mojom Rust struct. Its constructors
//!   are functions that take `now` in place of `base::TimeTicks::Now()`, and
//!   `operator==` is `operator_eq`. `WriteIntoTrace` returns the trace
//!   entries, since perfetto is not ported.
//! - `P2PMessageThrottler` takes a `DataRateLimiterFactory` for the webrtc
//!   `DataRateLimiter`, which is not ported, and `DropNextPacket` takes the
//!   time in nanoseconds in place of `webrtc::TimeNanos()`.
//! - `EmptyURLLoaderClient` takes a `DataPipeDrainerFactory`, since
//!   `mojo::DataPipeDrainer` is not ported. The drain reports later, never
//!   from within the factory call. `EmptyURLLoaderClientWrapper` is kept in
//!   an `Rc` slot instead of deleting itself.
//! - `TrustTokenOperationMetricsRecorder` takes a clock and a `Histograms`
//!   in place of `base::TimeTicks::Now()` and the global histograms. Times
//!   are recorded in milliseconds, as `UmaHistogramTimes` records them.
//! - `ParseUnencodedDigestsFromHeaders` returns the mojom
//!   `UnencodedDigests`, and `ReportUnencodedDigestIssuesToDevtools` takes
//!   the mojom `Url` in place of `GURL`.
//! - `ml_model_manager` has the interfaces only. `media::MlModelHandle` is a
//!   trait, and `MlModelManagerImpl` is a trait that its implementation
//!   supplies.
//! - `FileOpenerForUpload` lives in an `Rc<RefCell<_>>`, since the reply
//!   callbacks of the client hold a `Weak` to it, as the C++ holds `WeakPtr`s.
//!   Borrows end before the client or the final callback runs, since a reply
//!   may come at once. `base::File` is a stand-in with the handle and the
//!   async flag of the mojom `ReadOnlyFile`. The files that are closed on a
//!   blocking sequence in C++ are dropped on the calling thread, since a
//!   handle is a number here.
//! - `NetLogProxySink` takes the NetLog and a `SequencedTaskRunner` in its
//!   constructor, in place of `NetLog::Get()` and `GetCurrentDefault()`. The
//!   NetLog observer is `Send`, so it posts the capture mode updates to the
//!   runner. The posted task finds the sink in a registry of the thread, since
//!   it cannot hold the sink. A bad `NetLogSource`, a source type or an event
//!   type that is not in the enum closes that receiver's pipe, as
//!   `mojo::ReportBadMessage` does. The C++ logs an event type that is not in
//!   its list, and this port cannot hold one.
//! - `DataPipeToSourceStream` has the two-phase read as the
//!   `DataPipeConsumerHandle` trait, and the watcher as `SimpleWatcher`. The
//!   owner of the stream calls `on_readable` when the watcher is ready. The
//!   output is a `WritableIOBuffer`, since the `IOBuffer` of `net-base-s4` is
//!   read-only. Its `read` and the other methods are inherent: the
//!   `SourceStream` trait of `net-url-request-s3` takes a read-only buffer, so
//!   the stream does not implement that trait here.
//! - `NetworkConnectionTracker` keeps its thread-safe part in
//!   `NetworkConnectionTrackerState`, which is `Send` and `Sync`. The mojo
//!   receiver stays with the tracker. `GetConnectionType` takes the caller's
//!   runner, which the C++ gets from `GetCurrentDefault()`. The callbacks and
//!   the observers are `Send`, and an observer is called on the runner it was
//!   added with. A notification to an observer that was removed meanwhile is
//!   dropped, as `ObserverListThreadSafe` does. The tracker's destructor
//!   checks that the non-leaky observers are gone. The calls that the C++
//!   tracker has for other threads (`GetConnectionType`, `IsOffline`, and the
//!   add and remove calls of the observers) are methods of the state, which a
//!   caller gets from `NetworkConnectionTracker::state`. The getter aliases
//!   `NetworkConnectionTrackerGetter` and `NetworkConnectionTrackerAsyncGetter`
//!   give that state, since the Rust tracker is not reference counted.
//! - The tests of the network connection tracker use a fake
//!   `NetworkChangeManager` instead of the network service, and pump the
//!   task queue instead of running a `RunLoop`. The thread-crossing test runs
//!   a thread of its own.

#![allow(non_upper_case_globals, non_camel_case_types, non_snake_case)]

pub mod data_pipe_to_source_stream;
pub mod empty_url_loader_client;
pub mod file_opener_for_upload;
pub mod integrity_metadata;
pub mod local_network_access_check_result;
pub mod ml_model_manager;
pub mod net_log_proxy_sink;
pub mod network_connection_tracker;
pub mod request_destination;
pub mod shared_dictionary_writer;
pub mod socket_throttler;
pub mod timing_allow_origin_parser;
pub mod trust_token_key_commitment_getter;
pub mod trust_token_operation_metrics_recorder;
pub mod trust_token_parameterization;
pub mod trust_tokens_types;
pub mod unencoded_digests;
pub mod url_loader_completion_status;
pub mod web_bundle_memory_quota_consumer;
pub mod web_sandbox_flags;
