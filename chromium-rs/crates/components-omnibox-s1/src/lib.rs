// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/omnibox/browser`,
//! `components/omnibox/common` and `components/optimization_guide/core`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/omnibox/browser/in_memory_url_index_types.{h,cc}`:
//!   [`in_memory_url_index_types`]. ICU word breaks and lower-casing come from
//!   the `TextServices` trait of `third-party-api`.
//! - `components/omnibox/common/omnibox_features.{h,cc}`:
//!   [`omnibox_features`]. The features and parameters are `const` items. The
//!   platform values are chosen with `IS_ANDROID`, `IS_IOS` and `IS_CHROMEOS`.
//!   Enable the `chromeos` cargo feature for the ChromeOS values.
//! - `components/optimization_guide/core/access_token_helper.{h,cc}`:
//!   [`access_token_helper`].
//! - `components/optimization_guide/core/hints/optimization_metadata.{h,cc}`:
//!   [`optimization_metadata`].
//! - `components/optimization_guide/core/hints/optimization_guide_decision.{h,cc}`:
//!   [`optimization_guide_decision`].
//! - `components/optimization_guide/core/hints/store_update_data.{h,cc}`:
//!   [`store_update_data`].
//! - `components/optimization_guide/core/model_quality/model_quality_log_entry.{h,cc}`:
//!   [`model_quality_log_entry`].
//! - `components/optimization_guide/core/hints/optimization_guide_store.h`: only
//!   the key prefixes and the store entry types that `store_update_data` uses,
//!   in [`optimization_guide_store`]. The rest of the store is not ported.
//!
//! ## Not ported
//!
//! - `ModelQualityLogsUploaderService` (the network upload of the logs and the
//!   WebUI service). Only the three methods that `ModelQualityLogEntry` calls
//!   are a trait, [`model_quality_log_entry::ModelQualityLogsUploader`].
//! - `OptimizationGuideStore` (the database and its loading). Only its static
//!   key functions are ported, in [`optimization_guide_store`].
//! - `IdentityManager`. The token helper takes the calls it makes as the
//!   traits `TokenIdentityManager` and `IdentityManagerForPrimaryFetcher`.
//! - `base::trace_event::EstimateMemoryUsage`. The memory estimates are local.
//! - The Android JNI function of `omnibox_features.cc` and the features that are
//!   only defined for Android. They are only compiled for Android.
//! - The Windows, Apple and Fuchsia branches. None of the functions of these
//!   files is only for another system. The iOS values of the parameters are kept
//!   as a choice on `IS_IOS`, which is false in this crate, so they are not used
//!   here.
//!
//! ## Tests not ported
//!
//! No TEST or TEST_F of the four unit test files is left out. The 17 cases are
//! ported in the modules of the files they test:
//! `in_memory_url_index_types_unittest.cc` (StaticFunctions, OffsetsAndTermMatches),
//! `optimization_metadata_unittest.cc` (six cases),
//! `store_update_data_unittest.cc` (three cases), and
//! `model_quality_log_entry_unittest.cc` (six cases). The
//! `ModelQualityLogEntry` tests use a recording `ModelQualityLogsUploader`
//! instead of the network uploader, which is not ported. The C++ tests of
//! the uploader service are in another slice.
//!
//! ## Differences from the C++
//!
//! - Strings of UTF-16 code units are `Vec<u16>`, and `std::u16string::npos` is
//!   `usize::MAX`. Sets of strings are `BTreeSet`, flat maps are `BTreeMap`, and
//!   absl hash maps are `HashMap`.
//! - `std::sort` is not stable. `sort_matches` uses a stable sort. Matches with
//!   the same offset and length keep their input order.
//! - The memory estimates use the capacity times the size of the Rust type, and
//!   the lengths of the strings. They do not match the C++ allocation sizes.
//! - Callbacks are `Box<dyn FnOnce>`, and repeating callbacks are `Rc<dyn Fn>`.
//!   Tasks are posted to the `TaskQueue` that the caller passes in.
//! - `StoreUpdateData` takes one kind of update, a component or a fetched one,
//!   so the C++ check that exactly one time is set is not needed.
//! - `ModelQualityLogEntry::Drop` is the Rust destructor. The static `Drop` of
//!   C++ is `drop_entry`, which discards the logs. `Upload` is `upload`.
//! - The weak pointer to the uploader is `std::rc::Weak`, and it is upgraded
//!   when the entry is destroyed.
//! - The ICU word breaks and case folding come from `TextServices`. No real
//!   ICU is linked, and the tests use a fake one.
//! - `access_token_helper` keeps the token fetcher alive with an `Rc` that the
//!   completion callback holds, as the C++ callback owns the fetcher.

pub mod access_token_helper;
pub mod in_memory_url_index_types;
pub mod model_quality_log_entry;
pub mod omnibox_features;
pub mod optimization_guide_decision;
pub mod optimization_guide_store;
pub mod optimization_metadata;
pub mod store_update_data;
