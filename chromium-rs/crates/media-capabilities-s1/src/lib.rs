// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `media/capabilities`, `media/mojo` and
//! `google_apis` (the Drive and Tasks URL generators, the Gaia ID token
//! decoder and OAuth2 API call flow, the default API keys, the webrtc video
//! stats database, and the Mojo traits of the native pixmap handle).
//!
//! C++ files covered:
//!
//! - `google_apis/tasks/tasks_api_task_status.h` and `.cc` as
//!   [`tasks_api_task_status`]
//! - `google_apis/tasks/tasks_api_url_generator_utils.h` and `.cc` as
//!   [`tasks_api_url_generator_utils`]
//! - `google_apis/drive/drive_api_url_generator.h` and `.cc` as
//!   [`drive_api_url_generator`]
//! - `google_apis/gaia/oauth2_id_token_decoder.h` and `.cc` as
//!   [`oauth2_id_token_decoder`]
//! - `google_apis/gaia/oauth2_api_call_flow.h` and `.cc` as
//!   [`oauth2_api_call_flow`]
//! - `google_apis/default_api_keys.h` as [`default_api_keys`]
//! - `media/mojo/mojom/speech_recognition_recognition_context.h` and `.cc` as
//!   [`speech_recognition_recognition_context`]
//! - `media/mojo/mojom/cdm_context_for_oopvd_types_mojom_traits.h` as
//!   [`cdm_context_for_oopvd_types_mojom_traits`]
//! - `media/mojo/services/mojo_cdm_promise.h` and `.cc` as
//!   [`mojo_cdm_promise`]
//! - `media/mojo/mojom/stable/native_pixmap_handle_mojom_traits.h` and `.cc` as
//!   [`native_pixmap_handle_mojom_traits`]
//! - `media/capabilities/webrtc_video_stats_db.h` and `.cc` as
//!   [`webrtc_video_stats_db`]
//! - `media/capabilities/webrtc_video_stats_db_impl.h` and `.cc` as
//!   [`webrtc_video_stats_db_impl`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Tests not ported
//!
//! None of the C++ unit tests is left out. The four tests of
//! `media/mojo/mojom/stable/native_pixmap_handle_mojom_traits_unittest.cc`
//! (`ValidNativePixmapPlane`, `NativePixmapPlaneWithInvalidFd`,
//! `ValidNativePixmapHandle`, `NativePixmapHandleWithInvalidFd`) are ported in
//! `native_pixmap_handle_mojom_traits`. Their Mojo message round trip
//! (`SerializeAsMessage`, `DeserializeFromMessage`) is not in `chromium-mojom`,
//! so the tests use a fake data view for each plane and for the handle. The
//! file descriptors are compared by device and inode (`fstat`), not with
//! `kcmp`, and the `CHECK` of a missing descriptor is a panic of the
//! serialization.
//!
//! ## Differences from the C++
//!
//! - `google_apis/drive/drive_api_url_generator.cc`: the `base_download_url_`
//!   member of the C++ class is never set or read, so it is not kept. The
//!   test `AddStandardScheme("chrome-extension")` is not needed, since no test
//!   URL uses that scheme.
//! - `google_apis/tasks/tasks_api_url_generator_utils.cc` gets the Tasks API
//!   origin from the Gaia URLs, built with the [`url_deps::UrlDeps`]
//!   environment. It has no command line switches, no Gaia config file, and
//!   empty OAuth2 client keys. The C++ reads these from the command line and
//!   from the build (`default_api_keys.h`), which are not in this crate.
//! - `google_apis/default_api_keys.h`: only the declarations are ported. The
//!   values come from the build (`default_api_keys-inc.cc`), which is not in
//!   this crate. The Android-only key is not declared. The fields under a
//!   `BUILDFLAG` are `Option`s.
//! - `google_apis/gaia/oauth2_api_call_flow.cc`: the virtual methods of the
//!   C++ class are the methods of [`oauth2_api_call_flow::OAuth2ApiCallDelegate`],
//!   and the `network::SimpleURLLoader` calls are the trait
//!   [`oauth2_api_call_flow::OAuth2SimpleUrlLoader`]. The C++
//!   `scoped_refptr` to the shared factory is an `Rc`.
//! - `base::ReplaceStringPlaceholders` with `$1` and `$2` is a `format!` with
//!   the same values, since each value is put in once.
//! - The field trial parameters of `webrtc_video_stats_db.cc` are read from a
//!   `FeatureList` that the caller passes to
//!   [`webrtc_video_stats_db::get_max_entries_per_config`] and
//!   [`webrtc_video_stats_db::get_max_time_to_keep_stats`]; the C++ reads the
//!   process-wide field trials.
//! - `webrtc_video_stats_db.cc` keeps the misspelt field trial parameter name
//!   `db_max_entries_per_cpnfig`, since it is the name of the parameter.
//! - `webrtc_video_stats_db_impl.cc`: `create` takes the `FeatureList` and the
//!   task queue, since the C++ reads the process-wide field trials and the
//!   task runner. The proto messages `WebrtcVideoStatsProto` and
//!   `WebrtcVideoStatsEntryProto` are hand-written types, since
//!   `chromium-proto` does not have `webrtc_video_stats.proto`; they have no
//!   wire encoding. The UMA histograms of the pending operations are kept per
//!   database. The time is read from a [`chromium_base::time::Clock`] that
//!   [`webrtc_video_stats_db_impl::DefaultClock`] reads from the system clock.
//!   A callback that is run when the database is absent reports `false` or
//!   an empty result, and the queued results of the C++ test helper FakeDB are
//!   not written, since the tests do not use them.
//! - `VideoDescKey::ParsePixelsFromKey` takes the key as bytes, and a key that
//!   is not UTF-8 gives no pixels.
//! - `mojo_cdm_promise.cc`: the three C++ instantiations are the type
//!   parameter of [`mojo_cdm_promise::MojoCdmPromise`]. A promise with no
//!   value uses `()`.
//! - `native_pixmap_handle_mojom_traits.cc`: the `mojo::PlatformHandle` is the
//!   [`std::os::fd::OwnedFd`] itself. A handle that is not a valid file
//!   descriptor is `None`.
//! - The `VLOG` messages of `oauth2_id_token_decoder.cc` are not ported.
//! - `DCHECK`s are `debug_assert!`s. `CHECK`s are `assert!`s with a
//!   `# Panics` note in the function.

pub mod cdm_context_for_oopvd_types_mojom_traits;
pub mod default_api_keys;
pub mod drive_api_url_generator;
pub mod mojo_cdm_promise;
pub mod native_pixmap_handle_mojom_traits;
pub mod oauth2_api_call_flow;
pub mod oauth2_id_token_decoder;
pub mod speech_recognition_recognition_context;
pub mod tasks_api_task_status;
pub mod tasks_api_url_generator_utils;
pub mod url_deps;
pub mod webrtc_video_stats_db;
pub mod webrtc_video_stats_db_impl;
