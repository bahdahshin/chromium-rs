// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `services/network` (slice 4).
//!
//! ## State
//!
//! This crate has not been accepted, because the network connection tracker,
//! the data pipe source stream, the net log proxy and the opener of files for
//! upload are not ported.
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
//!
//! ## Not ported
//!
//! These C++ files are not ported in this crate yet. Each function has a
//! `missing` row in `PORTED.tsv` with its reason:
//!
//! - `services/network/file_opener_for_upload.{h,cc}`: the
//!   `OriginatingProcessId` and `base::File` types of the mojom callback do
//!   not match the crate's stand-ins, and the conversion is not written yet.
//! - `services/network/net_log_proxy_sink.{h,cc}`: the NetLog capture-mode
//!   observer must be `Send`, but the mojo bindings of this crate use `Rc`.
//! - `services/network/public/cpp/data_pipe_to_source_stream.{h,cc}`: the
//!   `SourceStream::read` contract writes into the caller's `IOBuffer`, which
//!   the `IOBuffer` trait of `net-base-s4` does not allow. The data pipe
//!   watcher (`mojo::SimpleWatcher`) and the two-phase reads
//!   (`BeginReadData`, `EndReadData`) are not in `chromium-mojom`.
//! - `services/network/public/cpp/network_connection_tracker.{h,cc}`: the
//!   tracker and its observers work across threads, and this crate's mojo
//!   bindings run on one thread.
//!
//! ## Tests not ported
//!
//! These C++ tests are not ported yet, and each has a reason:
//!
//! - `services/network/net_log_proxy_sink_unittest.cc` (2 tests): the sink is
//!   not ported, see above.
//! - `services/network/public/cpp/data_pipe_to_source_stream_unittest.cc`
//!   (3 tests, each run with 8 parameters): the stream is not ported, see
//!   above.
//! - `services/network/public/cpp/network_connection_tracker_unittest.cc`
//!   (6 tests): the tracker is not ported, see above.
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

#![allow(non_upper_case_globals, non_camel_case_types, non_snake_case)]

pub mod empty_url_loader_client;
pub mod integrity_metadata;
pub mod local_network_access_check_result;
pub mod ml_model_manager;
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
