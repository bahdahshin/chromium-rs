// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's perfetto configuration and startup tracing config.
//!
//! ## State
//!
//! This crate has not been accepted, because the class that owns the tracing
//! process and two C++ tests are not ported.
//!
//! ## C++ files covered
//! - `services/tracing/public/cpp/perfetto/perfetto_config.h`, `.cc`: ported in
//!   full, with the caller supplying the TraceConfig class and the perfetto
//!   protobuf messages (see below).
//! - `services/tracing/public/cpp/trace_startup_config.h`, `.cc`: ported in
//!   full, on the same terms. The Android-only paths are not ported.
//! - `services/tracing/public/cpp/perfetto/perfetto_traced_process.h`, `.cc`:
//!   not ported, see below.
//!
//! This slice is not complete. `perfetto_traced_process` is not ported, so the
//! slice does not count as ported yet.
//!
//! ## Caller-supplied dependencies
//! - `base::trace_event::TraceConfig` (`base/trace_event/trace_config.cc`) is
//!   reached through the [`chrome_trace_config::ChromeTraceConfig`] trait, which
//!   has exactly the methods that the ported code calls. No crate ports that
//!   class, and the port does not write it.
//! - perfetto's protobuf messages (`TraceConfig`, `DataSourceConfig`,
//!   `TrackEventConfig`, `ChromiumHistogramSamplesConfig`) and their serialized
//!   forms are reached through [`chrome_trace_config::TracingServices`]. The
//!   perfetto sources (`third_party/perfetto`) and `config.descriptor` are not in
//!   the source tree, so the field numbers and the wire format cannot be
//!   checked. The messages themselves are stand-ins in [`perfetto_model`], with
//!   only the members that the ported code sets.
//! - snappy (`third_party/snappy`) and the shared memory read of
//!   `--trace-config-handle` are also `TracingServices` calls.
//!
//! ## Not ported
//! - `perfetto_traced_process.h` and `.cc` (the class `PerfettoTracedProcess`
//!   and `PerfettoTracedProcess::DataSourceBase` and `DataSourceProxy`). They
//!   need the perfetto client library (`perfetto::Tracing`, `DataSource`,
//!   `TracingPolicy`), which is not in the source tree, and `base::Thread`,
//!   which `chromium-base` does not port. The mojo types they use are in
//!   `chromium-mojom`, but the class is not written yet. None of their
//!   functions is ported.
//! - The Android background startup flag: the Android body of
//!   `SetBackgroundStartupTracingEnabled` and the Android branch of
//!   `EnableFromBackgroundTracing` (`GetBackgroundStartupTracingFlagFromJava`).
//!   On Linux, the flag does nothing, as in the C++.
//! - The ChromeOS branches of `AddDataSourceConfigs` (the system and ARC data
//!   sources) are written, but they are compiled out: the port takes the
//!   Linux value of `IS_CHROMEOS` (false), so a ChromeOS build of this crate
//!   would need the flag as a parameter.
//! - The Windows branch of `AdaptDataSourceConfig` (ETW debug ids).
//!
//! ## Tests not ported
//! - `perfetto/perfetto_config_unittest.cc`: all 11 tests (`Simple`,
//!   `LegacyTraceEvent`, `DisabledCategories`, `PrivacyFiltering`,
//!   `DiscardBuffer`, `MultipleBuffers`, `ProcessFilter`, `Systrace` (ChromeOS
//!   and Cast only), `EnableSystemBackend_NonChrome`,
//!   `EnableSystemBackend_Chrome`, `BuiltinDataSource_ClockBoottime`). Each one
//!   parses a text-format `TraceConfig` through `base::TestProtoSetLoader`, which
//!   needs `third_party/perfetto/protos/perfetto/config/config.descriptor` from
//!   the build directory. That file and the perfetto protobuf code are not in
//!   the source tree, so the expected text cannot be produced or compared.
//! - `trace_startup_config_unittest.cc`: 13 of its 21 tests. Ported:
//!   `TraceStartupConfigNotEnabled`, `TraceStartupDisabledSystemOwner`,
//!   `TraceStartupConfigEnabledWithInvalidPath`, `CommandLineAccessors`,
//!   `EmptyInlinePerfettoConfig`, `ContentWithoutTraceConfig`,
//!   `InvalidJsonContent` and `EmptyContent`, in the test module of
//!   [`trace_startup_config`]. Not ported:
//!   - `TraceStartupEnabled`, `TraceStartupEnabledSystemOwner`,
//!     `TraceStartupConfigEnabledWithoutPath`, `ValidJsonContent`,
//!     `ValidProtoContent`, `ValidBase64Content`, `ValidInlinePerfettoConfig`,
//!     `ValidInlinePerfettoConfigWithDuration`, `ValidContentWithOnlyTraceConfig`,
//!     `ContentWithAbsoluteResultFilePath` and `ContentWithNegtiveDuration`:
//!     they enable tracing. Their expected values are perfetto messages that the
//!     tests read through `base::TestProtoLoader` (the descriptor file above),
//!     and the config they produce comes from the caller's `TraceConfig` and
//!     protobuf implementation, so no check of the port is possible here.
//!   - `InvalidInlinePerfettoConfig` and `InvalidProtoContent`: the input is
//!     base64 text, and it decodes to bytes that go to the caller's protobuf
//!     parser (`TracingServices`). The test needs a real parser to reject them.
//!
//! ## Differences from the C++
//! - The functions that the C++ takes from the `TraceStartupConfig` instance
//!   (`GetDefaultTraceBufferSize`, the default buffer size of
//!   `GetDefaultPerfettoConfig`, `AdaptPerfettoConfigForChrome`) take the
//!   default buffer size as a parameter where the instance is still being
//!   built. The argument-less [`perfetto_config::get_default_trace_buffer_size`]
//!   reads the instance.
//! - `TraceStartupConfig::GetInstance()` returns an `Rc` to the instance of the
//!   thread. The C++ instance is process-wide; here it is per thread, because
//!   the tests run on several threads. The C++ destructor that clears
//!   `g_instance` has no counterpart; the instance stays until the thread ends.
//! - The C++ `TraceStartupConfig` constructor registers itself as the instance.
//!   [`trace_startup_config::TraceStartupConfig::new`] does not register; use
//!   [`trace_startup_config::initialize_from_command_line`].
//! - Where the C++ parse functions fail after writing part of a message, the
//!   port has no partial result (see `TracingServices`).
//! - The track order of the process filter and of the histogram names follows
//!   the order that [`chrome_trace_config::ChromeTraceConfig`] returns. The C++
//!   uses `std::unordered_set`, whose order is not specified.
//! - `kTraceClockId` is `BUILTIN_CLOCK_MONOTONIC` (3), perfetto's value on
//!   Linux. The enum is in perfetto's `builtin_clock.proto`, which is not in the
//!   tree, so the number is not compared with the C++.
//! - `ByteSize` is a small port in [`byte_size`]: a signed byte count with
//!   `kib`, `mib`, `in_kib`.
//!

pub mod byte_size;
pub mod chrome_trace_config;
pub mod perfetto_config;
pub mod perfetto_model;
pub mod trace_startup_config;
