// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/contextual_tasks`,
//! `components/autofill`, and other components of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! Fully ported, with their unit tests where the slice has them:
//!
//! - `components/contextual_tasks/public/host_override.h`, `host_override.cc`
//!   and `host_override_unittest.cc` (in `host_override`)
//! - `components/contextual_tasks/public/prefs.h`, `prefs.cc` and
//!   `prefs_unittest.cc` (in `prefs`)
//! - `components/contextual_tasks/internal/ai_thread_sync_bridge.h`,
//!   `ai_thread_sync_bridge.cc` and `ai_thread_sync_bridge_unittest.cc` (in
//!   `ai_thread_sync_bridge`, with `ai_thread_entity` for the proto it uses)
//! - `components/value_store/quota_enforcer.h`, `quota_enforcer.cc` and
//!   `quota_enforcer_unittest.cc` (in `quota_enforcer`)
//! - `components/mirroring/service/simulated_network_link.h`,
//!   `simulated_network_link.cc` and `simulated_network_link_unittest.cc` (in
//!   `simulated_network_link`)
//! - `components/autofill/core/browser/ui/autofill_tapjacking_protector.h`,
//!   `autofill_tapjacking_protector.cc` (in `autofill_tapjacking_protector`)
//! - `components/autofill/core/browser/ui/payments/save_payment_method_and_virtual_card_enroll_confirmation_ui_params.h`,
//!   `.cc` and `_unittest.cc` (in `save_payment_method_and_virtual_card_enroll_confirmation_ui_params`)
//!
//! - `components/download/internal/background_service/driver_entry.h`, `.cc`
//!   (in `driver_entry`)
//! - `components/download/internal/background_service/model_stats.h`, `.cc`
//!   (in `model_stats`)
//! - `components/download/network/network_status_listener_impl.h`, `.cc` (in
//!   `network_status_listener_impl`)
//! - `components/download/public/background_service/logger.h` (in `logger`)
//! - `components/autofill/core/browser/ui/payments/card_unmask_authentication_selection_dialog_controller.h`
//!   (in `card_unmask_authentication_selection_dialog_controller`)
//! - `components/autofill/core/browser/ui/payments/save_and_fill_dialog_controller.h`
//!   (in `save_and_fill_dialog_controller`)
//!
//! ## Not ported
//!
//! - `components/download/internal/common/rate_estimator.cc`: `RateEstimator`
//!   is ported in `components-download-s2` (`rate_estimator`), and its one
//!   unit test is there too.
//!
//! ## Tests not ported
//!
//! The unit tests of these files are not ported yet:
//!
//! - `components/download/internal/common/rate_estimator_unittest.cc` (its
//!   test is in `components-download-s2`, with the class)
//!
//! ## Differences from the C++
//!
//! - `HostOverride::ToString` is `to_string_form`, because `to_string` is the
//!   name of the trait method of `Display`.
//! - `read_site_exclusions_from_prefs` returns a copy of the dictionary, not a
//!   reference into the pref service.
//! - The tests of `prefs` use `f64` milliseconds in place of `base::Time`, and
//!   an in-memory user store in place of `TestingPrefServiceSimple`.
//! - The text of the UI strings is `Vec<u16>`, as `std::u16string`. The
//!   `IDS_*` resource ids are the variants of `StringId`, and the text comes
//!   from a `UiStrings` trait. The tests of the enrollment parameters use a
//!   fake that returns the id name, so they check which id is used.
//! - The feature flag `kAutofillEnableWalletBrandingV2` is read from the
//!   `FeatureList` that the caller passes in, not from a global.
//! - `AutofillTapjackingProtector` is a trait, since its only method is pure
//!   virtual. Its `show` takes `&self`, where the C++ method is not const.
//! - `AiThreadSyncBridge` takes its store through the local
//!   `AiThreadDataStore` trait, because the `WriteBatch` of
//!   `components-sync-s5` has no methods to call. Store callbacks are queued
//!   and run by `pump()`, so the processor is never called from inside a store
//!   call. Observers are held as `Weak` pointers.
//! - `QuotaEnforcer::calculate_usage` returns the list of items instead of
//!   filling a callback, and the feature flag is read from the backend.
//! - `SimulatedNetworkLink` shares its stats and deliver callback with the
//!   posted deliveries through `Rc<RefCell<_>>`, so `stats()` returns a `Ref`.

pub mod ai_thread_entity;
pub mod ai_thread_sync_bridge;
pub mod autofill_tapjacking_protector;
pub mod card_unmask_authentication_selection_dialog_controller;
pub mod driver_entry;
pub mod host_override;
pub mod logger;
pub mod model_stats;
pub mod network_status_listener_impl;
pub mod prefs;
pub mod quota_enforcer;
pub mod save_and_fill_dialog_controller;
pub mod save_payment_method_and_virtual_card_enroll_confirmation_ui_params;
pub mod simulated_network_link;

#[cfg(test)]
mod ai_thread_sync_bridge_tests;

#[cfg(test)]
mod quota_enforcer_tests;

#[cfg(test)]
mod simulated_network_link_tests;
