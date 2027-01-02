// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser` (optimization guide,
//! picture in picture, plugins, preloading, profile resetter, push notification,
//! safe browsing, SSL, sync file system, text selection and TTC).
//!
//! ## State
//!
//! This crate has not been accepted, because a server response that is not
//! valid UTF-8 is reported as malformed by the push notification call, and the
//! tests of two files have been compared by name only.
//!
//! ## Files ported in this crate
//!
//! Each C++ file has its own module, with the name of the file:
//!
//! - `optimization_guide/model_execution/on_device_model_metrics_provider.{h,cc}`
//!   (`on_device_model_metrics_provider.rs`)
//! - `picture_in_picture/auto_picture_in_picture_window_occlusion_helper_web_contents.{h,cc}`
//!   (`auto_picture_in_picture_window_occlusion_helper_web_contents.rs`)
//! - `plugins/plugin_metadata.{h,cc}` (`plugin_metadata.rs`)
//! - `preloading/prerender/search_preload_progress_service.{h,cc}`
//!   (`search_preload_progress_service.rs`)
//! - `profile_resetter/reset_report_uploader.{h,cc}` (`reset_report_uploader.rs`)
//! - `push_notification/prefs/push_notification_prefs.{h,cc}` (`push_notification_prefs.rs`)
//! - `push_notification/server_client/push_notification_desktop_api_call_flow_impl.{h,cc}`
//!   (`push_notification_desktop_api_call_flow_impl.rs`)
//! - `safe_browsing/download_protection/path_sanitizer.{h,cc}` (`path_sanitizer.rs`)
//! - `safe_browsing/incident_reporting/delayed_callback_runner.{h,cc}`
//!   (`delayed_callback_runner.rs`)
//! - `safe_browsing/incident_reporting/incident_report_uploader_impl.{h,cc}`
//!   (`incident_report_uploader_impl.rs`)
//! - `ssl/daily_navigation_counter.{h,cc}` (`daily_navigation_counter.rs`)
//! - `ssl/ssl_config_overlay.{h,cc}` (`ssl_config_overlay.rs`)
//! - `sync_file_system/local/syncable_file_operation_runner.{h,cc}`
//!   (`syncable_file_operation_runner.rs`)
//! - `text_selection/browser/text_selection_service.{h,cc}` (`text_selection_service.rs`)
//! - `ttc/app/user_audio_end_signaller.{h,cc}` (`user_audio_end_signaller.rs`)
//! - `ttc/core/apc_node_resolver.{h,cc}` (`apc_node_resolver.rs`)
//! - `ttc/core/async_output_volume_monitor.{h,cc}` (`async_output_volume_monitor.rs`)
//! - `ttc/core/click_link_policy.{h,cc}` (`click_link_policy.rs`)
//! - `ttc/core/prefs.{h,cc}` (`ttc_prefs.rs`)
//!
//! ## Not ported
//!
//! No file of the slice is missing. The keyed-service factory
//! `text_selection/browser/text_selection_service_factory.cc` is not in the slice and is
//! not in any crate, so `TextSelectionServiceFactory` is not ported.
//!
//! ## Tests not ported
//!
//! The unit tests of the files above are ported with the same inputs and expected
//! values, except these:
//!
//! - `text_selection_service_unittest.cc`: 2 of 4 tests. `FactoryReturnsIsolatedServicesForRegularAndIncognitoProfiles`
//!   and `FactoryWiresDefaultClassifierAndConvertForMeActionProvider` call
//!   `TextSelectionServiceFactory`, which is not ported (see above), and need a profile.
//! - `syncable_file_operation_runner_unittest.cc`: `DISABLED_WriteToParentAndChild`
//!   is not ported. Its name has `DISABLED_`, so gtest does not run it on Linux.
//! - `search_preload_progress_service_unittest.cc`: the `WaitForNotification()` helper of
//!   `search_preload_progress_test_utils.h` is not ported. It is not in the slice, and none
//!   of the five tests calls it.
//!
//! ## Differences from the C++
//!
//! - `ResetReportUploader`: the `ChromeResetReport` proto (`profile_reset_report.proto`) is
//!   not generated into `chromium-proto`, so it is the trait `ChromeResetReport` with
//!   `serialize_to_string`. Its test uses a loader factory that never answers, because the
//!   test only checks that the request starts.
//! - `OnDeviceModelMetricsProvider`: the `USE_ON_DEVICE_MODEL_SERVICE` build flag
//!   is the constructor argument `use_on_device_model_service`. The UMA calls
//!   record to the `Histograms` given to the constructor.
//! - `OnDeviceModelMetricsProvider` tests: `PrefRegistrySimple` keeps its registry
//!   private, so the test registers the prefs that the provider reads, with the
//!   same names and defaults.
//! - `IncidentReportUploaderImpl::UploadReport` returns the concrete uploader. The
//!   API key cache, histograms, task queue and clock are parameters.
//!   `DownloadToStringOfUnboundedSizeUntilCrashAndDie` is the method
//!   `download_to_string_of_unbounded_size` of `SimpleURLLoader`, which has no size limit.
//! - `PushNotificationDesktopApiCallFlowImpl`: `ResultCallback` of `chrome_browser_s26`
//!   takes `&str`. A response body that is not valid UTF-8 is reported as
//!   `ResponseMalformed`, while the C++ passes the bytes on.
//! - `SSLConfigOverlay::update` does nothing while no global config is known. The C++
//!   passes a null config to the override callback.
//! - `SSLConfigOverlay` test `disconnect_remote` asserts that the `RemoteSet` holds no
//!   remote once its pipe is closed. The C++ checks `is_connected()` on each remote left.
//! - `SearchPreloadProgressService`: the methods that read a feature take the
//!   `FeatureList` as a parameter, and the clock is a parameter of `new`, which
//!   returns an `Rc`.
//! - `AutoPictureInPictureWindowOcclusionHelperWebContents`: the
//!   `WebContentsObserver` registration is left to the caller, which calls
//!   `on_visibility_changed`. The `GetVisibility()` call is the trait
//!   `VisibleWebContents`. The `.cc` file has no preprocessor guard. Its build condition
//!   is in a `BUILD.gn` file that is not in the source tree, so the port is not limited
//!   to a platform.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod apc_node_resolver;
pub mod async_output_volume_monitor;
pub mod auto_picture_in_picture_window_occlusion_helper_web_contents;
pub mod click_link_policy;
pub mod daily_navigation_counter;
pub mod delayed_callback_runner;
pub mod incident_report_uploader_impl;
pub mod on_device_model_metrics_provider;
pub mod path_sanitizer;
pub mod plugin_metadata;
pub mod push_notification_desktop_api_call_flow_impl;
pub mod push_notification_prefs;
pub mod reset_report_uploader;
pub mod search_preload_progress_service;
pub mod ssl_config_overlay;
pub mod syncable_file_operation_runner;
pub mod text_selection_service;
pub mod ttc_prefs;
pub mod user_audio_end_signaller;
