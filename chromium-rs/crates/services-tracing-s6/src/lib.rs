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
//!   ported in `traced_value_proto_writer`. The generated Perfetto header
//!   `debug_annotation.pbzero.h` is not in the source tree, so the field
//!   numbers and enum values of `DebugAnnotation.NestedValue` are parameters
//!   ([`NestedValueFields`](traced_value_proto_writer::NestedValueFields)).
//!   `base::trace_event::TracedValue` is not ported. Its `Writer` interface is
//!   the trait `TracedValueWriter`, and its `ProtoAppender` is the trait
//!   `ProtoAppender`. The protozero handles and the scattered buffer are
//!   replaced by a stack of open nodes. The fields of each node are written as
//!   the calls come, and a child is added to its parent when it closes.
//!
//! ## Tests not ported
//!
//! - `services/tracing/public/cpp/perfetto/traced_value_proto_writer_unittest.cc`:
//!   ported in `traced_value_proto_writer::tests`, all 6 tests. The tests
//!   create the writer directly, where the C++ fixture calls
//!   `RegisterTracedValueProtoWriter()`. They decode the bytes with a test
//!   decoder that uses fake field numbers. The C++ `ProtoInputStream` helper
//!   is replaced by that decoder.
//! - `services/tracing/public/cpp/trace_json_export_reader_unittest.cc`: ported
//!   in `trace_json_export_reader::tests`, all 8 tests. The C++ tests wait in
//!   real time. The Rust tests run the task queue in steps of mock time.
//! - `services/tracing/public/cpp/system_tracing_service_unittest.cc`: ported
//!   in `system_tracing_service::tests`. The C++ tests set the environment
//!   variable `PERFETTO_PRODUCER_SOCK_NAME` and use the Perfetto mock system
//!   service. The Rust tests pass the socket name in and use a Unix listener
//!   as a stand-in for the mock service, so they can run in parallel. The
//!   environment lookup itself is not tested.
//!
//! ## Differences from the C++
//!
//! - `trace_json_export_reader`: the C++ sequence is replaced by a
//!   `ReaderContext`, which holds the `TaskQueue` of the pipes and timers and
//!   the `DataPipeDrainerFactory` that starts the drainer. The drainer is
//!   supplied by the caller, since this crate has no `mojo::DataPipeDrainer`.
//!   The reader is returned as a `Box`, and its state is shared with the
//!   callbacks through `Rc` and `Weak`. The `on_data` and `on_complete`
//!   callbacks are required. The C++ accepts null ones and skips them.
//! - The `cert_net_fetcher_url_loader` tests use a fake server. The files of
//!   `net/data/cert_net_fetcher_impl_unittest` are not in the source tree, so
//!   the status lines, bodies and redirect target are chosen to match the C++
//!   expectations. The `Hang` test moves a mock clock past its 10 ms timeout,
//!   where the C++ waits for real time. The `Cache` test checks the cache of
//!   the fake server, not the HTTP cache of the network service. The `Gzip`
//!   test sends a gzip stream with one stored block. The fake decodes it before
//!   the fetcher reads it, as the network stack does. The fake handles only
//!   stored blocks, since no inflater is in the tree. The fetcher itself does
//!   not inflate.
//!   The `CancelAll` and `ParallelFetchDuplicates` tests hold the creation
//!   thread at a gate until all their requests are issued, since the fake
//!   answers at once. `SecureDnsDisabled` checks the policy that the factory
//!   receives, and not the interceptor of the C++ test.
//! - `CertNetFetcherURLLoader` keeps the state of its `AsyncCertNetFetcherURLLoader`
//!   on the creation thread. The Rust fetcher is `Send`. Each call posts the work
//!   to the creation thread's `TaskQueue`, and a thread-local registry, keyed
//!   by the fetcher's id, finds the `!Send` state there. Requests are shared
//!   through `Arc` with a `Mutex` and `Condvar`. Creating a request on a thread
//!   that has ended fails at once, as `PostTask` does on a dead task runner.
//! - `SetURLLoaderFactoryAndReconnector` panics when it is called on another
//!   thread than the creation thread. The C++ has no such check.
//! - `CertNetFetcherURLLoader::Shutdown()` is posted to the creation thread when
//!   it is called from another thread. The C++ only allows the call on the
//!   creation thread. Dropping the Rust fetcher also shuts it down, which the
//!   C++ destructor does not do.
//! - The traffic annotation of the fetches has the description "The annotation
//!   of the certificate verifier's URL loader." The C++ annotation has a full
//!   `semantics` and `policy` text, which `define_network_traffic_annotation`
//!   does not keep.
//! - `SystemTracingService` takes the `TaskQueue` of its caller, where the
//!   replies run, and connects on a thread of its own, where the C++ uses the
//!   thread pool. A `BackgroundRunner` can replace that. If it drops the task,
//!   the reply is an invalid file, as after a shutdown of the C++ thread pool.
//! - The connected socket goes to the child as `mojom::base::File` with
//!   `Handle(raw_fd)`. The descriptor is released from its `OwnedFd` with
//!   `into_raw_fd`, and no table closes it when the reply is dropped.
//! - Perfetto's default producer socket path (`perfetto::GetProducerSocket()`
//!   in `third_party/perfetto/include/perfetto/tracing/default_socket.h`) is
//!   not in the source tree. When the environment variable is unset, this port
//!   uses an empty name, and the connect fails.

pub mod cert_net_url_loader;
pub mod system_tracing_service;
pub mod trace_json_export_reader;
pub mod traced_value_proto_writer;
