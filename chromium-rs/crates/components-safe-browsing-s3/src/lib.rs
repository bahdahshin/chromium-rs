// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/safe_browsing/core/common`,
//! `components/safe_browsing/core/browser` and `content/browser/indexed_db`.
//!
//! Each module lists the C++ files it covers in `PORTED.tsv`, with one row per
//! C++ function and what it became.
//!
//! The modules cover these C++ files:
//!
//! - `safebrowsing_constants.{h,cc}`, in `safebrowsing_constants`.
//! - `safe_browsing_prefs.{h,cc}`, in `safe_browsing_prefs`, with the pref names
//!   in its `prefs` module.
//! - `user_population.{h,cc}` from `components/safe_browsing/core/browser`, in
//!   `user_population`.
//! - `hashprefix_realtime/hash_realtime_utils.{h,cc}`, in `hash_realtime_utils`.
//! - `indexed_db_external_object.{h,cc}`, in `indexed_db_external_object`.
//! - `indexed_db_value.{h,cc}`, in `indexed_db_value`.
//!
//! The `registry` module has no C++ counterpart. It registers prefs on either
//! registry type.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Android and iOS code. `hash_realtime_utils.cc` has Android-only and
//!   iOS-only branches, which are not ported. The iOS branch of
//!   `IsHashDetailRelevant` rejects `CANARY` attributes on malware detail,
//!   and the Android branch is not present.
//! - The Windows and macOS branches of profile management status, which live
//!   in `components-safe-browsing-s2`, not in this crate.
//! - The mojo bindings for the IndexedDB blob and file system access remotes.
//!   The remote types are generic parameters here, so that the crate does not
//!   depend on mojo. `PendingRemote` has no way to construct a null remote in
//!   this workspace, and `ConvertToMojo` returns a crate enum instead of
//!   `blink::mojom` structs.
//! - The field trial registry, which the C++ `GetExperimentStatus` reads
//!   through `base::FeatureList` field trials. It is replaced by the
//!   `FieldTrialLookup` trait in [`user_population`].
//! - `VariationsService`, which the C++ `GetCountryCode` reads. It is
//!   replaced by the `LatestCountry` trait in [`hash_realtime_utils`].
//! - `version_info::GetOSType()`, which the C++ `GetUserPopulation` reads for
//!   the user agent. The caller passes it as `os_type` in
//!   [`user_population::UserPopulationInputs`]. The product name and version
//!   come from `version_info` through the `BaseVersionInfo` trait.
//! - Constants from `components/unified_consent/pref_names.h`, which no crate
//!   has. `URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED` is defined locally in
//!   [`user_population`].
//!
//! ## Tests not ported
//!
//! None. Every C++ `TEST` and `TEST_P` in the crate's unit tests is ported:
//! `safe_browsing_prefs_unittest.cc` (33 tests, the parameterized test runs
//! its three cases in one test), `user_population_unittest.cc` (13 tests) and
//! `hash_realtime_utils_unittest.cc` (7 tests).
//!
//! The C++ `VerifyIsURLAllowlistedByPolicy` test also creates a
//! `StringListPrefMember` observer. That observer is not ported, because the
//! check it makes does not depend on the observer.
//!
//! The three `GetExperimentStatusTest` cases in `user_population_unittest.cc`
//! use a test [`FieldTrialLookup`] instead of `base::FieldTrialList` and
//! `ScopedFeatureList`, because the field trial registry is not in the crates.
//! The `PopulatesUserAgent` case checks the user agent that `GetUserPopulation`
//! builds from a fixed version, not from the real `version_info`.
//!
//! ## Differences from the C++
//!
//! - Features are read from an explicit [`chromium_base::feature::FeatureList`]
//!   passed to each function, not from a global. The tests set features on
//!   that list instead of using a scoped feature list.
//! - Histograms are passed as [`chromium_base::metrics::Histograms`] arguments,
//!   not recorded globally.
//! - Command-line switches are read from an explicit `CommandLine` argument,
//!   which may be `None`.
//! - The clock is passed as a `Clock` argument where the C++ reads `base::Time::Now()`.
//! - Output parameters become return values. `GetCountryCode` and
//!   `GetExtensionTelemetryConfig` return values rather than filling an
//!   argument.
//! - The ChromeOS branches are selected by a `chromeos: bool` argument, not by
//!   a build flag.
//! - `Idna` is passed explicitly to the functions that canonicalize domains.
//! - `Vec<u8>` and `Vec<u16>` hold the bytes and UTF-16 strings of the C++
//!   `std::vector<uint8_t>` and `std::u16string`.
//! - Prefs are registered through the `SimplePrefRegistry` trait, because
//!   `PrefService` needs an `Rc<PrefRegistry>`, which a `PrefRegistrySimple` cannot
//!   provide. The trait is implemented for both registries.
//! - `IndexedDBExternalObject` and `IndexedDBValue` are generic over the blob
//!   and file system access remote types, `B` and `T`, which default to `()`.
//!   Each `ConvertToMojo` runs the mark-used callbacks in the same order as the
//!   C++.
//! - `IndexedDBValue::size_estimate` returns the Rust size of the struct
//!   fields. The C++ `SizeEstimate` uses the C++ layout of its members.
//! - `GoogleChromeBrandingPretenderForTesting` uses a thread-local flag, because
//!   the tests run on several threads. The C++ uses a process-wide global.
//! - A non-string entry of a domain or URL list pref is read as an empty
//!   string. `CanonicalizeDomainList` and the login URL list drop an empty
//!   entry. `GetURLAllowlistByPolicy` keeps it as an empty string.
//! - The C++ `CHECK`s in `IndexedDBExternalObject` become `assert!` calls,
//!   which panic in the same cases.
//! - `IsSafeBrowsingExtensionControlled` returns `false` when the pref is
//!   not registered.
//!
//! The crate has no `unsafe` code and no `unwrap`, `expect` or `panic` on data
//! from the caller, other than the `assert!` calls described above.

pub mod hash_realtime_utils;
pub mod indexed_db_external_object;
pub mod indexed_db_value;
pub mod registry;
pub mod safe_browsing_prefs;
pub mod safebrowsing_constants;
#[cfg(test)]
mod test_support;
pub mod user_population;
