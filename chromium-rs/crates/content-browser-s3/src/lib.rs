// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `content/browser` directory (slice
//! `content-browser-s3`).
//!
//! ## State
//!
//! This crate has not been accepted, because most of its larger files are not
//! ported.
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
//!
//! ## Not ported
//!
//! The files below are not ported yet. Their rows in `PORTED.tsv` are marked
//! `missing`.
//!
//! - `content/browser/scheduler/browser_task_priority.{h,cc}`
//! - `content/browser/service_worker/url_loader_client_checker.{h,cc}`
//! - `content/browser/renderer_host/media/media_stream_track_metrics_host.{h,cc}`
//! - `content/browser/renderer_host/media/video_capture_controller_event_handler.{h,cc}`
//! - `content/browser/preloading/prefetch/prefetch_status.h`
//! - `content/browser/preloading/prefetch/prefetch_streaming_url_loader_common_types.{h,cc}`
//! - `content/browser/indexed_db/file_path_util.{h,cc}`
//! - `content/browser/isolated_origin_util.{h,cc}`
//! - `content/browser/network/http_cache_backend_file_operations_factory.{h,cc}`
//! - `content/browser/handwriting/handwriting_recognizer_impl_cros.{h,cc}`
//! - `content/browser/smart_card/emulation/smart_card_emulation_manager.h`
//!
//! ## Tests not ported
//!
//! `content/browser/indexed_db/file_path_util_unittest.cc` is not ported yet,
//! because its file is not ported yet.
//!
//! ## Differences from the C++
//!
//! - `base::IdType32` is [`content_public_s4::id_type::IdType32`], which has
//!   the accessors that this crate uses.
//! - `base::FilePath` is [`net_base_s6::file_path::FilePath`], which keeps
//!   the bytes of the path.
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

pub mod embedder_isolation_info;
pub mod indexed_db_instance_record;
pub mod render_frame_host_lifecycle_state_impl;
pub mod save_types;
