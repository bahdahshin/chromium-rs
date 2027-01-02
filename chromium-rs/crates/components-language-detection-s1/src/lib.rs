// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of one slice of Chromium's C++ code:
//!
//! - `components/language_detection/core/chinese_script_classifier.{h,cc}`,
//!   in [`chinese_script_classifier`], with its codepoint tables in
//!   [`chinese_script_classifier_tables`].
//! - `components/no_state_prefetch/common/no_state_prefetch_final_status.{h,cc}`,
//!   in [`no_state_prefetch_final_status`].
//! - `components/private_ai/features.{h,cc}`, in [`private_ai_features`].
//! - `components/app_launch_prefetch/app_launch_prefetch.{h,cc}`, in
//!   [`app_launch_prefetch`].
//! - `components/upload_list/upload_list.{h,cc}`, in [`upload_list`].
//! - `components/history_clusters/core/features.{h,cc}`, in
//!   [`history_clusters_features`].
//! - `components/history_clusters/core/config.{h,cc}`, in [`config`].
//! - `components/component_updater/ash/component_manager_ash.{h,cc}`, in
//!   [`component_manager_ash`].
//! - `components/component_updater/component_updater_paths.{h,cc}`, in
//!   [`component_updater_paths`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every function and type of these files is ported.
//!
//! No code of these files is limited to another system, except
//! `app_launch_prefetch.cc`, which is for Windows only. It is ported as it is,
//! with the Windows version passed in as a parameter.
//!
//! ## Tests not ported
//!
//! All four tests of `chinese_script_classifier_test.cc` are ported, with the
//! same inputs and expected values. No other C++ test is in these files.
//!
//! ## Differences from the C++
//!
//! - `chinese_script_classifier`: the two `icu::UnicodeSet`s are sorted tables
//!   of the same codepoints, which are read from the C++ pattern strings. The
//!   `LanguageTag` is replaced by a small tag type that keeps the text of the
//!   tag. Input that is not UTF-8 is read as U+FFFD, as ICU reads it.
//! - `no_state_prefetch_final_status`: `FinalStatus` is a Rust enum with
//!   `repr(i32)`. Its obsolete values are kept with their names, as in the C++.
//! - `private_ai_features`: the features and parameters are `static`s. The
//!   values are read from a [`chromium_base::feature::FeatureList`] that is
//!   passed in. The C++ reads the global feature list.
//! - `app_launch_prefetch`: the Windows version check is the `win11_or_later`
//!   argument. The switches are `&str`. The C++ `NOTREACHED()` for the browser
//!   process is a panic.
//! - `upload_list`: the three virtual methods of `UploadList` are the trait
//!   [`upload_list::UploadListSource`]. They run on a new thread, as the C++ runs
//!   them on the thread pool, and the replies are posted to a
//!   [`chromium_base::task::RemotePoster`]. `get_uploads` returns shared
//!   pointers to the stored uploads instead of raw pointers. The
//!   `SEQUENCE_CHECKER` checks are not ported.
//! - `history_clusters::config`: the C++ global `Config` is a per-thread slot,
//!   and [`config::get_config`] takes the feature list and command line that
//!   are read on the first call on the thread. `Config::new` gives the C++
//!   `Config()` constructor.
//! - `component_manager_ash`: `ComponentManagerAsh` is a trait that the
//!   installer implements, with `Send + Sync`. Versions are
//!   `components_update_client_s1::version::Version`, and paths are
//!   `std::path::PathBuf`.
//! - `component_updater_paths`: the root keys are not globals. The function
//!   [`component_updater_paths::register_path_provider`] returns a
//!   [`component_updater_paths::PathProvider`] that answers the path keys, with
//!   the [`components_metrics_s3::drive_metrics_provider::PathService`] that the
//!   caller gives it. The C++ registration with the global path service is the
//!   caller's job.

pub mod app_launch_prefetch;
pub mod chinese_script_classifier;
pub mod chinese_script_classifier_tables;
pub mod component_manager_ash;
pub mod component_updater_paths;
pub mod config;
pub mod history_clusters_features;
pub mod no_state_prefetch_final_status;
pub mod private_ai_features;
pub mod upload_list;
