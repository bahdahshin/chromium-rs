// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/metrics`.
//!
//! Ported in full: `client_info.{h,cc}`, `metrics_pref_names.h` (the Android
//! preferences are left out), `birth_year_offset_state.{h,cc}` and
//! `metrics_provider.{h,cc}`.
//!
//! ## State
//!
//! This crate has not been accepted, because 12 of its 19 files are not
//! ported.
//!
//! ## Not ported
//!
//! - `call_stacks/call_stack_profile_metrics_provider.{h,cc}`
//! - `call_stacks/call_stack_profile_collector.{h,cc}`
//! - `call_stacks/call_stack_profile_metadata.{h,cc}`
//! - `call_stacks/stack_sampling_recorder.{h,cc}`
//! - `child_histogram_fetcher_impl.{h,cc}`
//! - `clean_exit_beacon.{h,cc}`
//!
//! The `PORTED.tsv` file has one row for each function, with the reason for
//! each missing one.
//!
//! ## Tests not ported
//!
//! - `call_stacks/call_stack_profile_metadata_unittest.cc`
//! - `call_stacks/call_stack_profile_metrics_provider_unittest.cc`
//! - `call_stacks/stack_sampling_recorder_unittest.cc`
//! - `clean_exit_beacon_unittest.cc`
//!
//! `birth_year_offset_state_unittest.cc` is ported in full.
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

pub mod birth_year_offset_state;
pub mod client_info;
pub mod metrics_pref_names;
pub mod metrics_provider;
