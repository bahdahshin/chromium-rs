// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/variations` and of the
//! files of `components/crash/core/common` that the variations code uses, for
//! Linux and ChromeOS.
//!
//! ## State
//!
//! Every file of the slice has been compared with the C++. Every C++ test is
//! ported, except one that is compiled only for Android. The differences are
//! listed below.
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
//!   `ZombieEnable`, `ZombieDisable` and `GetZombieLockForTesting` are declared
//!   outside any Apple condition, and their definitions are in `objc_zombie.mm`,
//!   which is not in the source tree. The NSObject category is inside
//!   `BUILDFLAG(IS_APPLE)`.
//! - `components/variations/feature_list_creator/feature_list_creator_client.h`:
//!   the methods are ported with associated types for the `FlagsState`,
//!   `FlagsStorage` and `MetricsServicesManager` types, which the embedder supplies.
//! - The Windows, Android, Apple and Fuchsia parts of the files above.
//!
//! ## Tests not ported
//!
//! - `components/variations/client_filterable_state_unittest.cc`:
//!   `GetCurrentPlatformRespectsAndroidDeviceInfo`, which is compiled only for
//!   Android.
//!
//! The `Switches` and `FilterFlags` tests of `crash_keys_unittest.cc` are
//! ported with `set_switches_from_argv`, which takes the switches in order, as
//! the C++ does. `CommandLine` keeps its switches in a sorted map, so the
//! `set_switches_from_command_line` entry point cannot give the C++ order.
//!
//! The other tests of the files above are ported with the same inputs and expected
//! values. The uniformity tests of `entropy_provider_unittest.cc` draw their random
//! values from a seeded generator, not from the C++ random numbers, so a run is the
//! same every time. The SHA-1 tests of the other files answer SHA-1 from a table of
//! digests, in `test_support.rs`. The table holds SHA-1 digests of the exact inputs
//! that the tests use, and the fake returns nothing for any other input. The
//! uniformity tests use a reference SHA-1 implementation in `#[cfg(test)]`.
//!
//! The four `UseOneTimeRandomization*` tests of `entropy_provider_unittest.cc`
//! use `FakeFieldTrial`, in the tests of `entropy_provider`. It applies the group
//! choice rule of `base::FieldTrial` for one-time randomization (`AppendGroup`
//! and `GetGroupBoundaryValue`), with no list and no observers. The sticky
//! activation tests simulate a field trial's group finalization with a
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
//!   with a field trial list, since there is none. The caller registers it. The
//!   C++ observer posts the notification to the manager's sequence when the group
//!   is finalized on another thread. That path is not ported: the manager holds
//!   a `PrefService`, which is single-threaded here, so it stays on one thread.
//! - `base::FieldTrial::ParseFieldTrialsString` is `parse_field_trials_string` in
//!   `sticky_activation_manager`. It takes a `&str`, and it does not set the
//!   override type of the entries, which the sticky code does not use.
//! - `DumpWithoutCrashing` for an invalid sticky pref is not ported.
//! - `TrialActivationOnDifferentThread` and
//!   `DestroyConcurrentlyWithTrialActivationOnDifferentThread` run on the test
//!   thread. The C++ finalizes the trial on a thread pool thread. The manager holds
//!   an `Rc` and a `RefCell`, and `FieldTrialObserver` holds a `Weak` to it, so
//!   neither can be sent to another thread without changing the public types. The
//!   second test drops the manager before the notification, which is the order
//!   that the C++ test forces with a blocking observer.
//! - `base::FeatureList::RegisterExtraFeatureOverrides` is not in
//!   `chromium_base`. `FeatureOverrides` applies its overrides with `set_enabled`
//!   when it is dropped.
//! - The crash keys are the Crashpad annotations, which Linux uses.
//!   `SetMetricsClientIdFromGUID` and `ClearMetricsClientId` do nothing, as the
//!   C++ does on Crashpad builds.
//! - `set_switches_from_command_line` takes the switches in name order, then the
//!   arguments, since `CommandLine` keeps no order. `set_switches_from_argv` takes
//!   the switches in the order given, which is the C++ walk over `argv`.
//! - The printer keys are plain crash keys. The C++ uses `Tag::kArray`, which
//!   `components_crash_s1::crash_key::CrashKeyString` does not have.
//! - `ClientFilterableState::get_current_platform_for_build` and
//!   `get_hardware_class` take a [`client_filterable_state::BuildPlatform`],
//!   where the C++ uses preprocessor conditions. The Linux and the ChromeOS
//!   branches are both ported. The Windows, Apple, Android and Fuchsia branches
//!   are not.
//! - `hash_name` and the other name functions take `&str`. The field trial names
//!   come from the protobuf seed as UTF-8, so the C++ bytes that are not UTF-8
//!   cannot occur.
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
