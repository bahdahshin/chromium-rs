// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `services/tracing/public/cpp` and
//! `services/cert_verifier/cert_net_url_loader`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `services/tracing/public/cpp/perfetto/traced_value_proto_writer.{h,cc}`:
//!   the writer encodes `DebugAnnotation.NestedValue` with protozero. The
//!   Perfetto `.proto` schema and the `base::trace_event::TracedValue` writer
//!   interface are not in the source tree or in any crate, so the field
//!   numbers cannot be taken from them.
//! - `services/cert_verifier/cert_net_url_loader/cert_net_fetcher_url_loader.{h,cc}`:
//!   not ported yet.
//! - `services/tracing/public/cpp/trace_json_export_reader.{h,cc}`: not ported yet.
//!
//! ## Tests not ported
//!
//! - `services/tracing/public/cpp/perfetto/traced_value_proto_writer_unittest.cc`:
//!   needs the generated Perfetto protobuf classes, which are not in the tree.
//! - `services/tracing/public/cpp/trace_json_export_reader_unittest.cc`: not
//!   ported yet, because the reader it tests is not ported.
//! - `services/cert_verifier/cert_net_url_loader/cert_net_fetcher_url_loader_unittest.cc`:
//!   not ported yet, because `CertNetFetcherURLLoader` it tests is not ported.
//! - `services/tracing/public/cpp/system_tracing_service_unittest.cc`: ported
//!   in `system_tracing_service::tests`. The C++ tests set the environment
//!   variable `PERFETTO_PRODUCER_SOCK_NAME` and use the Perfetto mock system
//!   service. The Rust tests pass the socket name in and use a Unix listener
//!   as a stand-in for the mock service, so they can run in parallel. The
//!   environment lookup itself is not tested.
//!
//! ## Differences from the C++
//!
//! - `SystemTracingService` connects on the calling thread. The C++ posts the
//!   connect to the thread pool and replies later. Here the reply runs before
//!   `open_producer_socket` returns.
//! - The connected socket goes to the child as `mojom::base::File` with
//!   `Handle(raw_fd)`. The descriptor is released from its `OwnedFd` with
//!   `into_raw_fd`, and no table closes it when the reply is dropped.
//! - Perfetto's default producer socket path (`perfetto::GetProducerSocket()`
//!   in `third_party/perfetto/include/perfetto/tracing/default_socket.h`) is
//!   not in the source tree. When the environment variable is unset, the name
//!   is empty, and the connect fails.

pub mod system_tracing_service;
