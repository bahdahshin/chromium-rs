// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ash/public`, `ash/accessibility`,
//! `ash/scanner`, `ash/system` and `ash/quick_pair`. `PORTED.tsv` lists the
//! C++ function and the Rust item that each one became.
//!
//! ## State
//!
//! This crate has not been accepted, because 16 tests are not ported, and some
//! of its files have not been compared with the C++.
//!
//! ## Not ported
//!
//! - `ash/system/input_device_settings/input_device_settings_policy_handler.cc`
//!   and `.h` are ported, but the `mojom` types they use are written by hand in
//!   `input_device_settings_policy_handler.rs`, because no crate of this port
//!   has them.
//! - `ash/scanner/scanner_metrics.cc`: `base::UmaHistogram*` is not in
//!   chromium-base. The functions take a `Histograms` instead.
//! - Types that live in Chromium crates this port does not have, such as the
//!   Bluetooth GATT types, `FastPairDataEncryptor`, `LanguageTag`, `Sound`,
//!   `Window`, `AnnotatorClient` and `ScopedNudgePause`, appear as associated
//!   types or marker traits. Their methods are not implemented.
//!
//! ## Tests not ported
//!
//! - `ash/scanner/scanner_metrics_unittest.cc`: the nine `ScannerMetricsTest`
//!   fixture tests (clamshell and tablet launcher, home button long press). They
//!   need `AshTestBase`, the app list UI and the scanner controller, which this
//!   crate does not have. The parameterised test and the two tests without a
//!   fixture are ported.
//! - `ash/system/input_device_settings/input_device_settings_policy_handler_unittest.cc`:
//!   all seven tests. They need a pref service with managed and recommended
//!   stores. Those stores are `cfg(test)` helpers in `components-prefs-s2`, and
//!   the `PrefStore` and `PrefRegistry` types are in `components-prefs-s1`, which
//!   this crate does not depend on.
//!
//! ## Differences from the C++
//!
//! - Singletons (`Get()`, `set_instance`) are thread-local slots that hold a
//!   `Weak`. `get()` returns `Option<Rc<dyn Trait>>`. `OobeDialogUtil::get`
//!   panics when no instance is set, as `CHECK_DEREF` does.
//! - Observer lists hold `Weak` references, as `ObserverList` does.
//! - The command line and the feature list are passed as `&CommandLine` and
//!   `&FeatureList` parameters, where the C++ code reads globals.
//! - The F-key and six-pack policies keep the raw integer of the C++ enum.
//! - `ManagementDisclosureClient` returns `Vec<String>` instead of
//!   `std::u16string`.
//! - Geometry uses `f32`. The squared length of a vector is computed directly,
//!   because the `ui::gfx` helper returns `f64` here.
//! - `value_to_user_facing_string` takes a `ValueView`, a recursive enum that
//!   can hold binary data inside a list or dictionary. A `Value` cannot.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod a11y_feature_type;
pub mod accessibility_controller_client;
pub mod annotator_controller_base;
pub mod arc_app_id_provider;
pub mod arc_input_method_bounds_tracker;
pub mod base_enabled_provider;
pub mod fast_pair_decoder;
pub mod fast_pair_gatt_service_client;
pub mod fast_pair_presenter;
pub mod input_device_settings_defaults;
pub mod input_device_settings_policy_handler;
pub mod locale_model;
pub mod management_disclosure_client;
pub mod manta_scanner_proto;
pub mod mouse_shake_detector;
pub mod note_taking_client;
pub mod oobe_dialog_util;
pub mod pairing_metadata;
pub mod power_button_controller_base;
pub mod power_utils;
pub mod scanner_feedback;
pub mod scanner_metrics;
pub mod singleton;
pub mod system_nudge_pause_manager;
pub mod ui_broker;
