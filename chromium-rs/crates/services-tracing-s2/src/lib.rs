// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's perfetto configuration and startup tracing config.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//! - `services/tracing/public/cpp/perfetto/perfetto_config.h`, `.cc`: ported in
//!   full, with the caller supplying the TraceConfig class and the perfetto
//!   protobuf messages (see below).
//! - `services/tracing/public/cpp/trace_startup_config.h`, `.cc`: ported in
//!   full, on the same terms. The Android-only paths are not ported.
//! - `services/tracing/public/cpp/perfetto/perfetto_traced_process.h`, `.cc`:
//!   ported in [`perfetto_traced_process`], with the Perfetto client library,
//!   `base::Thread`, the platform, the tracing backend and the mojo service
//!   behind [`perfetto_traced_process::PerfettoEnvironment`]. The one function
//!   of the header that has no definition in the tree is not ported (see below).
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
//! - The Perfetto client library, `base::Thread`, `PerfettoPlatform`,
//!   `PerfettoTracingBackend`, the common data sources, the feature parameters
//!   of `tracing_features` and the mojo system tracing service are reached
//!   through [`perfetto_traced_process::PerfettoEnvironment`] and the traits of
//!   that module. The mojom bindings come from `chromium-mojom`.
//!
//! ## Not ported
//! - `PerfettoTracedProcess::SetupStartupTracing` (declared in
//!   `perfetto_traced_process.h`): the header declares it, and no file of the
//!   source tree defines it, so there is nothing to port. This is the only
//!   function of the slice that is not ported, and the slice's
//!   `perfetto_traced_process.h` is therefore not complete.
//! - Android and other systems: the Android background startup flag (the
//!   Android body of `SetBackgroundStartupTracingEnabled` and the Android branch
//!   of `EnableFromBackgroundTracing`, `GetBackgroundStartupTracingFlagFromJava`),
//!   the Windows branch of `AdaptDataSourceConfig` (ETW debug IDs). On Linux,
//!   the flag does nothing, as in the C++.
//! - The `LOG` that `OnPerfettoLogMessage` streams the message to. The severity
//!   and the message are computed by [`perfetto_traced_process::on_perfetto_log_message`].
//! - The `platform` and `log_message_callback` fields of `perfetto::TracingInitArgs`.
//!   The platform is the `PerfettoPlatform` singleton, which the
//!   [`perfetto_traced_process::PerfettoEnvironment`] owns.
//! - The `DCHECK_CALLED_ON_VALID_SEQUENCE` checks on `perfetto_sequence_checker_`
//!   and `sequence_checker_`. Each data source is used on its own task runner.
//! - The `system_consumer_enabled_for_testing_` member of the class, which the
//!   `.cc` never reads or writes.
//! - The ChromeOS branches of `AddDataSourceConfigs` are not compiled in for
//!   the Linux build of `TraceStartupConfig`. They are reached with
//!   [`perfetto_config::ChromeOsBuild`], as [`perfetto_config::add_data_source_configs_for_os`]
//!   and [`perfetto_config::get_default_perfetto_config_for_os`] take it. The
//!   functions without `_for_os` use the Linux values.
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
//! - `trace_startup_config_unittest.cc`: 15 of its 21 tests are ported in the
//!   test module of [`trace_startup_config`]: `TraceStartupEnabled`,
//!   `TraceStartupConfigNotEnabled`, `TraceStartupDisabledSystemOwner`,
//!   `TraceStartupEnabledSystemOwner`, `TraceStartupConfigEnabledWithoutPath`,
//!   `TraceStartupConfigEnabledWithInvalidPath`, `CommandLineAccessors`,
//!   `EmptyInlinePerfettoConfig`, `ContentWithoutTraceConfig`,
//!   `InvalidJsonContent`, `EmptyContent`, `ValidJsonContent`,
//!   `ValidContentWithOnlyTraceConfig`, `ContentWithAbsoluteResultFilePath` and
//!   `ContentWithNegtiveDuration`. Their expected values are the port's own,
//!   or the C++ values, with the fake `ChromeTraceConfig` and `TracingServices`
//!   of the test module. The track event bytes that `ValidJsonContent`,
//!   `ValidContentWithOnlyTraceConfig` and `ContentWithNegtiveDuration` compare
//!   with `base::trace_event::TraceConfig(...).ToPerfettoTrackEventConfigRaw`
//!   are not checked: that class's implementation, `base/trace_event/trace_config.cc`,
//!   is in no crate, so the expected bytes cannot be produced.
//!   Not ported:
//!   - `ValidProtoContent`, `ValidBase64Content`, `ValidInlinePerfettoConfig` and
//!     `ValidInlinePerfettoConfigWithDuration`: their expected values are
//!     perfetto messages that the tests parse from text with
//!     `base::TestProtoLoader` (the descriptor file above), which is not in the
//!     source tree.
//!   - `InvalidInlinePerfettoConfig` and `InvalidProtoContent`: the input is
//!     base64 text, and it decodes to bytes that go to the caller's protobuf
//!     parser (`TracingServices`). The test needs a real parser to reject them.
//! - `perfetto_traced_process.cc` and `.h` have no unit test in the source tree.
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
//! - [`perfetto_traced_process::PerfettoTracedProcess`] is per thread, as above.
//!   Its instance is held weakly by the thread, and the owner of an instance
//!   that was made with a task runner ends it by dropping it, which clears the
//!   thread's reference, as the C++ destructor does. The instance made by
//!   `maybe_create_instance` is held for the thread's lifetime, as the C++
//!   `NoDestructor` static is held for the process.
//! - `SetAllowSystemTracingConsumerForTesting` sets a flag of this thread only.
//! - The C++ holds the `allow_system_consumer_lock_` while it runs the consumer
//!   callback; here the callback and the runner are copied out first, so the
//!   callback may call back into the process.
//! - `StopTracing` passes `StopTracingImpl` a callback that always runs the
//!   original one, as the C++ wrapper does. The wrapper's sequence check is not
//!   ported.
//! - `shmem_size_hint_kb` is the shared memory size in bytes divided by 1024,
//!   truncated towards zero, and then stored as `u32`, as the C++ assigns an
//!   `int` to the field.
//! - `GetTaskRunner()` of a data source defaults to the process's task runner,
//!   which is the task runner of the `PerfettoPlatform` too.
//! - `CanAdoptStartupSession` compares the two trace configs through
//!   [`perfetto_traced_process::PerfettoEnvironment::is_equivalent_trace_config`],
//!   and then asks the Perfetto default through
//!   `perfetto_can_adopt_startup_session`, whose source is not in the tree. The
//!   environment is a parameter of [`perfetto_traced_process::DataSourceProxy::can_adopt_startup_session`],
//!   so it needs no process instance, as the C++ method needs none.
//! - The `ConsumerConnectionFactory` returns the service object as a shared
//!   handle, where the C++ returns a reference to the remote.
//!
pub mod byte_size;
pub mod chrome_trace_config;
pub mod perfetto_config;
pub mod perfetto_model;
pub mod perfetto_traced_process;
pub mod trace_startup_config;
