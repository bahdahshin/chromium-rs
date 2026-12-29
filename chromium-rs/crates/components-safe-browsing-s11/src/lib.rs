// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Safe Browsing V4 store, of the Safe Browsing settings
//! metrics, and of the external policy data fetcher.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/safe_browsing/core/browser/db/v4_store.h`
//! - `components/safe_browsing/core/browser/db/v4_store.cc`
//! - `components/safe_browsing/core/common/safe_browsing_settings_metrics.h`
//! - `components/safe_browsing/core/common/safe_browsing_settings_metrics.cc`
//! - `components/policy/core/common/cloud/external_policy_data_fetcher.h`
//! - `components/policy/core/common/cloud/external_policy_data_fetcher.cc`
//!
//! ## Not ported
//!
//! Nothing is left out of these files. The C++ functions are all here, with
//! these differences in the names: `V4Store::CollectStoreInfo` is the
//! `SbStore::collect_store_info` override, `operator<<` is the `Display` impl
//! of `V4Store` (it writes `debug_string`), and `Job::Cancel` is
//! `Job::cancel`.
//!
//! - The UMA histograms are recorded through `chromium_base::metrics`, as the
//!   other ported crates do.
//!
//! ## Tests not ported
//!
//! None. All 99 tests of `components/safe_browsing/core/browser/db/v4_store_unittest.cc`
//! are in `v4_store::tests`, with the same names and expected values, and all
//! 12 tests of `components/policy/core/common/cloud/external_policy_data_fetcher_unittest.cc`
//! are in `external_policy_data_fetcher_tests`.
//!
//! ## Differences from the C++
//!
//! - `safe_browsing_settings_metrics`: the user actions go to a per-thread list,
//!   read with `user_actions()`, in place of the `base::RecordAction` observers.
//! - `external_policy_data_fetcher`: the owner sequence is a
//!   `SequencedTaskRunner` and the job sequence is a `TaskQueue`, both on the
//!   calling thread. The job sequence is a `TaskQueue` because
//!   `SimpleURLLoader` needs one. `Job*` is a [`external_policy_data_fetcher::JobId`],
//!   and `ExternalPolicyDataFetcher::Result` is `FetchResult`.
//! - `CancelJob` posts the cancellation to the job queue, as in C++. The job is
//!   removed from the fetcher at once, and its loader is dropped when the
//!   posted task runs.
//! - `FetcherState` keeps the jobs in creation order.
//! - `v4_store`: the update time is the wall clock of the system, read with
//!   `std::time::SystemTime`. The C++ elapsed timers for the duration
//!   histograms measure thread time; these measure wall-clock time.
//! - `v4_store`: the client state is kept as the exact bytes of the server
//!   (`state_bytes`), and written and sent back as they are. The `&str`
//!   accessors (`state()`, and `SbStore::get_store_state`, which returns `&str`
//!   in `components-safe-browsing-s6`) read the same bytes with invalid UTF-8
//!   replaced, because that trait returns text. A caller that needs the exact
//!   bytes must read `state_bytes`.
//! - `v4_store`: `apply_update` runs the update on the calling thread and posts
//!   the callback to the runner, instead of a thread task runner.
//! - `v4_store`: `DeleteFile` deletes an empty directory as well as a file,
//!   without recursion, as the C++ `base::DeleteFile` does.
//! - `v4_store`: the histogram sink records only the name and the value
//!   (`chromium_base::metrics`). The C++ `UmaHistogramCustomCounts` calls pass a
//!   minimum of 1, the maximum and 50 buckets, and `UmaHistogramExactLinear`
//!   passes the enum maximum. These bucket arguments are not passed on, because
//!   the sink has no bucket layout. The samples are the same values as in C++.

pub mod external_policy_data_fetcher;
pub mod safe_browsing_settings_metrics;
pub mod v4_store;

#[cfg(test)]
mod external_policy_data_fetcher_tests;
