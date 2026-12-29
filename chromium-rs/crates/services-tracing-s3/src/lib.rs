// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of Chromium's `services/tracing` for perfetto:
//! the producer host, the perfetto tracing backend, the commit data mojom
//! traits, and the system trace writer.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//! - `services/tracing/perfetto/producer_host.h`, `.cc`: module
//!   [`producer_host`].
//! - `services/tracing/public/cpp/perfetto/perfetto_tracing_backend.h`, `.cc`:
//!   module [`perfetto_tracing_backend`].
//! - `services/tracing/public/cpp/perfetto/system_trace_writer.h`: module
//!   [`system_trace_writer`].
//! - `services/tracing/public/mojom/commit_data_request_mojom_traits.h`, `.cc`:
//!   module [`commit_data_request_mojom_traits`].
//!
//! ## Not ported
//! - Perfetto itself. The producer and consumer interfaces, the shared memory
//!   arbiter and trace writers, the observable events, the trace stats and the
//!   tracing service state are traits or stand-in structs in [`perfetto_api`].
//!   The protobuf parsing of the service state is a
//!   [`perfetto_api::TracingServiceStateParser`].
//! - The mojo data pipe drainer and the data pipe itself. They are the
//!   [`perfetto_tracing_backend::MojoDataPipes`] trait, which the caller
//!   supplies.
//! - Trace events and the trace macros. `TRACE_TIME_TICKS_NOW()` is supplied
//!   by [`system_trace_writer::TraceContext`].
//! - The `ThreadIsInTraceEvent` guard that `CommitData` sets while it sends the
//!   IPC: it is the tracing thread-local, and the trace events are not ported.
//! - The sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`,
//!   `DETACH_FROM_SEQUENCE`), since the port runs on one thread.
//! - The body of `ProducerEndpoint::UnregisterDataSource`, which does nothing in
//!   the C++ either.
//!
//! ## Tests not ported
//! None of these files has a unit test in the source tree. The tests of this
//! crate were written from the C++ code: the commit data conversions, the weak
//! pointers of the factory, the batches and flush acknowledgements of the
//! system trace writer, the 32-bit buffer size of the trace stats, and the
//! service state query after the consumer host is gone. Their expected values
//! are the ones the C++ gives.
//!
//! ## Differences from the C++
//! - Everything runs on one thread, on [`chromium_base::task::TaskQueue`]. The
//!   C++ `base::Lock` and the calls from other threads become calls or posts on
//!   that queue.
//! - Pointers that the C++ code keeps and invalidates are `Weak` references
//!   with a flag ([`perfetto_tracing_backend::WeakPtr`]). The mojo receivers
//!   hold a target with a `Weak`, so that no `Rc` cycle is made. The C++
//!   destructors of the endpoints run when the muxer drops its handle.
//! - Without a `producer_endpoint_` (before `Initialize`) or a `consumer_`
//!   (after the consumer is gone), the port does nothing. The C++ expects both
//!   to be set. A commit reply is dropped, and a flush reply is not run.
//! - `ProducerHost::Initialize` is generic over the shared memory mapper, and the
//!   caller passes the region. The C++ creates the `ChromeBaseSharedMemory`
//!   itself, and the system calls for it are in the mapper.
//! - `ProducerHost`, `ProducerEndpoint` and `ConsumerEndpoint` are built with
//!   `Rc::new_cyclic`, since the callbacks need a weak reference to them. The
//!   muxer owns a handle, which dereferences to the state and runs the C++
//!   destructor when it is dropped.
//! - The mojo `ReportBadMessage` is
//!   [`perfetto_tracing_backend::BackendDependencies::report_bad_message`],
//!   which the caller implements for the message being handled.
//! - The `json_agent_label_filter` of the Chrome config is not carried by the
//!   stand-in `ChromeConfig` of `services_tracing_s4`. The filter sent is the
//!   proto default, the empty string.
//! - `TraceConfig::deferred_start()` is
//!   [`perfetto_tracing_backend::BackendDependencies::deferred_start`], since the
//!   stand-in `TraceConfig` does not have that field.
//! - The `ObservableEvents::Type` bits and the `kPerfettoSharedMemorySizeBytes`
//!   and `kPerfettoSMBPageSizeBytes` features come from
//!   [`perfetto_tracing_backend::BackendDependencies`], since the Perfetto headers
//!   and the feature list are not in this crate.
//! - The capacity of the mojo data pipe is the caller's choice, in
//!   [`perfetto_tracing_backend::MojoDataPipes::create_data_pipe`]. Mojo's
//!   default for null options is 64 KiB, with 1-byte elements, in
//!   `mojo/core/core_ipcz.cc`.
//! - `CommitDataRequest` is a plain struct with the members that the traits
//!   copy. The mojom read cannot fail here, because the byte strings are
//!   `Vec<u8>`, so the conversions return values.
//! - The `TracingServiceState` is kept as its serialized bytes, and the
//!   `ParseFromString` result is `None` where the C++ leaves a partly parsed
//!   state. The callback then gets the default state.
//! - `SystemTraceWriter` copies each chunk of data before the trace call, since
//!   the Rust trace context does not borrow the buffer.
//! - The `ProducerHost::Initialize` takes the region in the chromium-base form.
//!   The mojom region holds a mojo handle, so the conversion both ways is
//!   [`perfetto_tracing_backend::BackendDependencies::shared_memory_region_to_mojom`]
//!   for the connection, and the caller converts the region of the producer.
//! - The `DCHECK`s are `debug_assert!`s. The `CHECK`s of the destructor and of
//!   `ConnectConsumer` are `assert!`s. The `CHECK`s of
//!   `SetConsumerConnectionFactory` are not needed, since its arguments are not
//!   optional. `NOTREACHED` calls are `panic!`s.

pub mod commit_data_request_mojom_traits;
pub mod perfetto_api;
pub mod perfetto_tracing_backend;
pub mod producer_host;
pub mod system_trace_writer;
