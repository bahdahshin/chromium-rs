// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `chrome/browser` (slice chrome-browser-s14).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `chrome/browser/bad_message.{h,cc}`: [`bad_message`].
//! - `chrome/browser/defaults.{h,cc}`: [`defaults`].
//! - `chrome/browser/ash/policy/status_collector/activity_storage.{h,cc}`:
//!   [`activity_storage`].
//! - `chrome/browser/ash/power/auto_screen_brightness/monotone_cubic_spline.{h,cc}`:
//!   [`monotone_cubic_spline`].
//! - `chrome/browser/ash/power/ml/smart_dim/smart_dim_worker.{h,cc}`:
//!   [`smart_dim_worker`].
//! - `chrome/browser/ash/power/ml/user_activity_ukm_logger_helpers.{h,cc}`:
//!   [`user_activity_ukm_logger_helpers`], with the event model of
//!   [`user_activity_event`].
//! - `chrome/browser/ash/secure_channel/nearby_connection_broker.{h,cc}`:
//!   [`nearby_connection_broker`].
//! - `chrome/browser/ash/smb_client/smb_file_system_id.{h,cc}`: [`smb_file_system_id`].
//! - `chrome/browser/ash/video_conference/video_conference_manager_client_common.{h,cc}`:
//!   [`video_conference_manager_client_common`].
//! - `chrome/browser/chromeos/extensions/login_screen/login/errors.{h,cc}`:
//!   [`login_api_errors`].
//! - `chrome/browser/context_hub/memory_bank/memory_bank_entry.{h,cc}`:
//!   [`memory_bank_entry`].
//! - `chrome/browser/context_hub/record_replay/recording_artifacts.{h,cc}`:
//!   [`recording_artifacts`].
//! - `chrome/browser/context_hub/topics/topic_feedback_conversions.{h,cc}`:
//!   [`topic_feedback_conversions`], with the mojom types of [`context_hub_mojom`].
//! - `chrome/browser/contextual_tasks/contextual_tasks_panel_host.h`:
//!   [`contextual_tasks_panel_host`]. `Create` is [`contextual_tasks_panel_host::create`],
//!   without the Android branch.
//! - `chrome/browser/contextual_tasks/site_exclusion_detail.{h,cc}`:
//!   [`site_exclusion_detail`].
//!
//! ## Not ported
//!
//! - `chrome/browser/contextual_tasks/contextual_tasks_panel_host.h`:
//!   the Android branch of `ContextualTasksPanelHost::Create`, which is not
//!   Linux or ChromeOS code. The desktop branch makes
//!   `ContextualTasksPanelHostDesktop`, which is in another slice, so it is
//!   supplied by a [`contextual_tasks_panel_host::ContextualTasksPanelHostFactory`].
//!
//! The ML service connections of `smart_dim_worker` are generic over the
//! preprocessor config, because the proto `assist_ranker::ExamplePreprocessorConfig`
//! is in no crate. The proto fields of `user_activity_event` that the bucketizer
//! does not read are not modelled.
//!
//! ## Tests not ported
//!
//! No C++ unit test of the files above is left out. The `.cc` test files are
//! ported, with the same inputs and expected values:
//! `activity_storage_unittest.cc`, `user_activity_ukm_logger_helpers_unittest.cc`,
//! `recording_artifacts_unittest.cc`, `topic_feedback_conversions_unittest.cc`,
//! `monotone_cubic_spline_unittest.cc` and `smb_file_system_id_test.cc`.
//! `bad_message`, `defaults`, `video_conference_manager_client_common`,
//! `smart_dim_worker`, `nearby_connection_broker`, `errors`, `memory_bank_entry`,
//! and `site_exclusion_detail` have no C++ unit test file in this slice.
//!
//! ## Differences from the C++
//!
//! - `activity_storage`: the pref service is the `components-prefs-s2` one.
//!   The local time zone is the [`activity_storage::LocalTimeZone`] trait, which
//!   the tests implement with a fixed offset. `LOG` and `VLOG` are not ported.
//!   The activity ids and the pref keys are byte strings, and the key is encoded
//!   as `start:id`.
//! - `monotone_cubic_spline`: the `Monotonicity` test uses a fixed linear
//!   congruential generator instead of `std::default_random_engine`, so the
//!   random numbers differ. It checks the same property.
//! - `monotone_cubic_spline`: `ToString` is the `Display` implementation. Numbers
//!   use Rust's shortest round-trip form, which is not always the text of
//!   `base::NumberToString`. Number parsing uses `f64::from_str`.
//! - `monotone_cubic_spline`: the `CHECK`s of the C++ are `assert!`s. They panic.
//! - `smb_file_system_id`: ids, share paths and user names are byte strings
//!   (`Vec<u8>` and `&[u8]`), not UTF-8 text. The share path is its encoded OS
//!   bytes. The random part of an id is taken from a [`chromium_base::token::Random`]
//!   source: 8 bytes from `next_u64`, in hex.
//! - `bad_message`: the histogram sink is a parameter, because the C++ records on a
//!   global. `LOG` and the trace event are not ported.
//! - `defaults`: the platforms are two constants, [`defaults::CHROMEOS`] and
//!   [`defaults::LINUX`]. The `bookmarks_enabled` global is per thread.
//! - `video_conference_manager_client_common`: the ids are compared as bytes.
//! - `smart_dim_worker`: the C++ class is abstract. Its members are
//!   `SmartDimWorkerBase` and its two virtual getters are the
//!   [`smart_dim_worker::SmartDimWorker`] trait. `GetExecutor` returns `None`
//!   when the executor has been reset, where C++ returns an unbound `Remote`.
//!   `DVLOG` is not ported.
//! - `nearby_connection_broker`: the receivers forward calls through a `Weak`
//!   handle to the object that derives from the broker, so the pipes do not keep it
//!   alive. The pure virtual and the overridden methods of the C++
//!   derived class are the [`nearby_connection_broker::NearbyConnectionBrokerImpl`]
//!   trait. A Mojo end that has been closed drops the notification.
//! - `recording_artifacts`: the URL is sanitized with the `url_parse_s1` parser,
//!   the text is a byte slice and is decoded with lossy UTF-8. The field `type` is
//!   `r#type`.
//! - `topic_feedback_conversions`: the dictionaries are [`chromium_base::value`]
//!   values. The mojom types are in [`context_hub_mojom`].
//! - `memory_bank_entry`: the default constructor is `Default`, and the copy and
//!   move operations are the Rust ones.
//! - `contextual_tasks_panel_host`: observers are `Rc`s, not `base::CheckedObserver`.
//!   Text is a `u16` slice.
//! - `site_exclusion_detail`: the histograms are written to a
//!   [`chromium_base::metrics::Histograms`] value that the caller passes in.
//!   `UmaHistogramTimes` records milliseconds.
//! - `login_api_errors`: the `extern const char[]` strings are `&str` constants.
//!
//! Comments and documentation in this crate describe only what the Rust does.

pub mod activity_storage;
pub mod bad_message;
pub mod context_hub_mojom;
pub mod contextual_tasks_panel_host;
pub mod defaults;
pub mod login_api_errors;
pub mod memory_bank_entry;
pub mod monotone_cubic_spline;
pub mod nearby_connection_broker;
pub mod recording_artifacts;
pub mod site_exclusion_detail;
pub mod smart_dim_worker;
pub mod smb_file_system_id;
pub mod topic_feedback_conversions;
pub mod user_activity_event;
pub mod user_activity_ukm_logger_helpers;
pub mod video_conference_manager_client_common;
