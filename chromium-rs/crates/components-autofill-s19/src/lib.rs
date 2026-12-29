// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the autofill slice `components-autofill-s19`.
//!
//! C++ files covered:
//!
//! - `components/autofill/core/browser/data_model/identity_credential/identity_credential.{h,cc}`
//! - `components/autofill/core/browser/filling/autofill_ai/select_date_matching.{h,cc}`
//! - `components/autofill/core/browser/integrators/one_time_tokens/otp_suggestion_dropdown_dispatcher.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/get_bnpl_payment_instrument_for_fetching_url_request.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/get_details_for_create_bnpl_payment_instrument_request.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/get_details_for_update_bnpl_payment_instrument_request.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/get_details_for_update_card_request.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/get_wallet_reminder_notice_request.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/record_legal_reminder_acknowledgment_request.{h,cc}`
//! - `components/autofill/core/browser/payments/payments_requests/update_card_request.{h,cc}`
//! - `components/policy/core/common/cloud/external_policy_data_updater.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `DVLOG` logging in `GetDetailsForUpdateCardRequest::GetRequestContent`.
//!
//! Every C++ function and every C++ unit test of the covered files is ported.
//! The 17 tests of `components/policy/core/common/cloud/external_policy_data_updater_unittest.cc`
//! are in `external_policy_data_updater_tests`.
//!
//! ## Tests not ported
//!
//! None. Each ported test has the name of its C++ test in snake case.
//!
//! ## Differences from the C++
//!
//! - The request types take `chrome_major_version` in their constructor. The C++
//!   code reads `version_info::GetMajorVersionNumberAsInt()`, and no crate has
//!   the build version. The tests pass 0.
//! - The legal messages are formatted through the `MessageFormat` trait of
//!   `components-autofill-s4`. The ICU formatter is not in any crate. The tests
//!   use a formatter that returns the pattern unchanged, because their templates
//!   have no placeholders.
//! - Callbacks are boxed `FnOnce` values. A callback runs once, and a second
//!   `respond_to_delegate` call panics, as the moved C++ callback would fail.
//! - `base::DictValue` is `chromium_base::value::Dict`, which is ordered by key,
//!   as the C++ dictionary is. Strings that hold binary data are `Vec<u8>`.
//!   `std::u16string` is `Vec<u16>`.
//! - `DatePartRange` borrows its options and has no `STACK_ALLOCATED` check.
//! - `base::flat_map` is a `BTreeMap`, which iterates in key order as the C++
//!   does.
//! - `RetryPendingTriggers()` passes the dispatcher to its callback. The C++
//!   callback calls back into the same object, and Rust does not allow a second
//!   borrow, so the callback receives `&mut` to the dispatcher.
//! - `base::UTF16ToASCII` keeps the low byte of each code unit, as the release
//!   build of the C++ does.
//! - `IdentityCredential` derives `Clone`, `Default` and `PartialEq`, which are
//!   the defaulted operators of the C++ class.
//! - `external_policy_data_updater`: the updater is generic over
//!   [`external_policy_data_updater::FetcherBackend`]. `ExternalPolicyDataFetcher`
//!   implements it. Its job identifier is an associated type, because the
//!   fetcher keeps `JobId` private. The tests use a fake fetcher, which gives
//!   each URL the `FetchResult` of the fetcher. The mapping of HTTP statuses
//!   and network errors to results is tested in `components-safe-browsing-s11`.
//! - `external_policy_data_updater`: the SHA-256 is the `Primitives` passed to
//!   `ExternalPolicyDataUpdater::new`, since the C++ `crypto::hash::Sha256` has
//!   no Rust counterpart here. The task runner is a `DelayedTaskRunner`, which
//!   `TaskQueue` implements. The C++ `DCHECK`s on the current sequence are not
//!   made.
//! - `external_policy_data_updater`: the hash is the raw digest, as `Vec<u8>`.
//!   `Request::default()` sets `max_size` to 0. The C++ default constructor
//!   leaves it uninitialized.
//! - `external_policy_data_updater`: the callback is an `Rc<dyn Fn(&[u8]) -> bool>`
//!   that is passed by value. A job is kept alive while its callback runs. If the
//!   callback starts a new fetch for the same key, the success path removes the
//!   map entry only when it still holds the finished job. The C++ removes the entry
//!   by key in that case.
//! - `external_policy_data_updater`: a negative `max_size` reaches the fetcher,
//!   whose `start_job` asserts that the size is not negative, so the fetch panics.

pub mod external_policy_data_updater;
pub mod get_bnpl_payment_instrument_for_fetching_url_request;
pub mod get_details_for_create_bnpl_payment_instrument_request;
pub mod get_details_for_update_bnpl_payment_instrument_request;
pub mod get_details_for_update_card_request;
pub mod get_wallet_reminder_notice_request;
pub mod identity_credential;
pub mod otp_suggestion_dropdown_dispatcher;
pub mod record_legal_reminder_acknowledgment_request;
pub mod select_date_matching;
pub mod update_card_request;

#[cfg(test)]
mod external_policy_data_updater_tests;
