// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/variations` and of the
//! files of `components/crash/core/common` that the variations code uses, for
//! Linux and ChromeOS.
//!
//! ## State
//!
//! This crate has not been accepted, because not every file was compared with
//! the C++ line by line, and five C++ tests on field trials and threads are
//! not ported.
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
//!   `ZombieEnable` and `ZombieDisable` are declared outside any Apple condition,
//!   and their definitions are in `objc_zombie.mm`, which is not in the source
//!   tree. The NSObject category is inside `BUILDFLAG(IS_APPLE)`.
//! - `components/variations/feature_list_creator/feature_list_creator_client.h`:
//!   the methods are ported with associated types for the `FlagsState`,
//!   `FlagsStorage` and `MetricsServicesManager` types, which the embedder supplies.
//! - The Windows, Android, Apple and Fuchsia parts of the files above.
//!
//! ## Tests not ported
//!
//! - `components/variations/entropy_provider_unittest.cc`: the three
//!   `UseOneTimeRandomization*` tests. They create trials with
//!   `base::FieldTrialList::FactoryGetFieldTrial`, append groups and read the
//!   group names that `base::FieldTrial` picks. The entropy providers they pass in
//!   are the only part of this crate that they use, and those providers are
//!   tested by the other entropy tests. No crate has `base::FieldTrial`.
//! - `components/variations/client_filterable_state_unittest.cc`:
//!   `GetCurrentPlatformRespectsAndroidDeviceInfo`, which is compiled only for
//!   Android.
//! - `components/crash/core/common/crash_keys_unittest.cc`: `Switches` and
//!   `FilterFlags`. They check that the switches keep their command line order,
//!   and `CommandLine` here keeps no order (it stores them in a sorted map).
//! - `components/variations/sticky_activation_manager_unittest.cc`:
//!   `TrialActivationOnDifferentThread` and
//!   `DestroyConcurrentlyWithTrialActivationOnDifferentThread`. They finalize a
//!   trial on a thread pool thread. The manager holds an `Rc` and a `RefCell`, so
//!   it is not `Send`, and this port keeps it on one thread.
//!
//! The other tests of the files above are ported with the same inputs and expected
//! values. The uniformity tests of `entropy_provider_unittest.cc` draw their random
//! values from a seeded generator, not from the C++ random numbers, so a run is the
//! same every time. The SHA-1 tests of the other files answer SHA-1 from a table of
//! digests, in `test_support.rs`. The table holds SHA-1 digests of the exact inputs
//! that the tests use, and the fake returns nothing for any other input. The
//! uniformity tests use a reference SHA-1 implementation in `#[cfg(test)]`. The
//! sticky activation tests simulate a field trial's group finalization with a
//! `FakeTrial`, which calls the observer, since the crates have no field trial
//! list.
//!
//! The six tests of `shared_memory_user_stream_writer_unittest.cc` are ported
//! with a `FakeRegion`. The writer and the test share its storage, and the header
//! and slot words are atomics, as in the shared memory. The payload bytes are a
//! separate buffer, so no byte is seen through both views.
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
//!   The writer changes the header words, the generation and the payload size
//!   with atomic stores, not plain writes. The crash handler reads them the same
//!   way, and the generation still orders the payload before the active slot.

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
