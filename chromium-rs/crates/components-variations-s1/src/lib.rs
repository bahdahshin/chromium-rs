// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/variations` and of the
//! files of `components/crash/core/common` that the variations code uses, for
//! Linux and ChromeOS.
//!
//! ## State
//!
//! This crate has not been accepted, because 18 C++ tests of two files are not
//! ported.
//!
//! ## Files covered
//!
//! - `components/variations/pref_names.h`
//! - `components/variations/variations_switches.{h,cc}`
//! - `components/variations/hashing.{h,cc}`
//! - `components/variations/variations_murmur_hash.{h,cc}`
//! - `components/variations/entropy_provider.{h,cc}`
//! - `components/variations/client_filterable_state.{h,cc}`
//! - `components/variations/experiment_group_ids.{h,cc}`
//! - `components/variations/feature_list_creator/feature_list_creator_client.{h,cc}`
//! - `components/variations/feature_overrides.{h,cc}`
//! - `components/variations/metrics.{h,cc}`
//! - `components/variations/net/variations_flags.{h,cc}`
//! - `components/variations/platform_field_trials.h`
//! - `components/variations/variations_features.{h,cc}`
//! - `components/variations/seed_response.{h,cc}`
//! - `components/variations/service/google_groups_manager_prefs.h`
//! - `components/variations/sticky_activation_manager.{h,cc}`
//! - `components/variations/variations_client.h`
//! - `components/variations/variations_url_constants.{h,cc}`
//! - `components/crash/core/common/crash_keys.{h,cc}`
//! - `components/crash/core/common/shared_memory_user_stream_writer.{h,cc}`
//!
//! The headers that only declare constants or types are the `(file)` rows of
//! `PORTED.tsv`. Their items are in the modules above.
//!
//! ## Not ported
//!
//! - `components/crash/core/common/objc_zombie.h`: Apple only. Its functions
//!   are defined in an Objective-C file.
//! - `components/variations/feature_list_creator/feature_list_creator_client.h`:
//!   the methods are ported with associated types for the `FlagsState`,
//!   `FlagsStorage` and `MetricsServicesManager` types, which the embedder supplies.
//! - The Windows, Android, Apple and Fuchsia parts of the files above.
//! - The `NSObject` category in `objc_zombie.h`.
//!
//! ## Tests not ported
//!
//! - `components/variations/entropy_provider_unittest.cc`: the uniformity tests,
//!   `SHA1EntropyIsUniform` and `NormalizedMurmurHashEntropyIsUniform`, which need
//!   the real SHA-1 and the UUID and random generators, and the four
//!   `UseOneTimeRandomization*` tests, which need the field trial list.
//! - `components/variations/client_filterable_state_unittest.cc`: the Android
//!   tests, `GetCurrentPlatformRespectsAndroidDeviceInfo`, and the platform
//!   switch test for Android, which the Linux build does not run.
//! - `components/crash/core/common/crash_keys_unittest.cc`: `Switches` and
//!   `FilterFlags`. They check that the switches keep their command line order,
//!   and `CommandLine` here keeps no order.
//! - `components/variations/sticky_activation_manager_unittest.cc`.
//! - `components/crash/core/common/shared_memory_user_stream_writer_unittest.cc`.
//!
//! The tests of `hashing_unittest.cc`, `variations_murmur_hash_unittest.cc`,
//! `experiment_group_ids_unittest.cc` and the others listed in the test modules
//! of the files above are ported with the same inputs and expected values. The
//! SHA-1 tests answer SHA-1 from a table of digests, in `test_support.rs`.
//!
//! ## Differences from the C++
//!
//! - Names: the C++ `kName` constants are `NAME` constants without the `k`, and
//!   the C++ functions are snake case. C++ overloads that take an `Experiment`
//!   or a `Study` are two functions. `HasGoogleWebExperimentId` for an
//!   `Experiment` is `has_google_web_experiment_id_for_experiment`.
//! - SHA-1 and the other cryptography come from the caller, through
//!   `crypto_obsolete_s1::primitives::ObsoletePrimitives`. That covers
//!   `hashing`, `entropy_provider` and `sticky_activation_manager`.
//! - `base::FieldTrial::EntropyProvider` is the [`entropy_provider::EntropyProvider`]
//!   trait. The `base::Version` is `components_update_client_s1::version::Version`.
//!   The `base::SysInfo` calls are the [`client_filterable_state::SysInfo`] trait.
//! - Lazy `base::OnceCallback`s are boxed `FnOnce`s, run on first use.
//! - The UMA histograms are recorded in a `chromium_base::metrics::Histograms`
//!   that the caller passes in.
//! - The C++ `base::PassKey`, sequence checkers and `WeakPtr`s are not here. The
//!   field trial observer holds a `Weak` reference to the manager.
//!   `StickyActivationManager::start_monitoring` does not register the observer
//!   with a field trial list, since there is none. The caller registers it.
//! - `base::FieldTrial::ParseFieldTrialsString` is ported in part, for the trial
//!   and group names, in `sticky_activation_manager`.
//! - `DumpWithoutCrashing` for an invalid sticky pref is not ported.
//! - `base::FeatureList::RegisterExtraFeatureOverrides` is not in
//!   `chromium_base`. `FeatureOverrides` applies its overrides with `set_enabled`
//!   when it is dropped.
//! - `GetCurrentPlatform` returns the Linux platform when there is no
//!   `--fake-variations-platform` value: the build flags of ChromeOS cannot be
//!   read at run time.
//! - The crash keys are the Crashpad annotations, which Linux uses.
//!   `SetMetricsClientIdFromGUID` and `ClearMetricsClientId` do nothing, as the
//!   C++ does on Crashpad builds.
//! - `GetSwitchesCrashKeys` keeps the switches in name order, then the arguments,
//!   since `CommandLine` keeps no order. The C++ walks `argv`.
//! - The shared memory is a trait, `UserStreamRegion`, since mapping memory needs
//!   `unsafe` code. The caller supplies a region that the crash handler can read.

pub mod client_filterable_state;
pub mod crash_keys;
pub mod entropy_provider;
pub mod experiment_group_ids;
pub mod feature_list_creator_client;
pub mod feature_overrides;
pub mod google_groups_manager_prefs;
pub mod hashing;
pub mod metrics;
pub mod platform_field_trials;
pub mod pref_names;
pub mod seed_response;
pub mod shared_memory_user_stream_writer;
pub mod sticky_activation_manager;
pub mod variations_client;
pub mod variations_features;
pub mod variations_flags;
pub mod variations_murmur_hash;
pub mod variations_switches;
pub mod variations_url_constants;

#[cfg(test)]
mod test_support;
