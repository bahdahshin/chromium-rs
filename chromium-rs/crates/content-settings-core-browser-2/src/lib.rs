// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/content_settings/core/browser/`: the provider
//! interface, and the logic that reads one content setting pref.
//!
//! C++ files covered:
//! - `content_settings_provider.h` and `content_settings_provider.cc`: fully,
//!   in [`provider`].
//! - `content_settings_pref.cc`: the stored-dictionary read logic only, in
//!   [`pref`]. The `ContentSettingsPref` class is not ported.
//!
//! ## Not ported
//! - `content_settings_pref.h` and the rest of `content_settings_pref.cc`:
//!   the `ContentSettingsPref` class. It writes to a `PrefService`, keeps an
//!   `OriginValueMap` behind a lock, and sends notifications to observers.
//!   Its pieces that are not ported: the constructor and registrar wiring,
//!   `SetWebsiteSetting`, `ClearAllContentSettingsRules`, `OnPrefChanged`,
//!   `UpdatePref`, `GetNumExceptions`, and the lock checks. The caller does
//!   these. [`pref::read_settings`] returns what the class needs to load and
//!   the edits it makes to the pref.
//! - `content_settings_pref.cc`: `IsValueAllowedForType`. It is a `DCHECK`
//!   that uses the permission registry, so it has no effect on the result.
//! - `content_settings_pref_provider.{h,cc}`: the provider that owns the
//!   `ContentSettingsPref` objects. It depends on `PrefService`, the profile,
//!   the default provider and the migration of obsolete prefs.
//! - `content_settings_registry.{h,cc}`: the table of every content setting
//!   with its properties. It depends on `ContentSettingsInfo`,
//!   `WebsiteSettingsRegistry`, `PermissionSettingsRegistry` and platform and
//!   feature flags, none of which are in this crate. Its data table is
//!   about 900 lines, and it is not worth porting without those types.
//! - Other code the ported files use, all outside this crate:
//!   `ShouldTypeExpireActively` (taken as a function the caller supplies),
//!   pattern parsing and matching (taken as [`pref::PatternCodec`] and
//!   [`provider::PatternMatch`]), the value map, and `RuleMetaData` (taken as
//!   [`provider::RuleExpiry`]).
//!
//! ## Tests not ported
//! - `content_settings_provider_unittest.cc`: `Mock` is ported, with a test
//!   provider in place of `MockProvider`. `TestUtils` is reimplemented in the
//!   test as a plain lookup through `get_rule`.
//! - `content_settings_pref_unittest.cc` (10 tests): all of them use a
//!   `PrefService` and the real pattern code. The read logic they test is
//!   covered by the tests in [`pref`], which use a simple pattern codec.
//! - `content_settings_pref_provider_unittest.cc` (2 tests) and
//!   `content_settings_registry_unittest.cc` (8 tests): their code is not
//!   ported.
//!
//! ## Differences from the C++
//! - The C++ reads the clock in two ways. `ContentSettingsPref` uses the
//!   injected clock. `RuleMetaData::ComputeLifetime` uses `base::Time::Now()`.
//!   The port keeps both: [`pref::ReadOptions::now`] and
//!   [`pref::ReadOptions::wall_now`].
//! - The pref is read into a list of rules and a list of edits. The C++
//!   changes the pref while it reads it. The caller applies the edits when
//!   the profile is not off the record. [`pref::apply_edits`] does the same
//!   change on a plain dictionary.
//! - Pattern keys are parsed and canonicalized by a [`pref::PatternCodec`]
//!   supplied by the caller. This crate does not parse patterns.
//! - Times are read from the stored string of microseconds since the Windows
//!   epoch. The encoding is that of `base::ValueToTime`. The code that does
//!   the conversion is not in this slice, so it is written in [`pref`] and
//!   may need to be checked against `base/json/values_util`.
//! - The session model value 2 was removed from the enum. The port treats it
//!   as unknown, as the generated `IsKnownEnumValue` does.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod pref;
pub mod provider;
