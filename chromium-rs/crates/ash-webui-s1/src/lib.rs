// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `ash/` and `ash/webui` that this slice covers.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `ash/clipboard/clipboard_nudge_constants.{h,cc}`: [`clipboard_nudge_constants`].
//! - `ash/webui/help_app_ui/search/search_concept.{h,cc}` with
//!   `search_concept.proto`: [`help_app_search_concept`].
//! - `ash/webui/shortcut_customization_ui/backend/search/search_concept.{h,cc}`:
//!   [`shortcut_search_concept`].
//! - `ash/webui/camera_app_ui/camera_app_ui_delegate.h`:
//!   [`camera_app_ui_delegate`].
//! - `ash/webui/diagnostics_ui/backend/system/cros_healthd_helpers.{h,cc}`:
//!   [`cros_healthd_helpers`].
//! - `ash/webui/eche_app_ui/eche_message_receiver.{h,cc}`:
//!   [`eche_message_receiver`].
//! - `ash/webui/eche_app_ui/system_info.{h,cc}`: [`eche_system_info`].
//! - `ash/webui/os_feedback_ui/backend/histogram_util.{h,cc}`:
//!   [`os_feedback_histogram_util`].
//! - `ash/webui/projector_app/pending_screencast.{h,cc}`: [`pending_screencast`].
//! - `ash/webui/sample_system_web_app_ui/sample_page_handler.{h,cc}`:
//!   [`sample_page_handler`].
//! - `ash/webui/scanning/scanning_uma.{h,cc}`: [`scanning_uma`].
//! - `ash/birch/birch_data_provider.{h,cc}`: [`birch_data_provider`].
//! - `ash/quick_insert/quick_insert_asset_fetcher.h`:
//!   [`quick_insert_asset_fetcher`].
//! - `ash/curtain/security_curtain_controller.{h,cc}`:
//!   [`security_curtain_controller`].
//! - `ash/ambient/model/ambient_photo_config.{h,cc}`: [`ambient_photo_config`].
//! - `ash/user_education/user_education_types.{h,cc}`: [`user_education_types`].
//! - `ash/api/tasks/tasks_types.{h,cc}`: [`tasks_types`].
//! - `ash/accelerometer/accelerometer_types.{h,cc}`: [`accelerometer_types`].
//! - `ash/sensor_info/sensor_types.{h,cc}`: [`sensor_types`].
//!
//! ## Not ported
//!
//! Nothing in the slice is left out. Some types of other slices are written
//! here with the values that the C++ gives them, or are taken as traits or
//! type parameters, because no crate has them yet. They are named in the
//! documentation of each module: the `mojom` types of `search.mojom`,
//! `projector_types.mojom`, `accelerator_info.mojom` and
//! `sample_system_web_app_ui.mojom`, the messages of `exo_messages.proto`, the
//! `RoutineUpdate` union of `cros_healthd_diagnostics.mojom`, `aura::Window`,
//! `views::View`, `SkBitmap`, `base::File::Error`, `base::OneShotEvent` and
//! `base::EnumSet`.
//!
//! ## Tests not ported
//!
//! The only unit test of the slice is
//! `ash/webui/help_app_ui/search/search_concept_unittest.cc`. Its three tests
//! are in [`help_app_search_concept`]: `Initialization`, `WriteAndRead` and
//! `ProtoDeletedOnVersionChange`. Its `SetUp` fixture is the temporary
//! directory and the task queue of that module. The other files have no unit
//! test file of their own in the C++ tree; the tests in their modules were
//! written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - Asynchronous work of the C++ (thread pool sequences, `PostTaskAndReply`,
//!   `BindPostTaskToCurrentDefault`) runs on a [`chromium_base::task::TaskQueue`]
//!   that the caller gives, and replies are posted to the caller's queue.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   that the caller passes in. `base::ImportantFileWriter` records its own
//!   histograms, which are not recorded here.
//! - `help_app_search_concept` writes the file through a temporary file in the
//!   same folder, with mode 0600, then renames it, as `ImportantFileWriter`
//!   does. Its `string` fields are kept as bytes, and the `String16` fields
//!   are `Vec<u16>`. `base::UTF16ToUTF8` and `base::UTF8ToUTF16` replace
//!   invalid data with U+FFFD, as `String::from_utf16_lossy` and
//!   `String::from_utf8_lossy` do.
//! - `base::TimeDelta` and `base::Time` are `chromium_base::time`. The
//!   `UmaHistogramLongTimes100` samples are milliseconds.
//! - `CHECK` is `assert!`, and `DCHECK` is `debug_assert!`.
//! - Callbacks are `Box<dyn FnOnce>` or `Box<dyn Fn>`, and `Rc<dyn Fn>` for a
//!   repeating callback that is shared. Observers are `Rc`s held by the
//!   observer lists of `chromium_base::observers`.
//! - `pending_screencast` keeps the `std::set` in a sorted vector with the
//!   insertion rule of `std::set`.
//! - `HelpBubbleKey` and the window of `HelpBubbleMetadata` are raw pointers
//!   that are compared and stored, never dereferenced.
//! - `WifiConfig::ssid`, `WifiConfig::security`, and the file names of
//!   `CameraAppUIDelegate` are `String`. A caller that holds other bytes must
//!   convert them before it calls the delegate.
//! - `SensorObserver::on_sensor_updated` takes `&self`, as the C++ method is
//!   not const. An observer that keeps state uses interior mutability.

pub mod accelerometer_types;
pub mod ambient_photo_config;
pub mod birch_data_provider;
pub mod camera_app_ui_delegate;
pub mod clipboard_nudge_constants;
pub mod cros_healthd_helpers;
pub mod eche_message_receiver;
pub mod eche_system_info;
pub mod help_app_search_concept;
pub mod os_feedback_histogram_util;
pub mod pending_screencast;
pub mod quick_insert_asset_fetcher;
pub mod sample_page_handler;
pub mod scanning_uma;
pub mod security_curtain_controller;
pub mod sensor_types;
pub mod shortcut_search_concept;
pub mod tasks_types;
pub mod user_education_types;
