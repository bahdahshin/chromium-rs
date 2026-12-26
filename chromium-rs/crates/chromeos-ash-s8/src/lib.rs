// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash/components`: Phone Hub,
//! Proximity Auth, Quick Start, sign-in, Sync WiFi, the system parsers and
//! Instant Tethering.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `phonehub/browser_tabs_model.h` and `.cc`
//! - `phonehub/camera_roll_thumbnail_decoder.h`
//! - `phonehub/do_not_disturb_controller.h` and `.cc`
//! - `phonehub/feature_status.h` and `.cc`
//! - `phonehub/find_my_device_controller.h` and `.cc`
//! - `phonehub/phone_status_model.h` and `.cc`
//! - `phonehub/phone_model.h` and `.cc`
//! - `phonehub/mutable_phone_model.h` and `.cc`
//! - `phonehub/screen_lock_manager.h` and `.cc`
//! - `phonehub/screen_lock_manager_impl.h` and `.cc`
//! - `phonehub/user_action_recorder.h`
//! - `phonehub/util/histogram_util.h` and `.cc`
//! - `proximity_auth/metrics.h` and `.cc`
//! - `proximity_auth/proximity_monitor_observer.h`
//! - `proximity_auth/remote_device_life_cycle.h` and `.cc`
//! - `proximity_auth/remote_status_update.h` and `.cc`
//! - `proximity_auth/smart_lock_metrics_recorder.h` and `.cc`
//! - `quick_start/logging.h` and `.cc`
//! - `quick_start/quick_start_message_type.h` and `.cc`
//! - `quick_start/quick_start_response_type.h` and `.cc`
//! - `signin/identity_manager_provider.h` and `.cc`
//! - `sync_wifi/synced_network_updater.h`
//! - `system/kiosk_oem_manifest_parser.h` and `.cc`
//! - `system/name_value_pairs_parser.h` and `.cc`
//! - `tether/pref_names.h`
//! - `tether/connection_preserver.h`
//! - `tether/disconnect_tethering_request_sender.h` and `.cc`
//!
//! ## Not ported
//!
//! - `phonehub/phone_model_test_util.cc`: only the helpers for browser tabs,
//!   phone status and mobile connections are ported (in `phone_model_test_util.rs`).
//!   The notification helpers are not, since no notification model is in this crate.
//! - `signin::IdentityManager`, `sync_wifi::NetworkIdentifier`,
//!   `secure_channel::ClientChannel` and `CameraRollItem` are in no crate that this
//!   one depends on. They are generic parameters or associated types here, so the
//!   code that uses them is ported but not tied to those types.
//! - `system/name_value_pairs_parser.cc`: the `SysInfo::IsRunningOnChromeOS()` check
//!   is not ported. The verbose log lines are always written at level 1.
//!
//! ## Tests not ported
//!
//! None. Every test of the eight unit test files is ported in its module's
//! `#[cfg(test)]` block. The kiosk manifest test writes its own input file, because
//! the C++ test reads `app_mode/kiosk_manifest/kiosk_manifest.json`, which is not in
//! the source tree. It expects the same values as the C++ test.
//!
//! ## Differences from the C++
//!
//! - UMA histograms go to a thread-local sink in [`uma`]. C++ uses a process-wide
//!   histogram sink.
//! - Logging goes through the thread's standard logger in `base_log`.
//! - `ScreenLockManagerImpl::get_lock_status` maps an out-of-range pref value to
//!   `LockStatus::Unknown`. C++ casts the integer to the enum without a check.
//! - `BrowserTabsModel` sorts with a stable sort. C++ uses `std::sort`, which is
//!   not stable, so tabs with equal timestamps may come out in another order.
//! - The name-value parser reads a file as UTF-8. A file that is not UTF-8 is
//!   rejected and nothing is added. C++ keeps the bytes.
//! - `RemoteStatusUpdate::deserialize` returns `None` for a message with an invalid
//!   type, and does not dereference a missing type in its log.
//! - Phone names, browser tab titles and mobile provider names are `String`, not
//!   `std::u16string`. A value with an unpaired UTF-16 surrogate cannot be held.
//! - `KioskOemManifestParser::load` reads the file as UTF-8 and then parses it with
//!   the Chromium JSON extensions, as the C++ `JSONFileValueDeserializer` does.

#[macro_use]
mod base_log;
pub mod uma;

pub mod phonehub {
    pub mod browser_tabs_model;
    pub mod camera_roll_thumbnail_decoder;
    pub mod do_not_disturb_controller;
    pub mod feature_status;
    pub mod find_my_device_controller;
    pub mod mutable_phone_model;
    pub mod phone_model;
    pub mod phone_status_model;
    pub mod screen_lock_manager;
    pub mod screen_lock_manager_impl;
    pub mod user_action_recorder;
    pub mod util {
        pub mod histogram_util;
    }
    #[cfg(test)]
    pub(crate) mod phone_model_test_util;
}

pub mod proximity_auth {
    pub mod metrics;
    pub mod proximity_monitor_observer;
    pub mod remote_device_life_cycle;
    pub mod remote_status_update;
    pub mod smart_lock_metrics_recorder;
}

pub mod quick_start {
    pub mod logging;
    pub mod quick_start_message_type;
    pub mod quick_start_response_type;
}

pub mod signin {
    pub mod identity_manager_provider;
}

pub mod sync_wifi {
    pub mod synced_network_updater;
}

pub mod system {
    pub mod kiosk_oem_manifest_parser;
    pub mod name_value_pairs_parser;
}

pub mod tether {
    pub mod connection_preserver;
    pub mod disconnect_tethering_request_sender;
    pub mod pref_names;
}
