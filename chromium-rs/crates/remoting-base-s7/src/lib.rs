// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `remoting/base` files of the slice `remoting-base-s7`:
//!
//! - `leaky_bucket.{h,cc}` is [`leaky_bucket`].
//! - `task_util.h` is [`task_util`].
//! - `gaia_oauth_client.{h,cc}` is [`gaia_oauth_client`].
//! - `compute_engine_service_client.{h,cc}` is [`compute_engine_service_client`].
//! - `protobuf_http_stream_parser.{h,cc}` is [`protobuf_http_stream_parser`].
//! - `protobuf_http_stream_request.{h,cc}` is [`protobuf_http_stream_request`],
//!   in part.
//! - `perfetto_trace_merger.{h,cc}` is [`perfetto_trace_merger`], in part.
//!
//! Every C++ function of these files has a row in `PORTED.tsv`. A file counts
//! as ported only when all its rows are filled in and none is `missing`. Of the
//! files above, `leaky_bucket`, `task_util`, `gaia_oauth_client`,
//! `compute_engine_service_client` and `protobuf_http_stream_parser` are
//! ported. `protobuf_http_stream_request` and `perfetto_trace_merger` are not.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `remoting/base/leaky_bucket.h`, `remoting/base/leaky_bucket.cc`
//! - `remoting/base/task_util.h`
//! - `remoting/base/gaia_oauth_client.h`, `remoting/base/gaia_oauth_client.cc`
//! - `remoting/base/compute_engine_service_client.h`,
//!   `remoting/base/compute_engine_service_client.cc`
//! - `remoting/base/protobuf_http_stream_parser.h`,
//!   `remoting/base/protobuf_http_stream_parser.cc`
//! - `remoting/base/protobuf_http_stream_request.h`,
//!   `remoting/base/protobuf_http_stream_request.cc`, in part
//! - `remoting/base/perfetto_trace_merger.h`,
//!   `remoting/base/perfetto_trace_merger.cc`, in part
//!
//! ## Not ported
//!
//! - `protobuf_http_stream_request`: `StartRequestInternal`, `OnStreamClosed`,
//!   `OnComplete` and `OnStreamReadyTimeout`. They need two members of
//!   `ProtobufHttpRequestBase` in `remoting-host-s9`, which are `pub(crate)`:
//!   `url_loader` (to call `DownloadAsStream` and to read the status of a
//!   finished request) and `invalidator` (which the close path runs so that the
//!   client drops the request). `ProtobufUrlLoader` has no `download_as_stream`
//!   either. The request is therefore not an implementation of
//!   `ProtobufHttpRequestOps`, and `ProtobufHttpClient::execute_request` cannot
//!   start it. The accessors that would fix this are: make `url_loader` and
//!   `invalidator` `pub`, make `get_url_loader_status` `pub`, and add
//!   `download_as_stream` to `ProtobufUrlLoader`.
//! - `perfetto_trace_merger`: `MergePerfettoTraces`, `RewritePacketSequenceId`,
//!   `EmitPacket`, `FieldSubspan`, `IsValidKnownPacketFieldWireType`,
//!   `ShouldDropPacketField` and `ClassifyClockSnapshot`. They read Perfetto's
//!   `TracePacket` and `ClockSnapshot` with `protozero::ProtoDecoder`, and they
//!   use field numbers. Perfetto's headers, protocol buffers and `protozero` are
//!   not in the source tree, so the numbers cannot be compared with the C++.
//! - `protobuf_http_client_test_messages.proto` messages are not in
//!   `chromium-proto`. The parser tests write their bytes out instead.
//!
//! ## Tests not ported
//!
//! - `perfetto_trace_merger_unittest.cc`: all tests. `EmptyAndInvalidOptions`,
//!   `RemapsCollidingSequenceIdsAcrossProducers`,
//!   `HandlesMalformedAndTruncatedInputsSafely`,
//!   `ValidatesExtendedPacketMetadataWireTypesAndClockSnapshotLimits`,
//!   `DeduplicatesGlobalClockSnapshotsAndPreservesSequenceScopedSnapshots`,
//!   `DropsCompressedWrapperAndPerSessionServicePackets`,
//!   `EnforcesMaxOutputBytesAndSequenceLimits` and
//!   `GzipRoundTripAndCapEnforcement` build their input with the Perfetto
//!   protocol buffer writers (`pbzero`), which are not in the tree, and check the
//!   output with `protozero`. All of them also call `MergePerfettoTraces`, which
//!   is `missing` here. `MergesRealPerfettoTraceProducerOutputs` also runs
//!   the real Perfetto producer, which this port does not have. The gzip round
//!   trip also needs a decompressor, which is not in the tree.
//!   `gzip_compress_perfetto_trace` has its own tests with a fake compressor,
//!   and `GzipCompressor` is the zlib calls it needs.
//!
//! The tests of `leaky_bucket_unittest.cc` and `protobuf_http_stream_parser_unittest.cc`
//! are ported. `leaky_bucket_unittest.cc` has one test, `LargeTimeDelta_BucketIsEmpty`.
//! `protobuf_http_stream_parser_unittest.cc` has seven tests, `ParseStreamBodyInOneShot`,
//! `ParseSplitStreamBody`, `CloseStreamWithCancelled`, `ParseStreamBodyWithNoops_NoopsIgnored`,
//! `ParseSplitStreamBodyWithOnlyNoops_NoopsIgnored`, `ParseStreamBodyWithInvalidMessages_StreamIsClosed`
//! and `ParseStreamBodyWithInvalidStatus_StreamIsClosed`, and all are ported.
//!
//! The stream request tests (`StreamRequest*`, `StreamReadyTimeout`) are in
//! `protobuf_http_client_unittest.cc`, not in this slice. They are not ported
//! here, since the stream request cannot be started (see above).
//!
//! ## Differences from the C++
//!
//! - `base::TimeTicks::Now()` in `LeakyBucket`'s constructor reads a monotonic
//!   clock that starts at the first call. See [`leaky_bucket`].
//! - `WrapCallbackToCurrentSequence` and `PostWithCallback` take the queue of the
//!   caller, and the callback must be `Send`. See [`task_util`].
//! - `ComputeEngineServiceClient` reports an `INTERNAL` error for a response body
//!   that is not UTF-8, since `HttpStatus` holds text. See
//!   [`compute_engine_service_client`].
//! - `GaiaOAuthClient` is its own delegate in C++. Here a separate delegate holds
//!   a `Weak` pointer to the state. See [`gaia_oauth_client`].
//! - The stream parser reads the wire format with its own cursor, since
//!   `CodedInputStream` is not in the tree. It calls its callbacks after its
//!   borrow is released. See [`protobuf_http_stream_parser`].
//! - `ProtobufHttpStreamRequest` takes its message callback as a typed
//!   `Rc<dyn Fn(Box<M>)>`, and the callbacks run with the request not borrowed.
//!   See [`protobuf_http_stream_request`].

pub mod compute_engine_service_client;
pub mod gaia_oauth_client;
pub mod leaky_bucket;
pub mod perfetto_trace_merger;
pub mod protobuf_http_stream_parser;
pub mod protobuf_http_stream_request;
pub mod task_util;
