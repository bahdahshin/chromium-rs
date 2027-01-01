// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `components/on_device_translation/public/language_pack.{h,cc}`: [`on_device_translation_language_pack`]
//! - `components/on_device_translation/installer.{h,cc}`: [`on_device_translation_installer`]
//! - `components/on_device_translation/metrics.{h,cc}`: [`on_device_translation_metrics`]
//! - `components/on_device_translation/service/translate_kit_structs.h`: [`on_device_translation_translate_kit_structs`]
//! - `components/skills/features.{h,cc}`: [`skills_features`]
//! - `components/skills/public/skill.{h,cc}`: [`skills_skill`]
//! - `components/profile_metrics/browser_profile_type.{h,cc}`: [`profile_metrics_browser_profile_type`]
//! - `components/profile_metrics/counts.{h,cc}`: [`profile_metrics_counts`]
//! - `components/lens/lens_metrics.{h,cc}`: [`lens_metrics`]
//! - `components/lens/lens_overlay_dismissal_source.h`: [`lens_overlay_dismissal_source`]
//! - `components/proxy_config/proxy_config_dictionary.{h,cc}`: [`proxy_config_dictionary`]
//! - `components/wifi/network_properties.{h,cc}`: [`wifi_network_properties`]
//! - `components/app_restore/app_restore_arc_info.{h,cc}`: [`app_restore_arc_info`]
//! - `components/app_restore/app_restore_info.{h,cc}`: [`app_restore_info`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing in these files is left out. `kDeprecatedEphemeralGuest = 5` is a
//! comment in the C++ header, not an enumerator, so the Rust enum has no value 5.
//!
//! The ported tests use the same inputs and expected values as the C++ tests.
//! There is no `base::HistogramTester`: the histogram samples are read from a
//! [`chromium_base::metrics::Histograms`].
//!
//! ## Tests not ported
//!
//! The C++ test `BrowserProfileTypeUnitTest.AssignmentAndRetrieval` also
//! round-trips the value 5, which has no enumerator here. The Rust test round-trips
//! every enumerator. No other C++ test of these files is left out.
//!
//! ## Differences from the C++
//!
//! - UMA histograms are recorded in a [`chromium_base::metrics::Histograms`] that
//!   the caller passes in. The C++ functions record to the global histogram
//!   system. A sample that does not fit into `i64` goes to `i64::MAX`.
//! - The singletons are per thread. `GetInstance()` is [`app_restore_info::with_instance`],
//!   [`app_restore_arc_info::with_instance`] and [`on_device_translation_installer::get_instance`].
//!   The constructor and destructor of `OnDeviceTranslationInstaller` are
//!   [`on_device_translation_installer::register_instance`] and
//!   [`on_device_translation_installer::unregister_instance`]. The `CHECK_IS_TEST()`
//!   is an `is_test` argument that is asserted.
//! - `base::SupportsUserData` is the trait [`profile_metrics_browser_profile_type::SupportsUserData`],
//!   which keys the data by `TypeId`.
//! - `aura::Window` and `views::Widget` have no crate. The app restore observers
//!   receive them as `&dyn Any`.
//! - `base::ObserverList` is [`chromium_base::observers::ObserverList`], which holds
//!   its observers weakly. Observers are `Rc<dyn ...>`.
//! - The C++ getters of `ProxyConfigDictionary` that take an output parameter
//!   return an `Option`. `GetPacMandatory` gives `None` where C++ sets `false`
//!   and returns false.
//! - `wifi::NetworkProperties` keeps the SSID as a `String`.
//! - The `translate_kit_structs` types are `#[repr(C)]`, with `usize` for
//!   `std::uintptr_t` and raw pointers that are not owned.
//! - `Skill::default()` and the constructors take the current time from the
//!   system clock, as `base::Time::Now()` does.
//! - `profile_metrics::counts` multiplies the counts with saturation, so that a
//!   large count does not overflow.

pub mod app_restore_arc_info;
pub mod app_restore_info;
pub mod lens_metrics;
pub mod lens_overlay_dismissal_source;
pub mod on_device_translation_installer;
pub mod on_device_translation_language_pack;
pub mod on_device_translation_metrics;
pub mod on_device_translation_translate_kit_structs;
pub mod profile_metrics_browser_profile_type;
pub mod profile_metrics_counts;
pub mod proxy_config_dictionary;
pub mod skills_features;
pub mod skills_skill;
pub mod wifi_network_properties;
