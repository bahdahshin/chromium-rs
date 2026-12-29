// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/content_settings/core/browser/`: the provider
//! interface, the content setting pref, the preference provider, and the
//! settings registry.
//!
//! C++ files covered:
//! - `content_settings_provider.h` and `content_settings_provider.cc`: fully,
//!   in [`provider`].
//! - `content_settings_pref.h` and `content_settings_pref.cc`: fully, in
//!   [`pref`]. The class [`pref::ContentSettingsPref`] takes its pref, its rule
//!   map and its pattern parser as traits.
//! - `content_settings_pref_provider.h` and `content_settings_pref_provider.cc`:
//!   fully, in [`pref_provider`]. The class [`pref_provider::PrefProvider`]
//!   takes its pref service as the trait [`pref_provider::PrefService`], and
//!   its registries, feature list and histograms as arguments.
//! - `content_settings_registry.h` and `content_settings_registry.cc`: in
//!   [`content_settings_registry`], see "Not ported" for what is left out.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//! - `UserModifiableProvider` and `ObservableProvider`, the C++ base classes of
//!   `PrefProvider`. They are not in this crate, because
//!   `components-segmentation-platform-s8` depends on this crate. The methods
//!   that `PrefProvider` overrides are inherent methods of
//!   [`pref_provider::PrefProvider`]. The observer list is
//!   [`pref_provider::PrefProvider::add_observer`].
//! - The `PrefChangeRegistrar` of `PrefProvider` and of
//!   [`pref::ContentSettingsPref`]: the owner calls
//!   [`pref_provider::PrefProvider::on_pref_changed`] and
//!   [`pref::ContentSettingsPref::on_pref_changed`] when a pref changes.
//! - `PrefProvider` does not implement [`provider::ProviderInterface`]. Its
//!   `ShouldTypeExpireActively` depends on the feature list, and the trait's
//!   function takes no feature list. Its methods are inherent methods.
//! - From `browser/content_settings_utils.{h,cc}`, only what
//!   `PrefProvider` uses is here: [`pref_provider::get_coarse_visited_time`],
//!   [`pref_provider::should_type_expire_actively`] and
//!   [`pref_provider::types_with_temporary_grants_in_hcsm`]. The rest
//!   (`ContentSettingToString`, `IsMorePermissive`, `GetRendererContentSettingRules`,
//!   `CanBeAutoRevokedAsUnusedPermission`, `GetTypesWithTemporaryGrants`,
//!   `RegisterMediaCaptureProfilePrefs`) is not in this crate.
//! - The DCHECKs of the C++ code that need the permission registry of the
//!   permission settings are `debug_assert!`s, or left out when they need a
//!   class that is not here.
//! - The tracing events and the perfetto arguments of `PrefProvider`. Tracing is
//!   left out, as the rules allow.
//! - `ContentSettingsRegistry` has no global singleton of its own in the C++
//!   sense. [`content_settings_registry::ContentSettingsRegistry::get_instance`]
//!   is a thread-local registry with the default feature list, because
//!   chromium-base has no accessor for the global `FeatureList`.
//! - In [`pref::ContentSettingsPref`]: the `PrefChangeRegistrar` wiring of the
//!   constructor, and the `DCHECK`s that call `IsValueAllowedForType` with the
//!   permission registry. The owner calls [`pref::ContentSettingsPref::on_pref_changed`]
//!   when the pref changes. The `DCHECK`s are left out, as the rules allow.
//! - Other code the ported files use, outside this crate:
//!   the origin value map (the rule map of the tests is a stand-in, see below),
//!   the `PrefService` (a trait here), the `ContentSettingsRegistry` pieces
//!   listed above, and the rule metadata ([`pref::RuleMetadata`], which is
//!   implemented for `components_bookmarks_s1::content_settings_metadata::RuleMetaData`).
//!
//! ## Tests not ported
//! - `content_settings_provider_unittest.cc` (`Mock`): ported in
//!   [`provider`], with a test provider in place of `MockProvider`.
//! - `content_settings_pref_unittest.cc` (10 tests): all ported in
//!   `pref_unittest.rs`, with the same inputs and expected values. The
//!   pattern keys use the real `ContentSettingsPattern` through
//!   [`pref_provider::PatternPairCodec`]. The rules are kept in a test map
//!   (`test_support::OriginValueMap`) that keeps them in a `BTreeMap`. The C++
//!   `OriginValueMap` is host indexed, so its iteration order differs. The
//!   tests compare the rules as sets, as the C++ tests do.
//! - `content_settings_pref_provider_unittest.cc` (2 tests,
//!   `EphemeralGrantClearsPersistentGrant` and `EphemeralGrantSetsBlockedToAsk`):
//!   ported in `pref_provider_unittest.rs`, with the same inputs and expected
//!   values. The second test's last `ask_value` is only computed, as in C++.
//! - `content_settings_registry_unittest.cc` (8 tests): ported in
//!   [`content_settings_registry`], with the same inputs and expected values.
//! - `website_settings_registry_unittest.cc` (5 tests): ported in
//!   `website_settings`. The C++ type 10 is `MEDIASTREAM_CAMERA` in the port,
//!   and `GetPlatformDependent` checks the desktop build only.
//!
//! ## Differences from the C++
//! - The content settings registry is a value, made with
//!   [`content_settings_registry::ContentSettingsRegistry::new`], which takes the
//!   `FeatureList` for the sensors start value. The C++ singletons are a
//!   thread-local value, see "Not ported".
//! - The delegates of the permission settings are not back-linked to their
//!   content setting info, as in the C++. [`content_settings_info`] copies the
//!   values that the delegate reads.
//! - The C++ reads the clock in two ways. `ContentSettingsPref` uses the
//!   injected clock, and `RuleMetaData::ComputeLifetime` uses `base::Time::Now()`.
//!   The port keeps both: [`pref::ReadOptions::now`] and
//!   [`pref::ReadOptions::wall_now`]. [`pref::DefaultClock`] reads the system
//!   clock.
//! - The pref is read into a list of rules and a list of edits, and the edits
//!   are applied to the pref afterwards. The C++ changes the pref while it
//!   reads it. The class does not write the pref when off the record.
//!   [`pref::apply_edits`] does the same change on a plain dictionary.
//! - [`pref::ContentSettingsPref`] has no lock. Its map is owned by the object,
//!   so `TryLockForTesting` always succeeds and `AssertLockNotHeld` has nothing
//!   to check.
//! - After `OnShutdown` the pref is `None`. Reads then see an empty pref and
//!   writes do nothing.
//! - Pattern keys are parsed and canonicalized by a [`pref::PatternCodec`].
//!   [`pref_provider::PatternPairCodec`] is the codec of the pattern pairs,
//!   with `ContentSettingsPattern`.
//! - [`pref::PrefSettings::type_expires_actively`] is a closure, because
//!   `ShouldTypeExpireActively` depends on the feature list.
//! - [`pref_provider::PrefProvider`] shares its pref service with its prefs
//!   through `Rc<RefCell<_>>`. A write to a pref runs while the service is
//!   borrowed mutably, so an observer must not read the pref service.
//! - The observers of the provider are boxed closures, called in the order they
//!   were added. A closure that adds or removes observers while a change is
//!   notified panics, because the list is borrowed.
//! - `PrefProvider::RegisterProfilePrefs` is the function
//!   [`pref_provider::register_profile_prefs`], because the provider has type
//!   parameters. The registration goes through [`pref_provider::ProfilePrefRegistry`].
//! - The session model of an ephemeral grant is set on the metadata only when
//!   the current rule was read, since the value of a cleared grant is deleted
//!   and its metadata is not stored.
//! - Times are stored as a string of microseconds since the Windows epoch. The
//!   encoding is that of `base::ValueToTime` and `base::TimeToValue`. Those
//!   functions are not in this slice, so [`pref`] writes them itself and they
//!   may need to be checked against `base/json/values_util`.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

mod content_settings_info;
pub mod content_settings_registry;
mod geolocation_setting_delegate;
mod permission_settings;
pub mod pref;
pub mod pref_provider;
pub mod provider;
mod website_settings;

#[cfg(test)]
mod pref_provider_unittest;
#[cfg(test)]
mod pref_unittest;
#[cfg(test)]
mod test_support;
