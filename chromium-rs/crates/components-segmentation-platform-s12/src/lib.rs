// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's segmentation platform home modules, and of
//! three small files outside it (`url/mojom`, `zucchini`, `subresource_filter`).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/segmentation_platform/embedder/home_modules/tips_manager/tips_manager.{h,cc}`
//!   in [`tips_manager`].
//! - The ten ephemeral module pairs under
//!   `components/segmentation_platform/embedder/home_modules/`:
//!   - `address_bar_position_ephemeral_module.{h,cc}` in
//!     [`address_bar_position_ephemeral_module`].
//!   - `app_bundle_promo_ephemeral_module.{h,cc}` in
//!     [`app_bundle_promo_ephemeral_module`].
//!   - `autofill_passwords_ephemeral_module.{h,cc}` in
//!     [`autofill_passwords_ephemeral_module`].
//!   - `enhanced_safe_browsing_ephemeral_module.{h,cc}` in
//!     [`enhanced_safe_browsing_ephemeral_module`].
//!   - `gemini_ephemeral_module.{h,cc}` in [`gemini_ephemeral_module`].
//!   - `ntp_customization_ephemeral_module.{h,cc}` in
//!     [`ntp_customization_ephemeral_module`].
//!   - `ntp_theme_ephemeral_module.{h,cc}` in [`ntp_theme_ephemeral_module`].
//!   - `save_passwords_ephemeral_module.{h,cc}` in
//!     [`save_passwords_ephemeral_module`].
//!   - `tips_notifications_ephemeral_module.{h,cc}` in
//!     [`tips_notifications_ephemeral_module`].
//! - `components/subresource_filter/content/browser/content_activation_list_utils.{h,cc}`
//!   in [`content_activation_list_utils`].
//! - `components/zucchini/disassembler_no_op.{h,cc}` in [`disassembler_no_op`].
//! - `components/segmentation_platform/internal/metrics/field_trial_recorder.{h,cc}`
//!   in [`field_trial_recorder`].
//! - `url/mojom/scheme_host_port_mojom_traits.{h,cc}` in
//!   [`scheme_host_port_mojom_traits`].
//!
//! ## Not ported
//!
//! - Nothing in the files above is left out. Each of them has no `missing` row
//!   in PORTED.tsv.
//!
//! ## Tests not ported
//!
//! - None of the TEST cases of the C++ unit tests in this slice is left out.
//!   The three tests of `field_trial_recorder_unittest.cc` are in the module
//!   `field_trial_recorder::tests`. They use the prefs of
//!   `components-prefs`, `ClientResultPrefs` and `CachedResultProvider` of
//!   other crates. The output configs of `post_processing_test_utils.cc` are
//!   written in that test module.
//!
//! The unit tests of the home-module files are all ported, with the same inputs
//! and expected values. A NaN signal gets the C++ result: the C++ comparisons
//! `value <= 0` and `value > 0` are false for NaN. The tests of the ten
//! ephemeral module pairs are in `#[cfg(test)]` modules of the same name. `test_support` holds the helpers of
//! `test_utils.cc` (`CreateAllCardSignals`, a profile pref service).
//!
//! ## Differences from the C++
//!
//! - The C++ `CardSelectionInfo` base class stores the card name. Here the card
//!   name comes from `CardSelectionInfo::card_name`, a method of the trait in
//!   `components_segmentation_platform_s2`.
//! - The C++ global feature list is read through a `FeatureList` value. The
//!   ephemeral modules take it in their constructor, or as a parameter of
//!   `is_enabled`. The C++ `ScopedFeatureList` of the tests becomes a
//!   `FeatureList` built in the test.
//! - The C++ raw pointers to the prefs are `Rc<PrefService>` here. The
//!   `profile_prefs` and `local_state` parameters of `OnShow` and `OnInteract`
//!   are `Option<&PrefService>`, as in [`CardSelectionInfo`]. A missing pref
//!   service does nothing.
//! - `RegisterProfilePrefs`, `RegisterLocalPrefs` and `RegisterLocalStatePrefs`
//!   take a `&PrefRegistry`, not a `PrefRegistrySyncable` or `PrefRegistrySimple`.
//!   The dictionary pref of the tips manager is registered with
//!   `RegisteredPrefType::Other` and the `LOSSY_PREF` flag.
//! - `ComputeCardResult` of `AppBundlePromoEphemeralModule` sets the result
//!   label even when the card is not shown, as the C++ does.
//! - `TipsManager` is not a `KeyedService`. Its `Shutdown` is the method
//!   [`tips_manager::TipsManager::shutdown`]. After shutdown, `was_signal_fired`
//!   and `was_signal_fired_within` return `false`, and `notify_signal` panics,
//!   which is the C++ `CHECK`. The `HandleInteraction` pure virtual method is the
//!   trait [`tips_manager::TipsManagerHandler`].
//! - The wall clock of `base::Time::Now()` is the system clock, read by
//!   `tips_manager::wall_clock_now`.
//! - The ForceShow test of `GeminiEphemeralModule` expects `kTop`, as on
//!   Linux. The C++ expects `kLast` on Android.
//! - `GetListForThreatTypeAndMetadata` takes the `FeatureList` as a parameter,
//!   in place of the global `base::FeatureList`. `warning` is a `&mut bool`, so
//!   the C++ `CHECK(warning)` is not needed.
//! - `FieldTrialRecorder` borrows the `FieldTrialRegister` (`&mut dyn`) instead
//!   of holding a raw pointer. The weak pointer factory of the C++ is not
//!   needed, since nothing is posted.
//! - `SchemeHostPortTraits::read` takes the IDNA implementation as a parameter,
//!   because the C++ constructor uses the global ICU. It returns `None` where the
//!   C++ returns false; the C++ also writes the output value in that case.
//! - The mojo round-trip test of `scheme_host_port_mojom_traits_unittest.cc` is
//!   ported as `to_mojom` followed by `read`, without a Mojo pipe.
//! - `SchemeHostPortTraits::to_mojom` returns `None` when the scheme or host
//!   bytes are not UTF-8, since the mojom `string` fields hold UTF-8.

pub mod address_bar_position_ephemeral_module;
pub mod app_bundle_promo_ephemeral_module;
pub mod autofill_passwords_ephemeral_module;
pub mod content_activation_list_utils;
pub mod disassembler_no_op;
pub mod enhanced_safe_browsing_ephemeral_module;
pub mod field_trial_recorder;
pub mod gemini_ephemeral_module;
pub mod ntp_customization_ephemeral_module;
pub mod ntp_theme_ephemeral_module;
pub mod save_passwords_ephemeral_module;
pub mod scheme_host_port_mojom_traits;
#[cfg(test)]
pub(crate) mod test_support;
pub mod tips_manager;
pub mod tips_notifications_ephemeral_module;
