// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/metrics`.
//!
//! Ported in full: `client_info.{h,cc}`, `metrics_pref_names.h` (the Android
//! preferences are left out), `birth_year_offset_state.{h,cc}` and
//! `metrics_provider.{h,cc}`. On Linux and ChromeOS, also
//! `clean_exit_beacon.{h,cc}`, `call_stacks/call_stack_profile_metrics_provider.{h,cc}`,
//! `call_stacks/call_stack_profile_metadata.{h,cc}`,
//! `call_stacks/call_stack_profile_collector.{h,cc}`,
//! `call_stacks/stack_sampling_recorder.{h,cc}` and
//! `child_histogram_fetcher_impl.{h,cc}`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every file has a port. These parts of them are left out or need the caller:
//!
//! - Windows and Apple code, marked `other-system` in `PORTED.tsv`: the Windows
//!   registry key and consistency check in `clean_exit_beacon.cc`, and the iOS
//!   in-place write path `WriteBeaconFileContentInPlace`. Only the temp-file
//!   write path is ported.
//! - The Mojo receivers are bound with `chromium_mojom`.
//!   [`call_stacks::call_stack_profile_collector::CallStackProfileCollector::create`]
//!   and [`child_histogram_fetcher_impl::ChildHistogramFetcherFactoryImpl::create`]
//!   serve their receiver until the remote end is dropped, as
//!   `MakeSelfOwnedReceiver` does. `CreateFetcher` needs a serializer factory,
//!   which the caller sets with `with_serializer_factory`. Without one, the
//!   request is refused and the pipe closes.
//! - The `StackSampledMetricsStatus` protobuf of `stack_sampling_recorder.cc`
//!   is in the `cros_system_api` tree, which is not in this tree. The caller
//!   supplies the encoding through the `StatusEncoder` trait.
//! - The Android preferences of `metrics_pref_names.h` (`kUsePostFREFixSamplingTrial`,
//!   `kStabilityLaunchCount`, `kStabilityPageLoadCount` and
//!   `kStabilityRendererLaunchCount`) are compiled only for Android, so they
//!   are left out.
//!
//! The `PORTED.tsv` file has one row for each function, with the reason for
//! each missing one.
//!
//! ## Tests not ported
//!
//! - `clean_exit_beacon_unittest.cc`: `WriteBeaconValuePreservesInodeAndTruncatesInPlace`
//!   and `WriteBeaconValueLogsFailureOnDirectory` are inside `#if BUILDFLAG(IS_IOS)`.
//!   So is `BeaconFileAndPlatformBeaconConsistencyTest`, whose test is
//!   `BeaconConsistency`. It uses the iOS user defaults. None of these compiles
//!   on Linux or ChromeOS, so they are not ported.
//! - `call_stacks/call_stack_profile_builder_unittest.cc` tests
//!   `CallStackProfileBuilder`, and `call_stacks/child_call_stack_profile_collector_unittest.cc`
//!   tests `ChildCallStackProfileCollector`. Their implementation files,
//!   `call_stacks/call_stack_profile_builder.cc` and
//!   `call_stacks/child_call_stack_profile_collector.cc`, are in no slice, so
//!   the tests are not ported.
//!
//! `birth_year_offset_state_unittest.cc`, `call_stacks/call_stack_profile_metrics_provider_unittest.cc`,
//! `call_stacks/call_stack_profile_metadata_unittest.cc` and
//! `call_stacks/stack_sampling_recorder_unittest.cc` are ported in full.
//! `clean_exit_beacon_unittest.cc` is ported except for the iOS tests above.
//!
//! ## Differences from the C++
//!
//! - `MetricsProvider` is a trait with default methods. The C++ `emitted_`
//!   member is read and written through [`metrics_provider::MetricsProvider::emitted`]
//!   and `set_emitted`, which every provider implements.
//! - `base::HistogramSnapshotManager` is not in any crate. The trait
//!   [`metrics_provider::HistogramSnapshotManager`] has no methods, since this
//!   crate only passes the manager on.
//! - `BirthYearOffsetState` borrows its `PrefService` instead of holding a raw
//!   pointer, so the pointer cannot be null.
//! - The random offset comes from [`chromium_base::token::SystemRandom`]
//!   (`base::RandIntInclusive`).
//! - The birth-year tests use an in-memory user store, copied from the test
//!   helpers of `components-prefs-s2`, which are not public. They also register
//!   the offset pref on the service's registry directly, because the
//!   `PrefRegistrySimple` that `register_prefs` takes cannot give up its
//!   `PrefRegistry`.
//! - Pref names are the C++ `k` constants without the `k`, in upper case.
//! - The C++ statics of the metrics provider (`PendingProfiles`,
//!   `ReceivedProfileCounter`, the interceptor callback) are fields of
//!   [`call_stacks::call_stack_profile_metrics_provider::ProfileStore`], which
//!   is passed explicitly, so that each test has its own state.
//! - `CallStackProfileMetricsProvider::GetSuccessfullyCollectedCounts` and the
//!   received-profile counts are kept on every platform, not only on ChromeOS.
//! - `ticks_now()` in `call_stacks/call_stack_profile_metrics_provider.rs` counts
//!   microseconds from the first call of the process and adds one, so that no
//!   reading is the null `TimeTicks`. Both sides of each comparison come from
//!   this function, so the offset does not change any result.
//! - `base::MetadataRecorder` is not in any crate. The `metadata_recorder`
//!   module has a trait and an `Item` for it, without the thread ID of the C++
//!   item.
//! - The stack sampling recorder runs on a thread that wakes once a second,
//!   not on `ThreadPool`. The lock is `std::fs::File::lock` (`flock`), the owner
//!   check reads the effective user from `/proc/self/status` (`geteuid()`), and
//!   the file is opened with `O_NOFOLLOW`. Off Linux the effective user is not
//!   known, so the recorder does not write there.
//! - The stack sampling output is encoded by the caller's `StatusEncoder`. The
//!   tests use a text encoding of the same counts.
//! - `base::GlobalHistogramAllocator` and `base::HistogramDeltaSerialization`
//!   are not in any crate. The traits `TrackingAllocator`, `AllocatorSetup` and
//!   `HistogramDeltaSerializer` stand in for them. The C++ `static` flags of
//!   the child histogram fetcher are fields, so they are per factory and per
//!   fetcher. The fetcher looks up the global allocator on each request, as the
//!   C++ does. Its debug counter of sent replies counts only when
//!   `debug_assertions` is on, as it does when `NDEBUG` is not defined.

pub mod birth_year_offset_state;
pub mod call_stacks;
pub mod child_histogram_fetcher_impl;
pub mod clean_exit_beacon;
pub mod client_info;
pub mod metrics_pref_names;
pub mod metrics_provider;
mod self_owned;

#[cfg(test)]
mod test_support;
