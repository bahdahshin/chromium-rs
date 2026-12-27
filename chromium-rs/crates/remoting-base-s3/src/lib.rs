// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium's `remoting/base` in slice 3, with the
//! H.26x bitstream builder, the MPEG-2 TS descriptors and the interfaces of
//! the session authorization service.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `media/filters/h26x_annex_b_bitstream_builder.h` and `.cc`:
//!   `h26x_annex_b_bitstream_builder`.
//! - `media/formats/mp2t/descriptors.h` and `.cc`: `descriptors`.
//! - `media/filters/symphonia_source_bridge.h`: `symphonia_source_bridge`,
//!   as a trait.
//! - `remoting/base/email_utils.h` and `.cc`: `email_utils`, without
//!   `FormatEmailForDisplay`.
//! - `remoting/base/running_samples.h` and `.cc`: `running_samples`.
//! - `remoting/base/util.h` and `.cc`: `util`.
//! - `remoting/base/oauth_client.h`: `oauth_client`, as a trait.
//! - `remoting/base/perfetto_trace_config.h` and `.cc`:
//!   `perfetto_trace_config`, without `ToPerfettoConfig`.
//! - `remoting/base/perfetto_tracing.h` and `.cc`: `perfetto_tracing`, with
//!   the Perfetto SDK calls as the trait `TraceSink`.
//! - `remoting/base/session_authz_service_client.h` and `.cc`:
//!   `session_authz_service_client`, as a trait, with the retry policy.
//! - `remoting/base/session_authz_service_client_factory.h`:
//!   `session_authz_service_client_factory`, as a trait.
//! - `remoting/proto/session_authz_service.h` and `.cc`:
//!   `session_authz_service`, the request and response structs.
//! - `remoting/client/common/client_status_observer.h`:
//!   `client_status_observer`, as a trait.
//! - `remoting/signaling/ftl_support_host_device_id_provider.h` and `.cc`:
//!   re-exported from `remoting-host-s3`.
//!
//! ## Not ported
//!
//! - `remoting/base/auto_thread.h` and `.cc`: the thread keeps its task
//!   queue, and `chromium-base`'s `TaskQueue` is single-threaded (it is
//!   built on `Rc`), so a queue made on the new thread cannot be handed back
//!   to the caller. The Windows COM initialisation is only compiled for
//!   Windows.
//! - `remoting/base/perfetto_trace_config.cc`: `ToPerfettoConfig` builds a
//!   `perfetto::TraceConfig` protocol buffer, which no crate has.
//! - `remoting/base/email_utils.cc`: `FormatEmailForDisplay`. It needs
//!   `base::CollapseWhitespace` and `base::i18n::SanitizeUserSuppliedString`,
//!   and `chromium-base` has neither.
//! - `media/filters/symphonia_data_source_bridge.h` and `.cc`: they read a
//!   `DataSource` on a blocking task runner and wait for each read with
//!   `WaitableEvent::WaitMany`, which needs real threads. The Rust side is
//!   `cxx` and the `symphonia` crate, and no crate has them.
//! - `remoting/signaling/ftl_support_host_device_id_provider.cc`:
//!   `FtlSupportHostDeviceIdProvider::GetDeviceId`. Its implementation of
//!   `FtlDeviceIdProvider` is in `remoting-host-s3`, and a second one here
//!   would conflict with it.
//! - `remoting/client/common/logging.h`: `CLIENT_LOG` and `CLIENT_DLOG` are
//!   `LOG(INFO)` and `DLOG(INFO)`. Logging is left out of the ports.
//!
//! ## Tests not ported
//!
//! - `auto_thread_unittest.cc`: `AutoThreadTest.StartAndStop`,
//!   `ProcessTask`, `ThreadDependency`, `ThreadWithComMta` and
//!   `ThreadWithComSta`. They need `auto_thread`, which is not ported.
//! - `symphonia_data_source_bridge_unittest.cc`: all thirteen
//!   `SymphoniaDataSourceBridgeTest` cases. They need
//!   `symphonia_data_source_bridge`, which is not ported.
//! - `perfetto_trace_config_unittest.cc`: `DefaultConfigBuildsRingBufferAndPeriodicClear`,
//!   `DiscardBufferModeAndZeroClearPeriod`, `TrimsWhitespaceAndHandlesNegativeCategoryExclusions`
//!   and `WildcardCategoryOmitsGlobalDisable` check the `perfetto::TraceConfig`
//!   from `ToPerfettoConfig`, which is not ported.
//!   `ValidatesBoundsAndPositiveCategories` is ported.
//! - `email_utils_unittest.cc`: `FormatEmailForDisplayCollapsesWhitespaceAndElides`,
//!   `FormatEmailForDisplayUTF16Overload` and
//!   `FormatEmailForDisplaySanitizesDirectionalFormatting` need
//!   `FormatEmailForDisplay`, which is not ported. The other tests of the file
//!   are ported.
//!
//! ## Differences from the C++
//!
//! - The `has_...` functions of `Descriptors` return `bool` and write their
//!   out parameters, as the C++ does. `Descriptors::read` returns `None` for
//!   a negative `size`.
//! - `Descriptors::read` keeps the first descriptor for a tag that occurs
//!   twice, as `std::map::insert` does.
//! - `H26xAnnexBBitstreamBuilder::append_u64` panics when `num_bits` is
//!   more than 64, as the C++ `CHECK` does.
//! - `RunningSamples` keeps a `VecDeque` of samples. Its sum wraps on
//!   overflow.
//! - Most `DCHECK`s of the C++ are `debug_assert!`s. The check of the window
//!   size in `RunningSamples::new` is an `assert!`, which runs in release
//!   builds too. The sequence checks are left out.
//! - `ReplaceLfByCrLf` and `ReplaceCrLfByLf` take and return bytes, not
//!   text, because the C++ takes any bytes.
//! - `DesktopSize` and `DesktopRect` are the structs of `chromium-mojom`.
//!   `DesktopRect` stores `right` and `bottom` as the C++ accessors return
//!   them.
//! - `perfetto_tracing` takes the Perfetto SDK as the trait `TraceSink`. The
//!   tests use a fake sink, and they check the descriptors, initialization
//!   arguments and screen tracks that the crate sends. They do not parse a
//!   trace file. The tests of `perfetto_tracing_unittest.cc` that check the
//!   events in a trace (`TRACE_EVENT`, `RegistersChromiumAndWebRtcCategories`,
//!   and the `base::test::TracingEnvironment` tests) are ported with the
//!   calls that this crate makes; the events themselves are the SDK's.
//! - `perfetto_tracing`: the thread name observer and the session observer
//!   are called by the host (`on_thread_name_changed`, `on_session_setup`,
//!   `on_session_stop`), since `chromium-base` has no thread name manager
//!   and no session observer. The `ThreadNameObserver` and
//!   `ScreenTrackRegistry` singletons are fields of `PerfettoTracing`, and
//!   their locks are not needed because `PerfettoTracing` has `&mut self`.
//!   `NextPerfettoFrameTraceId` keeps its counter in `PerfettoTracing`, not in
//!   a process global. `InitPerfettoTracing` leaves the SDK's platform setup
//!   to `TraceSink::initialize`. `SetProcessTrackDescriptor` sends no command
//!   line. The `kRemoting*` constants are `&str`, not `char[]`.
//! - The `oauth_client` and `session_authz_service_client` callbacks are
//!   boxed `FnOnce`. `SessionAuthzServiceClientFactory` is not reference
//!   counted; the caller shares it.

pub mod client_status_observer;
pub mod descriptors;
pub mod email_utils;
pub mod ftl_support_host_device_id_provider;
pub mod h26x_annex_b_bitstream_builder;
pub mod oauth_client;
pub mod perfetto_trace_config;
pub mod perfetto_tracing;
pub mod running_samples;
pub mod session_authz_service;
pub mod session_authz_service_client;
pub mod session_authz_service_client_factory;
pub mod symphonia_source_bridge;
pub mod util;
