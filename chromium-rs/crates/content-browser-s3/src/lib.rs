// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `content/browser` directory (slice
//! `content-browser-s3`).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `content/browser/download/save_types.{h,cc}` as [`save_types`]
//! - `content/browser/embedder_isolation_info.{h,cc}` as
//!   [`embedder_isolation_info`], with its unit test
//!   `embedder_isolation_info_unittest.cc`
//! - `content/browser/renderer_host/render_frame_host_lifecycle_state_impl.{h,cc}`
//!   as [`render_frame_host_lifecycle_state_impl`]
//! - `content/browser/indexed_db/instance/record.{h,cc}` as
//!   [`indexed_db_instance_record`]
//! - `content/browser/scheduler/browser_task_priority.{h,cc}` as
//!   [`browser_task_priority`]
//! - `content/browser/service_worker/url_loader_client_checker.{h,cc}` as
//!   [`url_loader_client_checker`]
//! - `content/browser/renderer_host/media/media_stream_track_metrics_host.{h,cc}`
//!   as [`media_stream_track_metrics_host`]
//! - `content/browser/renderer_host/media/video_capture_controller_event_handler.{h,cc}`
//!   as [`video_capture_controller_event_handler`]
//! - `content/browser/preloading/prefetch/prefetch_status.h` as
//!   [`prefetch_status`]
//! - `content/browser/preloading/prefetch/prefetch_streaming_url_loader_common_types.{h,cc}`
//!   as [`prefetch_streaming_url_loader_common_types`]
//! - `content/browser/indexed_db/file_path_util.{h,cc}` as
//!   [`file_path_util`], with its unit test `file_path_util_unittest.cc`
//! - `content/browser/isolated_origin_util.{h,cc}` as
//!   [`isolated_origin_util`]
//! - `content/browser/network/http_cache_backend_file_operations_factory.{h,cc}`
//!   as [`http_cache_backend_file_operations_factory`]
//! - `content/browser/handwriting/handwriting_recognizer_impl_cros.{h,cc}` as
//!   [`handwriting_recognizer_impl_cros`]
//! - `content/browser/smart_card/emulation/smart_card_emulation_manager.h` as
//!   [`smart_card_emulation_manager`]
//!
//! ## Not ported
//!
//! Every file of the slice is ported. The rows of `PORTED.tsv` are filled in.
//!
//! ## Tests not ported
//!
//! None. The tests of the C++ files are in the modules above, and the tests
//! of the `.cc` files that are not unit tests of a ported file are not in
//! the source tree.
//!
//! ## Differences from the C++
//!
//! - `base::IdType32` is [`content_public_s4::id_type::IdType32`], which has
//!   the accessors that this crate uses.
//! - `base::FilePath` is [`net_base_s6::file_path::FilePath`], which keeps
//!   the bytes of the path. The path operations that the C++ code uses are
//!   the [`file_path_util::PathExt`] trait, and the checks of
//!   `IsParent` and `ReferencesParent` are in
//!   [`http_cache_backend_file_operations_factory`].
//! - `SaveFileCreateInfo::content_disposition` is kept as bytes, because it
//!   is a header value. `SaveFileCreateInfo::quarantine_callback` is a boxed
//!   `FnOnce`, and the copy leaves it empty, as the C++ copy constructor does.
//! - The two constructors of `SaveFileCreateInfo` have the names `new` and
//!   `new_from_net`. The `SaveFileSource` values are `Unknown`, `FromNet` and
//!   `FromDom`, with the C++ numbers.
//! - `EmbedderIsolationInfo` keeps one `i64` for the unique instance id and
//!   the privileged feature id, as the C++ does. Its constructors are
//!   `create_none`, `create_for_pdf`, `create_for_unique_instance` and
//!   `create_for_privileged`. Negative ids are refused with a panic, as the
//!   `CHECK_GE` does.
//! - `RenderFrameHostLifecycleStateImplToString` is
//!   [`render_frame_host_lifecycle_state_impl::RenderFrameHostLifecycleStateImpl::as_str`],
//!   and `operator<<` is the `Display` implementation.
//! - `indexed_db::Record` is a trait. The `value()` accessor of the key-only
//!   records panics, where the C++ `NOTREACHED()` ends the process.
//! - The `blink::mojom::MediaStreamTrackMetricsHost` interface, the
//!   `handwriting::mojom` types and the `device::mojom` smart card types are
//!   not in `chromium-mojom`, so they are defined in the modules that use
//!   them, as `blink_mojom`, `handwriting_mojom` and `device_mojom`.
//! - `UMA_HISTOGRAM_TIMES_16H` keeps the sample in milliseconds and not the
//!   bucket limits. `base::ThreadPool` is [`http_cache_backend_file_operations_factory::HttpCacheBackendEnv`]:
//!   the background and reply sequences, the mojo handle of an opened file and
//!   `ReportBadMessage` are supplied by the caller.
//! - `GetMaximumPathComponentLength` is the [`file_path_util::PathComponentLimit`]
//!   trait, and `base::FileEnumerator` is [`file_path_util::DirectoryLister`].
//!   The standard library has no query for the length limit, so
//!   [`file_path_util::StdFileSystem`] answers -1. The unknown limit is then
//!   passed to [`file_path_util::is_path_too_long`]: 255 for Linux
//!   ([`file_path_util::LINUX_UNKNOWN_PATH_COMPONENT_LIMIT`]) and 143 for
//!   ChromeOS ([`file_path_util::CHROMEOS_UNKNOWN_PATH_COMPONENT_LIMIT`]), as
//!   the `BUILDFLAG(IS_CHROMEOS)` branch of the C++ code does.
//! - The `base::File` of the mojom `OpenFile` reply is a mojo handle. The
//!   factory gives the opened `std::fs::File` to `HttpCacheBackendEnv::publish_file`,
//!   which returns the handle. A failed open replies with no file, as the
//!   mojom type `File?` allows.
//! - The mojom `FilePath` is a UTF-8 string. A file name that is not UTF-8 is
//!   sent in `FileEnumerationEntry::path` with U+FFFD replacement characters,
//!   because the generated type keeps text. The C++ sends the bytes.
//! - `base::GetFileInfo` uses `stat`, so `FileInfo::is_symbolic_link` is never
//!   set, and `creation_time` is the status change time, as on Linux in the
//!   C++ code.
//! - `components/base32/base32.cc` is in the source tree, but the Rust encoder
//!   `base32.rs` that it names is not. The functions of `file_path_util` take
//!   that encoder as the `Base32Rs` trait. Its tests use an RFC 4648 base32
//!   encoder of their own, and check the expected file names of the C++ test.

pub mod browser_task_priority;
pub mod embedder_isolation_info;
pub mod file_path_util;
pub mod handwriting_recognizer_impl_cros;
pub mod http_cache_backend_file_operations_factory;
pub mod indexed_db_instance_record;
pub mod isolated_origin_util;
pub mod media_stream_track_metrics_host;
pub mod prefetch_status;
pub mod prefetch_streaming_url_loader_common_types;
pub mod render_frame_host_lifecycle_state_impl;
pub mod save_types;
pub mod smart_card_emulation_manager;
pub mod url_loader_client_checker;
pub mod video_capture_controller_event_handler;
