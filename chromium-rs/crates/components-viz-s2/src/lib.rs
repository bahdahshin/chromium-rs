//! Rust port of files from Chromium's `components/viz`, `components/actor`,
//! `components/wifi`, `components/sqlite_encrypted_vfs`, `components/translate`,
//! `components/download`, `components/pdf` and `components/proxy_config`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! The modules are complete apart from the functions listed under "Not ported".
//!
//! - `components/viz/common/frame_sinks/begin_frame_args.{h,cc}`: [`begin_frame_args`].
//! - `components/viz/common/surfaces/frame_sink_id.{h,cc}`: [`frame_sink_id`].
//! - `components/viz/common/surfaces/local_surface_id.{h,cc}`: [`local_surface_id`].
//! - `components/viz/common/resources/resource_id.{h,cc}`: [`resource_id`].
//! - `components/viz/common/quads/frame_interval_inputs.{h,cc}`: [`frame_interval_inputs`].
//! - `components/viz/common/traced_value.{h,cc}`: [`traced_value`].
//! - `components/viz/service/gl/gpu_log_message_manager.{h,cc}`: [`gpu_log_message_manager`].
//! - `components/actor/core/tool_declaration.{h,cc}`: [`tool_declaration`].
//! - `components/wifi/wifi_service.{h,cc}`: [`wifi_service`].
//! - `components/sqlite_encrypted_vfs/sqlite_encrypted_vfs_metrics.{h,cc}`: [`sqlite_encrypted_vfs_metrics`].
//! - `components/translate/core/browser/translate_driver.{h,cc}`: [`translate_driver`].
//! - `components/download/public/common/download_danger_type.{h,cc}`: [`download_danger_type`].
//! - `components/pdf/renderer/pdf_accessibility_metrics.h`: [`pdf_accessibility_metrics`].
//! - `components/proxy_config/proxy_prefs.{h,cc}`: [`proxy_prefs`].
//!
//! ## Not ported
//!
//! - `wifi::WiFiService::Create`: it is defined in the platform code, which is
//!   not in this slice. The interface [`wifi_service::WiFiService`] is ported.
//!
//! The logging system is not in any crate, so it is the trait
//! [`gpu_log_message_manager::LogMessageHandlerSetter`]. The install functions
//! of `GpuLogMessageManager` take it as a parameter, and the handler functions
//! take no file name and no line, since neither handler uses them.
//!
//! Tracing output goes through traits, because the Perfetto protocol buffers
//! are in no crate. The trace writer implements them:
//! [`begin_frame_args::BeginFrameArgsV2Writer`],
//! [`begin_frame_args::EventContextInterner`],
//! [`begin_frame_args::FrameTimelineWriter`],
//! [`frame_sink_id::FrameSinkIdTraceWriter`],
//! [`local_surface_id::LocalSurfaceIdTraceWriter`] and
//! [`local_surface_id::ChromeUnguessableTokenTraceWriter`].
//! `BeginFrameArgs::as_value` returns the dictionary that the C++ `AsValue`
//! wraps.
//!
//! `CADisplayLinkParams` is only built for macOS, so it is not ported.
//!
//! The `optimization_guide::proto::ToolDeclaration` message is in no crate, so
//! [`tool_declaration::ToolDeclarationProto`] holds the fields that `ToProto`
//! sets.
//!
//! ## Tests not ported
//!
//! - `components/viz/common/frame_sinks/begin_frame_args_unittest.cc`, test
//!   `Helpers`: ported in the `begin_frame_args` module. The `operator==`,
//!   `operator<<` and `PrintTo` of `components/viz/test/begin_frame_args_test.cc`
//!   are written as test helpers there (`args_equal` and `print_to`). The
//!   `EXPECT_NONFATAL_FAILURE` checks are ported as checks that the two values
//!   are not equal.
//! - `begin_frame_args_unittest.cc`, tests `Create`, `Location` and
//!   `InvalidUnthrottledInterval` are ported. The last one is a `DCHECK` test,
//!   so it runs in debug builds only.
//! - `components/viz/common/surfaces/local_surface_id_unittest.cc`, tests
//!   `VerifyToString` and `NewerThan` are ported. `VerifyToString` calls the
//!   verbose and brief forms directly, since the Rust code has no global log
//!   level.
//! - `components/actor/core/tool_declaration_unittest.cc`: all five tests
//!   (`ClonePreservesFields`, `ToProtoSerializesParametersJsonSchema`,
//!   `ToProtoPopulatesResolvedArguments`, `ToProtoOmitsParametersJsonSchema...`
//!   and `ToProtoOmitsParametersJsonSchemaForEmptyObjectSchema`) are ported. The
//!   `static_assert` that `ToolDeclaration` is not constructible from two
//!   strings is a compile-time check. The Rust `new` takes four arguments, so
//!   the same call does not compile.
//! - `components/proxy_config/proxy_prefs_unittest.cc`: `StringToProxyMode`
//!   and `IntToProxyMode` are ported.
//!
//! ## Tests of the other files
//!
//! The other files have no unit tests in the slice list. `frame_sink_id`,
//! `resource_id`, `frame_interval_inputs`, `wifi_service`, `translate_driver`,
//! `traced_value`, `gpu_log_message_manager`, `sqlite_encrypted_vfs_metrics`,
//! `download_danger_type` and `pdf_accessibility_metrics` have tests written
//! from the C++ code.
//!
//! ## Differences from the C++
//!
//! - `base::trace_event::TracedValue` is not available. `AsValueInto` writes
//!   into a `chromium_base::value::Dict`. A `Dict` is a sorted map, so the keys
//!   of `ToString` output come out sorted, not in insertion order.
//!   `traced_value` writes `AppendIDRef` into a list and the other functions
//!   into a dictionary, where the C++ writes to the current trace context.
//! - `BeginFrameArgs::created_from` is kept in every build as a string. Debug
//!   builds in C++ keep a `base::Location`.
//! - `LocalSurfaceId` stores an empty `UnguessableToken` as `None`, because
//!   `UnguessableToken` cannot be zero. `ToString` takes the verbosity as an
//!   argument, and `Display` gives the brief form (`VLOG_IS_ON(1)` is false).
//! - `base::PersistentHash` is `SuperFastHash`. It is written out in
//!   `local_surface_id`, since `chromium-base` does not have it.
//! - `PossibleDeadlines::get_os_preferred_deadline` returns `None` for an empty
//!   list, and `get_deadline_by_index` returns `None` for an index past the end.
//! - `ResourceIdHasher` returns the id as `usize`. `std::hash<uint32_t>` is the
//!   identity in libstdc++.
//! - `BeginFrameArgs` debug-only `DCHECK`s are `debug_assert!`s.
//! - The `UmaHistogram*` calls of `sqlite_encrypted_vfs_metrics` record into a
//!   `chromium_base::metrics::Histograms` that the caller passes in. The time
//!   is recorded in milliseconds.
//! - `translate::TranslateDriver` is a trait with a `TranslateDriverBase` that
//!   holds the observers. The C++ destructor passes the driver to
//!   `OnTranslateDriverDestroyed`. The Rust `Drop` of the base cannot pass a
//!   trait object of the driver, so the observer method takes no argument.
//!   `translate::LanguageDetectionDetails` is the type parameter `D`.
//! - `DownloadDangerType::Max` exists, as `DOWNLOAD_DANGER_TYPE_MAX`. Its
//!   `GetDownloadDangerTypeString` panics, as the C++ `NOTREACHED()` does.
//! - `GpuLogMessageManager` keeps its singleton in a `OnceLock`. A thread that
//!   is not the IO thread posts the route and bind work to the IO thread.
//!   `terminate_process` calls `std::process::exit`, and then parks the thread
//!   instead of waiting on an event. A message that the `GpuLogging` interface
//!   logs while it is sending is queued, and sent once that send returns. The
//!   C++ sends it at once, inside the send.
//! - The `pre_initialize_log_handler` and `post_initialize_log_handler`
//!   functions split the message at its header length. A length past the end
//!   of the message gives the whole message as the header and an empty body.
//! - `proxy_prefs` uses `Option` where the C++ `IntToProxyMode` and
//!   `StringToProxyMode` return a bool and write an out parameter.

pub mod begin_frame_args;
pub mod download_danger_type;
pub mod frame_interval_inputs;
pub mod frame_sink_id;
pub mod gpu_log_message_manager;
pub mod local_surface_id;
pub mod pdf_accessibility_metrics;
pub mod proxy_prefs;
pub mod resource_id;
pub mod sqlite_encrypted_vfs_metrics;
pub mod tool_declaration;
pub mod traced_value;
pub mod translate_driver;
pub mod wifi_service;
