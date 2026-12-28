// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash/components/system` and
//! `components/variations`, for Linux and ChromeOS.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `chromeos/ash/components/system/statistics_provider_impl.{h,cc}`:
//!   [`statistics_provider_impl`]. The class `StatisticsProviderImpl` implements
//!   the trait `StatisticsProvider` of `chromeos-ash-s15`.
//! - `components/variations/variations_request_scheduler.{h,cc}`:
//!   [`variations_request_scheduler`].
//! - `components/variations/variations_ids_provider.{h,cc}`:
//!   [`variations_ids_provider`].
//!
//! ## Not ported
//!
//! - `components/variations/variations_request_scheduler_mobile.{h,cc}`: the
//!   mobile subclass, for Android and iOS.
//! - The `#if` branches for Android, iOS and other systems.
//! - The `LOG`, `VLOG` and `DVLOG` calls: logging is left out.
//!
//! ## Tests not ported
//!
//! None. Every C++ test of the files covered is ported:
//!
//! - `variations_request_scheduler_unittest.cc`: ported.
//! - `variations_ids_provider_unittest.cc`: all 16 `TEST_F` are ported, in
//!   `variations_ids_provider_tests`.
//! - `statistics_provider_impl_unittest.cc`: all 23 `TEST_F` are ported, in
//!   `statistics_provider_impl_tests`. One more test checks the loading state.
//!
//! ## Differences from the C++
//!
//! - The timers of the request scheduler are tasks on a `TaskQueue` that the
//!   caller gives, instead of the timers of `base`.
//! - The process state that the C++ reads from `ForCurrentProcess()`
//!   (command line, feature list, histograms, whether the device runs on
//!   ChromeOS) and the field trial parameters are per thread, in [`process`] and
//!   [`field_trial`].
//! - The provider of `VariationsIdsProvider` is per thread, and its methods
//!   take `&self`. The C++ lock is not needed on one thread.
//! - `FieldTrialList` is taken as the trait [`variations_ids_provider::FieldTrialSource`].
//! - `StatisticsProviderImpl` loads the statistics on the calling thread, inside
//!   `start_loading_machine_statistics`, and not on a background sequence. The
//!   callbacks that wait for the load run before that call returns. A callback
//!   scheduled after the load runs at once, where the C++ posts it.
//! - There is no `base::FilePathWatcher` in `std`. The two watched files are
//!   checked when the statistics are read: a change of their length or
//!   modification time runs the reload that the C++ watcher callback runs
//!   (`OnVpdChange` and the updated hardware class). A VPD cache file that is
//!   created or removed does not reload the VPD, as in C++. The C++ reacts to
//!   the event instead, so a change is seen at the next read.
//! - The strings that `GetMachineStatistic` returns are interned, which keeps
//!   each distinct value for the life of the thread. The trait returns a `&str`
//!   that lives as long as the provider, which needs this.
//! - The output of the tools and the files that are read is UTF-8. Bytes that
//!   are not UTF-8 are replaced with U+FFFD.
//! - The exit code of a tool that is killed by a signal is not a clean exit, as in
//!   `GetAppOutput`. The `GetAppOutputWithExitCode` case of the C++ then fails the
//!   same way.
//! - The commands of the statistics sources are argument lists
//!   ([`statistics_provider_impl::ToolCommand`]), not `base::CommandLine`:
//!   `base::CommandLine` splits the arguments that look like switches from the
//!   others, and a tool is run with `-c`.
//! - The `ScopedChromeOSVersionInfo` of the C++ tests is
//!   [`process::set_running_on_chromeos`].
//! - In `variations_ids_provider_tests`, the `FieldTrialList` of the tests is a
//!   fake that creates trials with one group each, and that calls
//!   `on_field_trial_group_finalized` on activation. `ScopedVariationsIdsProvider`
//!   and the trial helpers of `variations_test_utils` are in that module too. The
//!   `FieldTrialSource` trait is not changed for them. The `ObsoletePrimitives`
//!   of the tests take SHA-1 from `crypto_s1::reference`.
//! - In `get_client_data_headers_feature_trial_activated_without_deadlock` the
//!   feature is enabled in the feature list, where the C++ enables it with a
//!   field trial override. The trial is activated by the test, as checking the
//!   feature does in C++. On one thread the lock order cannot deadlock.

pub mod field_trial;
pub mod process;
pub mod statistics_provider_impl;
#[cfg(test)]
mod statistics_provider_impl_tests;
pub mod variations_ids_provider;
#[cfg(test)]
mod variations_ids_provider_tests;
pub mod variations_request_scheduler;
