// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/content_settings/core/browser/`: the provider
//! interface, and the content setting pref, which is one of the providers.
//!
//! C++ files covered:
//! - `content_settings_provider.h` and `content_settings_provider.cc`: fully,
//!   in [`provider`].
//! - `content_settings_pref.h` and `content_settings_pref.cc`: fully, in
//!   [`pref`]. The class [`pref::ContentSettingsPref`] takes its pref, its rule
//!   map and its pattern parser as traits.
//!
//! ## State
//!
//! This crate has not been accepted, because the preference provider and the
//! settings registry are not ported.
//!
//! ## Not ported
//! - `content_settings_pref_provider.{h,cc}`: the `PrefProvider` class. It
//!   depends on `WebsiteSettingsRegistry`, `UserModifiableProvider`, the
//!   `ContentSettingConstraints` and the migrations of obsolete prefs, which no
//!   crate has. The `ContentSettingsType` enum is in `chromium-mojom` and
//!   `PrefRegistrySyncable` is in `components-prefs-s2`, so they are not what is
//!   missing. Every function of the file is marked missing in `PORTED.tsv`.
//! - `content_settings_registry.{h,cc}`: the `ContentSettingsRegistry` class
//!   and its table of every content setting. It depends on
//!   `ContentSettingsInfo`, `WebsiteSettingsRegistry` and the platform and
//!   feature flags, which no crate has. The `ContentSettingsType` enum is in
//!   `chromium-mojom`.
//! - In [`pref::ContentSettingsPref`]: the `PrefChangeRegistrar` wiring of the
//!   constructor, and the `DCHECK`s that call `IsValueAllowedForType` with the
//!   permission registry. The owner calls [`pref::ContentSettingsPref::on_pref_changed`]
//!   when the pref changes. The `DCHECK`s are left out, as the rules allow.
//! - Other code the ported files use, all outside this crate:
//!   `ShouldTypeExpireActively` (a function the caller supplies), pattern
//!   parsing and matching (a [`pref::PatternCodec`] and [`provider::PatternMatch`]),
//!   the origin value map ([`pref::ValueMap`]), the rule metadata
//!   ([`pref::RuleMetadata`] and [`provider::RuleExpiry`]), the `PrefService`
//!   ([`pref::PrefStore`]) and the permission registry
//!   ([`pref::PermissionValidity`]).
//!
//! ## Tests not ported
//! - `content_settings_provider_unittest.cc` (`Mock`): ported in
//!   [`provider`], with a test provider in place of `MockProvider`.
//! - `content_settings_pref_unittest.cc` (10 tests, `BasicReadWrite`,
//!   `SetWebsiteSettingShouldRemoveSettingIfEmpty`, `SetWebsiteSettingWhenEmpty`,
//!   `ClearAllContentSettingsRules`, `GetNumExceptions`,
//!   `CanonicalizationWhileReadingFromPrefs`, `ExpirationWhileReadingFromPrefs`,
//!   `LegacyLastModifiedLoad`, `DeletePrefWithDeprecatedSessionModelValue`,
//!   `DeleteSettingRemovesAllMetadataKeys`): not ported. They need the real
//!   pattern parser and canonicalization, which no crate has (`chromium-mojom`
//!   has only the `ContentSettingsPattern` data). `PrefService` is in
//!   `components-prefs-s2`, so only the pattern code is missing. The tests in
//!   [`pref`] cover the same behaviour with a fake pref, a fake rule map and a
//!   simple codec.
//! - `content_settings_pref_provider_unittest.cc` (`EphemeralGrantClearsPersistentGrant`,
//!   `EphemeralGrantSetsBlockedToAsk`): not ported, with `PrefProvider`.
//! - `content_settings_registry_unittest.cc` (8 tests, `GetPlatformDependent`,
//!   `Properties`, `Iteration`, `Inheritance`, `IsDefaultSettingValid`,
//!   `GetInitialDefaultSetting`, `SettingsHaveAHistogramMapping`,
//!   `DelegateStateChecks`): not ported, with the registry.
//!
//! ## Differences from the C++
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
//! - Pattern keys are parsed and canonicalized by a [`pref::PatternCodec`]
//!   supplied by the caller. This crate does not parse patterns.
//! - Times are stored as a string of microseconds since the Windows epoch. The
//!   encoding is that of `base::ValueToTime` and `base::TimeToValue`. Those
//!   functions are not in this slice, so [`pref`] writes them itself and they
//!   may need to be checked against `base/json/values_util`.
//! - The session model is the `chromium-mojom` enum. Value 2 was removed from
//!   it, so it is unknown, as the generated `IsKnownEnumValue` says.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod pref;
pub mod provider;
