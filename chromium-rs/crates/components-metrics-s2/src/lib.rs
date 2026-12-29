// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/metrics`,
//! `components/metrics/structured`, `components/signin`, and
//! `components/feed`, for Linux and ChromeOS.
//!
//! ## C++ files covered
//!
//! - `components/metrics/delegating_provider.{h,cc}`: [`delegating_provider`].
//! - `components/metrics/metrics_scheduler.{h,cc}`: [`metrics_scheduler`].
//! - `components/metrics/metrics_rotation_scheduler.{h,cc}`:
//!   [`metrics_rotation_scheduler`].
//! - `components/metrics/structured/enums.h`: [`structured::enums`].
//! - `components/metrics/structured/event.{h,cc}`: [`structured::event`].
//! - `components/metrics/structured/structured_metrics_client.{h,cc}`:
//!   [`structured::structured_metrics_client`].
//! - `components/metrics/structured/structured_metrics_features.{h,cc}`:
//!   [`structured::structured_metrics_features`].
//! - `components/signin/core/browser/account_preview_data.{h,cc}`:
//!   [`account_preview_data`].
//! - `components/signin/core/browser/account_preview_data_service.{h,cc}`:
//!   [`account_preview_data_service`].
//! - `components/signin/internal/identity_manager/oauth_multilogin_token_response.{h,cc}`:
//!   [`oauth_multilogin_token_response`].
//! - `components/signin/public/base/device_id_helper.{h,cc}`: [`device_id_helper`].
//! - `components/signin/public/base/hybrid_encryption_key.{h,cc}`:
//!   [`hybrid_encryption_key`].
//! - `components/signin/public/base/persistent_repeating_timer.{h,cc}`:
//!   [`persistent_repeating_timer`].
//! - `components/signin/public/base/wait_for_network_callback_helper.{h,cc}`:
//!   [`wait_for_network_callback_helper`].
//! - `components/signin/public/identity_manager/signin_constants.h`:
//!   [`signin_constants`].
//! - `components/feed/core/common/pref_names.{h,cc}`: [`feed::core::common::pref_names`].
//! - `components/feed/core/shared_prefs/pref_names.{h,cc}`:
//!   [`feed::core::shared_prefs::pref_names`].
//! - `components/feed/core/v2/public/common_enums.{h,cc}`:
//!   [`feed::core::v2::public::common_enums`].
//! - `components/feed/core/v2/xsurface_datastore.{h,cc}`:
//!   [`feed::core::v2::xsurface_datastore`].
//!
//! `base/uuid.h` is not in any crate, so [`base_uuid`] has the part of it that
//! these files use.
//!
//! ## State
//!
//! Two files are not fully ported: `components/feed/core/common/pref_names.h`,
//! whose declaration `MigrateObsoleteProfilePrefsOct_2022` has no definition in
//! the source tree, and `components/signin/core/browser/account_preview_data_service.h`,
//! whose functions are for Android and iOS only.
//!
//! ## Not ported
//!
//! - `components/feed/core/common/pref_names.h`: `MigrateObsoleteProfilePrefsOct_2022`.
//!   It is declared but not defined in the source tree, so `PORTED.tsv` marks it
//!   `missing`.
//! - `components/metrics/structured/event.h` and `structured_metrics_client.h`:
//!   the `COMPONENT_EXPORT` macros and the Windows `dllexport` variants of
//!   `Get` and `Record`. The codegen'd builder classes of
//!   `structured_events.h` are not in the crates, since they are generated from XML.
//! - `components/signin/core/browser/account_preview_data_service.h`: the
//!   Android and iOS methods `GetPreferredAccountForSigninAsync` and
//!   `UpdateExternalAppAccount`, and the Android preference
//!   `kAccountPreviewExternalAppAccount` in `RegisterProfilePrefs`.
//! - `components/feed/core/common/pref_names.h`: the iOS-only
//!   `kLastFetchHadLoggingEnabled` and the Android-only `kFeedPreviousWidescreenState`.
//!   The iOS-only and Android-only parts of `pref_names.cc` are left out with them.
//! - `components/feed/core/v2/public/common_enums.h`: the comments that mark
//!   deprecated enum values. The values are left out.
//! - `base::WallClockTimer` and `base::DefaultClock`: the persistent timer runs on
//!   the [`chromium_base::task::TaskQueue`] that it is given, and its wall clock is
//!   the `clock` argument or the queue's clock. The `base::PowerMonitor` observer
//!   of `WallClockTimer` is not ported: the owner calls
//!   [`persistent_repeating_timer::PersistentRepeatingTimer::on_resume`] when the
//!   device resumes.
//! - Logging: `DLOG(WARNING)` in `XsurfaceDatastoreSlice::RemoveDatastoreEntry`
//!   and `LOG` calls. They are left out.
//!
//! The `PORTED.tsv` file has one row for each function, with what each became.
//!
//! ## Tests not ported
//!
//! None. Every TEST of the C++ unit tests is ported. The C++ `SuspendAndResume` test
//! suspends through `base::PowerMonitor`; here the suspend is the wall clock
//! moving alone, and the resume is a call to `on_resume`.
//!
//! Ported: `components/feed/core/v2/xsurface_datastore_unittest.cc` (six tests),
//! `components/signin/public/base/device_id_helper_unittest.cc` (both its
//! non-ChromeOS and ChromeOS tests, eleven in all),
//! `components/signin/public/base/hybrid_encryption_key_unittest.cc` (five tests),
//! and `components/signin/public/base/persistent_repeating_timer_unittest.cc`
//! (the four `PersistentRepeatingTimerTest` fixture tests and
//! `PersistentRepeatingTimerStandaloneTest.SuspendAndResume`). The ChromeOS tests
//! take their `FeatureList` as an argument, as the C++ uses `ScopedFeatureList`.
//!
//! The hybrid encryption tests use a stand-in library, `FakeLib`, in place of
//! BoringSSL's X25519 and HPKE. The stand-in is not X25519 or HPKE: its public
//! key is the private key XORed with a constant, and its key agreement is XOR.
//! So the tests check what [`hybrid_encryption_key::HybridEncryptionKey`] does
//! around the library calls: the split of the ciphertext, the keyset layout and
//! the public key export. They are not compared with RFC 7748 or RFC 9180
//! vectors. The C++ export test compares the key with the key's own public key,
//! not with fixed bytes, so it needs no X25519 values.
//!
//! ## Differences from the C++
//!
//! - Classes that are subclassed in C++ are traits or are held in `Rc`.
//!   [`metrics_provider::MetricsProvider`] of `components-metrics-s1` is the
//!   trait that `DelegatingProvider` implements. `MetricsScheduler` takes a
//!   [`metrics_scheduler::TriggerGate`] in place of the overridden `TriggerTask()`.
//! - Timers are one-shot tasks on a [`chromium_base::task::TaskQueue`], which the
//!   scheduler, the persistent timer and the rotation scheduler take. Dropping
//!   the object cancels its task.
//! - Callbacks are `Box<dyn FnOnce>`, or `Rc<dyn Fn>` when they run more than
//!   once. `base::BarrierClosure` is a counter in `DelegatingProvider::async_init`.
//! - The global singletons (`StructuredMetricsClient::Get()`, the ChromeOS
//!   cached device id) are per thread, in `thread_local!`.
//! - `StructuredMetricsClient` holds its delegate with a `Weak` reference, not a
//!   raw pointer. A delegate that has been dropped is skipped. Its methods take
//!   `&self`, since the delegate is shared.
//! - The `base::SysInfo::Uptime()` of `StructuredMetricsClient::RecordEvent` is
//!   read from `/proc/uptime`. The C++ reads `TimeTicks::Now()`, the monotonic
//!   clock, which does not count a suspend; `/proc/uptime` does. Without that
//!   file the uptime is zero.
//! - Feature parameters are read from a `FeatureList` passed to each getter, not
//!   from a global list.
//! - `base::Uuid::GenerateRandomV4()` is in [`base_uuid`], and takes its random
//!   bits from the caller. `EventSequenceMetadata::new` and the signin-scoped
//!   device ids use `SystemRandom`, which is not a cryptographic source.
//! - `HybridEncryptionKey` takes its library as a type parameter, and its
//!   constructor takes an `Rc` to it. The C++ constructor takes no library
//!   because it uses BoringSSL. The C++ private test constructor, with its
//!   `CHECK_IS_TEST()`, is `HybridEncryptionKey::from_private_key_for_testing`,
//!   which is public and has no such check.
//! - `HybridEncryptionKey::export_public_key` and the other byte outputs return
//!   `Vec<u8>`: the keyset is a binary protocol buffer.
//! - `XsurfaceDatastoreAggregate` holds its sources as `Weak` references, and
//!   skips one that has been dropped. Its `find_entry` returns an owned copy, not
//!   a pointer. `get_all_entries` keeps the first value of a repeated key, as
//!   `std::map::insert` does.
//! - `AccountPreviewData::counts` is a `HashMap`. `RegisterProfilePrefs` of
//!   `AccountPreviewDataService` is a free function, so that the trait can be used
//!   as an object.
//! - `Event::add_metric` returns the same results as `Event::AddMetric`. The
//!   C++ `MetricValue::type` field is `metric_type`.
//! - `IdType`, `IdScope` and `Event::MetricType` have the same values as the C++
//!   enums.
//! - The pref names are the C++ strings, unchanged.

pub mod account_preview_data;
pub mod account_preview_data_service;
pub mod base_uuid;
pub mod delegating_provider;
pub mod device_id_helper;
pub mod feed;
pub mod hybrid_encryption_key;
pub mod metrics_rotation_scheduler;
pub mod metrics_scheduler;
pub mod oauth_multilogin_token_response;
pub mod persistent_repeating_timer;
pub mod signin_constants;
pub mod structured;
pub mod wait_for_network_callback_helper;

#[cfg(test)]
mod test_support;
