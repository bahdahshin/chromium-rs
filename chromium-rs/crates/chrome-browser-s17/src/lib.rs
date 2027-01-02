// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chrome/browser` (slice chrome-browser-s17).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `navigation_predictor/search_engine_dictionary_prewarmer.{h,cc}`: `search_engine_dictionary_prewarmer`.
//! - `nearby_sharing/certificates/nearby_share_encrypted_metadata_key.{h,cc}`: `nearby_share_encrypted_metadata_key`.
//! - `nearby_sharing/client/nearby_share_http_notifier.{h,cc}`: `nearby_share_http_notifier`.
//! - `nearby_sharing/contacts/nearby_share_contact_downloader.{h,cc}`: `nearby_share_contact_downloader`.
//! - `nearby_sharing/local_device_data/nearby_share_device_data_updater.{h,cc}`: `nearby_share_device_data_updater`.
//! - `nearby_sharing/transfer_metadata_builder.{h,cc}`: `transfer_metadata_builder`.
//! - `new_tab_page/prefs/ntp_pref_names.h`: `ntp_pref_names`.
//! - `password_manager/password_change/password_change_logging_util.{h,cc}`: `password_change_logging_util`.
//! - `performance_manager/policies/cannot_discard_reason.{h,cc}`: `cannot_discard_reason`.
//! - `performance_manager/public/user_tuning/battery_saver_mode_manager.h`: `battery_saver_mode_manager`.
//! - `performance_manager/public/user_tuning/performance_detection_manager.h`: `performance_detection_manager`.
//! - `picture_in_picture/auto_picture_in_picture_window_occlusion_helper_base.{h,cc}`: `auto_picture_in_picture_window_occlusion_helper_base`.
//! - `platform_experience/delegated_tasks/delegated_task.{h,cc}`: `delegated_task`.
//! - `printing/web_api/web_printing_mojom_traits.{h,cc}`: `web_printing_mojom_traits`.
//! - `profiles/profile_attributes_storage_observer.h`: `profile_attributes_storage_observer`.
//! - `profiles/profile_shortcut_manager.{h,cc}`: `profile_shortcut_manager`.
//! - `resource_coordinator/time.{h,cc}`: `resource_coordinator_time`.
//!
//! ## Not ported
//!
//! - `battery_saver_mode_manager`: the `BatterySaverModeManager` class, its
//!   constants `kLowBatteryThresholdPercent` and `kForceDeviceHasBatterySwitch`,
//!   and the feature `kBatterySaverModeFollowsSystemPowerSaver` are defined in
//!   files outside this slice. Only the interfaces are here.
//! - `performance_detection_manager`: the `PerformanceDetectionManager` class is
//!   defined in files outside this slice. Its enums and observer interfaces are
//!   here.
//! - `auto_picture_in_picture_window_occlusion_helper_base`: the platform
//!   helpers that `CreatePlatformHelper` returns are in the platform files. The
//!   caller passes that function to `create`.
//! - `profile_shortcut_manager`: the Windows and Apple implementations of the
//!   statics are not ported. `Create` takes the Linux constructor as a
//!   parameter: `ProfileShortcutManagerLinux` is defined in
//!   `profile_shortcut_manager_linux.cc`, which is in no slice.
//! - `resource_coordinator_time`: `GetClock` is declared in `time.h`, and
//!   `time.cc` has no definition for it.
//! - `ntp_pref_names`: the Android-only constants (`kContentSuggestionsShown`,
//!   `kNtpCustomizationThemeSnackbarShown`,
//!   `kNtpCustomizationThemeTipBottomSheetShownTimestamp`,
//!   `kNtpMvtAiModeTileIndex`) are compiled only for Android.
//! - `nearby_share_contact_downloader` and `nearby_share_device_data_updater`:
//!   the virtual `OnRun` and `HandleNextRequest` hooks are replaced by the
//!   owner, which starts the request. See below.
//!
//! ## Tests not ported
//!
//! The slice lists no unit test files, so there are no C++ tests to port.
//!
//! ## Differences from the C++
//!
//! - Observers and callbacks are `Rc` and `Weak`. A callback that the object
//!   gives out holds the object weakly, so that no cycle keeps either alive.
//! - `search_engine_dictionary_prewarmer`: the feature parameters are read from
//!   a `FeatureList` that is passed in, not from global state. The Mojo
//!   network context and its handle are traits. The owner calls
//!   `on_handle_disconnected` where the C++ has the disconnect handler. The
//!   timers are tasks of a `TaskQueue`.
//! - `nearby_share_http_notifier`, `nearby_share_contact_downloader` and
//!   `nearby_share_device_data_updater` are generic over the protocol buffer
//!   types, which are not in the tree. The contact downloader's `run` gives the
//!   device id, and the owner starts the request and reports with `succeed` or
//!   `fail`. The device data updater's `update_device_data` and `end_attempt`
//!   return `true` when the caller must start the next request. A callback that
//!   runs during an attempt queues its request, as in the C++.
//! - `password_change_logging_util`: the log manager, the progress logger and
//!   the client are traits. Messages are logged in the same order as in the C++.
//! - `transfer_metadata_builder`: the progress is kept as `f64`, as in the C++,
//!   and converted to the `f32` of `TransferMetadata` when it is built.
//! - `resource_coordinator_time`: the clocks are thread-local `Rc<dyn Clock>`
//!   values. `ScopedSetClocksForTesting` panics when a scope is already active
//!   on the thread, as its `CHECK` does. `Now()` and `NowTicks()` read the system
//!   clocks, with the process start as the origin of the tick clock.
//! - `web_printing_mojom_traits`: the blink enums are declared here with the
//!   variants that the C++ uses. The mojom data is given as a struct of fields
//!   that are already decoded. A media size whose PWG conversion overflows fails
//!   the read; the C++ multiplication is undefined there. `copies` wraps as an
//!   `i32`, as the implicit conversion in the C++ does. The job name is encoded
//!   as UTF-16 for the title. The CUPS printer state that is not 3, 4 or 5 gives
//!   `None`, where the C++ is `NOTREACHED()`. The one-way getters and
//!   `FromMojom` functions of the printer state panic, as `NOTREACHED()` does.
//! - `delegated_task`: the task type is found with a `match`, not a flat map.
//! - `profile_shortcut_manager`: `DisableForUnitTests` sets a flag for the
//!   current thread, not a global. `IsFeatureEnabled` takes the sandbox state,
//!   the environment variables and the default data directory check as
//!   parameters, since they are defined in other files.

pub mod auto_picture_in_picture_window_occlusion_helper_base;
pub mod battery_saver_mode_manager;
pub mod cannot_discard_reason;
pub mod delegated_task;
pub mod nearby_share_contact_downloader;
pub mod nearby_share_device_data_updater;
pub mod nearby_share_encrypted_metadata_key;
pub mod nearby_share_http_notifier;
pub mod ntp_pref_names;
pub mod password_change_logging_util;
pub mod performance_detection_manager;
pub mod profile_attributes_storage_observer;
pub mod profile_shortcut_manager;
pub mod resource_coordinator_time;
pub mod search_engine_dictionary_prewarmer;
pub mod transfer_metadata_builder;
pub mod web_printing_mojom_traits;
