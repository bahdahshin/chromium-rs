// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the variations limited-entropy and mobile scheduler code, the
//! autofill country names, OTP delivery policy and valuable data type
//! controller, and the trusted vault domain state handler and service.
//!
//! The C++ files covered:
//!
//! - `components/variations/limited_layer_entropy_cost_tracker.{h,cc}`
//! - `components/variations/service/limited_entropy_randomization.{h,cc}`
//! - `components/variations/variations_request_scheduler_mobile.{h,cc}`
//! - `components/autofill/core/browser/geo/country_names_for_locale.{h,cc}`
//! - `components/autofill/core/browser/integrators/one_time_tokens/otp_delivery_policy.{h,cc}`
//! - `components/autofill/core/browser/webdata/valuables/valuable_data_type_controller.{h,cc}`
//! - `components/trusted_vault/domain_state_handler_impl.{h,cc}`
//! - `components/trusted_vault/trusted_vault_service.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Nothing is left out. The crash reporting of the C++ (the crash keys and
//! `DumpWithoutCrashing()`) is ported as the traits `DumpWithoutCrashing` and
//! `InvalidationReport`, which the caller implements.
//!
//! ## Tests not ported
//!
//! None. Every `TEST`, `TEST_F` and `TEST_P` of the C++ unit tests of these
//! files is ported under the same name. `OtpDeliveryPolicyTest.Evaluate` is
//! a table of the same cases. `trusted_vault_service_unittest.cc` and
//! `valuable_data_type_controller_unittest.cc` are not in the tree.
//!
//! ## Differences from the C++
//!
//! - Histograms are injected as `chromium_base::metrics::Histograms`. The
//!   trusted vault hint histogram goes to the thread-local sink of
//!   `components_safe_browsing_s7::histograms`, which that crate uses for it.
//! - The seed rejection log is a `SeedRejectionLog`, which holds the
//!   histograms, a `chromium_base::token::Random` for the 0.1% sampling of
//!   `base::RandDouble()`, and the `DumpWithoutCrashing` trait. It keeps the
//!   crash keys that the C++ sets with `SCOPED_CRASH_KEY_*` while they are in
//!   scope, as `SeedRejection-<name>` pairs of strings. A number is written
//!   in its shortest round-trip form, as `base::NumberToString(double)` does.
//!   Rust prints very large and very small `f64` values without an exponent,
//!   so those two forms differ for them. The limits used are not that large.
//! - The tracker reports each invalidation through `InvalidationReport`,
//!   which the seed log implements with the crash keys in scope. The C++
//!   tracker calls `DumpWithoutCrashing()` on every invalidation.
//! - Callbacks are `Box<dyn FnOnce>`. Tasks, timers and the clock are the
//!   `chromium_base::task::TaskQueue`, whose timers are cancelled when the
//!   handler stops them or is dropped. The scheduler takes its clock as an
//!   `Rc<dyn Clock>`.
//! - The connection, the delegate and the storages are `Rc<RefCell<dyn
//!   Trait>>`. Each is borrowed for the length of one call into it. No borrow
//!   of the handler's own state is held across such a call. A connection or
//!   delegate that calls back into the same object while it runs would panic.
//! - ICU and the locale lookups are the `CountryNamesIcu` trait. The tests
//!   use a fake with a case and punctuation insensitive sort key and a small
//!   table of names, because the ICU data is not in the crate set.
//! - `TrustedVaultService` takes its Chrome Sync client as a non-optional
//!   `Box`, so the C++ `CHECK` for a null client has no counterpart.
//! - The `CHECK`s of `DomainStateHandlerImpl` are `assert!`s, which panic
//!   on the same violations.
//! - The domain state tests use an in-memory storage that implements the
//!   degraded recoverability and key storage traits. It keeps the semantics
//!   of `LocalDomainsStorage` that the tests use: `HasNonConstantKey` and
//!   `ClearDomainDataForUser`.
//! - The limited-entropy tests use the fixed client version `100.0.0.0`.
//!   The C++ tests use `version_info::GetVersion()`, which depends on the
//!   build.

pub mod country_names_for_locale;
pub mod domain_state_handler_impl;
pub mod limited_entropy_randomization;
pub mod limited_layer_entropy_cost_tracker;
pub mod otp_delivery_policy;
pub mod trusted_vault_service;
pub mod valuable_data_type_controller;
pub mod variations_request_scheduler_mobile;

#[cfg(test)]
mod test_prefs;
