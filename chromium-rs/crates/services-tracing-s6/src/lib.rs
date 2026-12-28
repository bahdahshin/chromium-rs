// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `services/tracing/public/cpp` and
//! `services/cert_verifier/cert_net_url_loader`.
//!
//! ## State
//!
//! This crate has not been accepted, because the reader for the JSON export is
//! not ported, and 21 tests have not been compared with the C++.
//!
//! ## Not ported
//!
//! - `services/tracing/public/cpp/perfetto/traced_value_proto_writer.{h,cc}`:
//!   the writer encodes `DebugAnnotation.NestedValue` with protozero. The
//!   generated Perfetto header `third_party/perfetto/protos/perfetto/trace/
//!   track_event/debug_annotation.pbzero.h` is not in the source tree, so the
//!   field numbers cannot be taken from it. The `base::trace_event::TracedValue`
//!   interface is in `base/trace_event/traced_value.h`, but no crate ports it.
//! - `services/tracing/public/cpp/trace_json_export_reader.{h,cc}`: not
//!   ported yet. The pieces it needs exist: the `TraceJsonExporter` and
//!   `TracingSessionHost` mojom types are in `chromium-mojom`, the drainer is a
//!   trait in `services-network-s4`, and `TaskQueue::post_delayed` in
//!   `chromium-base` can carry the timeouts.
//!
//! ## Tests not ported
//!
//! - `services/tracing/public/cpp/perfetto/traced_value_proto_writer_unittest.cc`:
//!   needs the generated Perfetto protobuf classes, which are not in the tree.
//! - `services/tracing/public/cpp/trace_json_export_reader_unittest.cc`: not
//!   ported, because the reader it tests is not ported.
//! - `services/tracing/public/cpp/system_tracing_service_unittest.cc`: ported
//!   in `system_tracing_service::tests`. The C++ tests set the environment
//!   variable `PERFETTO_PRODUCER_SOCK_NAME` and use the Perfetto mock system
//!   service. The Rust tests pass the socket name in and use a Unix listener
//!   as a stand-in for the mock service, so they can run in parallel. The
//!   environment lookup itself is not tested.
//!
//! ## Differences from the C++
//!
//! - `CertNetFetcherURLLoader` keeps the state of its `AsyncCertNetFetcherURLLoader`
//!   on the creation thread. The Rust fetcher is `Send`. Each call posts the work
//!   to the creation thread's `TaskQueue`, and a thread-local registry, keyed
//!   by the fetcher's id, finds the `!Send` state there. Requests are shared
//!   through `Arc` with a `Mutex` and `Condvar`. Creating a request on a thread
//!   that has ended fails at once, as `PostTask` does on a dead task runner.
//! - `CertNetFetcherURLLoader::Shutdown()` is posted to the creation thread when
//!   it is called from another thread. The C++ only allows the call on the
//!   creation thread. Dropping the Rust fetcher also shuts it down, which the
//!   C++ destructor does not do.
//! - The traffic annotation of the fetches has the description "The annotation
//!   of the certificate verifier's URL loader." The C++ annotation has a full
//!   `semantics` and `policy` text, which `define_network_traffic_annotation`
//!   does not keep.
//! - `SystemTracingService` connects on the calling thread. The C++ posts the
//!   connect to the thread pool and replies later. Here the reply runs before
//!   `open_producer_socket` returns.
//! - The connected socket goes to the child as `mojom::base::File` with
//!   `Handle(raw_fd)`. The descriptor is released from its `OwnedFd` with
//!   `into_raw_fd`, and no table closes it when the reply is dropped.
//! - Perfetto's default producer socket path (`perfetto::GetProducerSocket()`
//!   in `third_party/perfetto/include/perfetto/tracing/default_socket.h`) is
//!   not in the source tree. When the environment variable is unset, this port
//!   uses an empty name, and the connect fails.

pub mod cert_net_url_loader;
pub mod system_tracing_service;
