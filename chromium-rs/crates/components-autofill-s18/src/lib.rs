// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `components/autofill/core/browser`,
//! `components/autofill/core/common`, `url/mojom` and
//! `components/trusted_vault`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/autofill/core/browser/form_parsing/parse_frontier.h` and
//!   `.cc`: [`parse_frontier`]
//! - `components/autofill/core/browser/form_processing/optimization_guide_proto_util.h`
//!   and `.cc`: [`optimization_guide_proto_util`]
//! - `components/autofill/core/browser/metrics/payments/wallet_reminder_notice_metrics.h`
//!   and `.cc`: [`wallet_reminder_notice_metrics`]
//! - `components/autofill/core/browser/payments/payments_requests/create_bnpl_payment_instrument_request.h`
//!   and `.cc`: [`create_bnpl_payment_instrument_request`]
//! - `components/autofill/core/browser/payments/payments_requests/create_card_request.h`
//!   and `.cc`: [`create_card_request`]
//! - `components/autofill/core/browser/payments/payments_requests/get_bnpl_payment_instrument_for_fetching_vcn_request.h`
//!   and `.cc`: [`get_bnpl_payment_instrument_for_fetching_vcn_request`]
//! - `components/autofill/core/browser/payments/payments_requests/get_data_for_agent_request.h`
//!   and `.cc`: [`get_data_for_agent_request`]
//! - `components/autofill/core/browser/payments/payments_requests/get_details_for_enrollment_request.h`
//!   and `.cc`: [`get_details_for_enrollment_request`]
//! - `components/autofill/core/browser/payments/payments_requests/unmask_iban_request.h`
//!   and `.cc`: [`unmask_iban_request`]
//! - `components/autofill/core/browser/payments/payments_requests/update_bnpl_payment_instrument_request.h`
//!   and `.cc`: [`update_bnpl_payment_instrument_request`]
//! - `components/autofill/core/browser/payments/payments_requests/upload_iban_request.h`
//!   and `.cc`: [`upload_iban_request`]
//! - `components/autofill/core/common/autofill_data_validation.h` and `.cc`:
//!   [`autofill_data_validation`]
//! - `url/mojom/origin_mojom_traits.h` and `.cc`: [`origin_mojom_traits`]
//! - `components/trusted_vault/...` GPM PIN recovery factor implementation
//!   (`gpm_pin_recovery_factor_impl.h` and `.cc`): [`gpm_pin_recovery_factor_impl`]
//!
//! ## Not ported
//!
//! - The primary account and the connection parameters of
//!   `GpmPinRecoveryFactorImpl`. Its constructor takes only the key storage.
//! - The ICU message formatter used to format legal messages. The C++
//!   `LegalMessageLine::Parse` needs it. `GetDetailsForEnrollmentRequest` takes
//!   it as the `MessageFormat` trait from `components-autofill-s4`.
//! - The Mojo `StructTraits` machinery in `origin_mojom_traits`. Only the
//!   `Read` logic is ported, as [`origin_mojom_traits::read`].
//! - The `IsKnownEnumValue` check in `IsValidFormFieldData`. In Rust the enum
//!   values are closed, so the check is always true and is left out.
//! - The `DVLOG` debug logging in the request classes.
//! - The test helpers that the C++ unit tests use: `GetFormData`,
//!   `AutofillUnitTestEnvironment` and `test::GetCreditCard`. No crate provides
//!   them. The Rust tests build their own inputs instead.
//! - `ParseResponse` of `UploadIbanRequest`. The C++ version is
//!   `NOTIMPLEMENTED()` and does nothing, so the Rust version does nothing too.
//!
//! ## Tests not ported
//!
//! - `create_card_request_unittest.cc`: all eight tests are ported, with a fake
//!   `CreditCardDeps` in the test module of [`create_card_request`]. The fake
//!   profile holds the values of the C++ `test::GetFullProfile`, and the
//!   expected address is the C++ one. The card is built with fixed values: the
//!   C++ test uses the next month and year, the port uses 12 and 2030.
//! - Every other C++ unit test listed above is ported, with the same expected
//!   values where the C++ test does not depend on the omitted parts.
//! - `gpm_pin_recovery_factor_impl`: the C++ file has no unit test.
//!
//! ## Differences from the C++
//!
//! - Callbacks are boxed `FnOnce` values. `respond_to_delegate` takes the
//!   callback out of an `Option`, so a second call panics, where the C++
//!   `OnceCallback` would be null.
//! - `NOTREACHED()` becomes a panic. `CHECK()` becomes an `assert!`.
//! - The Chrome major version comes from the constructor. The C++ reads
//!   `version_info::GetMajorVersionNumberAsInt()`.
//! - JSON objects are `BTreeMap`s. Keys are written in sorted order, as they
//!   are in `base::DictValue`.
//! - `CreateCardRequest` takes the card number, the expiration month and year,
//!   the nickname and the name on the card from the `CreditCard` getters. It
//!   does not use `FormGroup::GetInfo`. The name is written as
//!   `cardholder_name` when it is non-empty, as `SetStringIfNotEmpty` does.
//! - The expiration fields are written only when they are non-zero. The C++
//!   writes them only when the formatted value parses as an integer.
//! - `UploadIbanRequest` keeps the low byte of each UTF-16 unit when it
//!   escapes the IBAN. `base::UTF16ToASCII` does the same for ASCII input.
//! - Strings that the C++ converts with `base::UTF16ToUTF8` are converted
//!   with `String::from_utf16_lossy`, which also replaces invalid units with
//!   U+FFFD.
//! - `ToFormDataProto` takes an `ObsoletePrimitives` implementation, which
//!   supplies the SHA-1 for the signatures.
//! - `ParseFrontier` holds references to the `FormFieldData` values, with a
//!   lifetime, where the C++ holds pointers.
//! - `GpmPinRecoveryFactorImpl` posts its callbacks to
//!   `components_trusted_vault_s3::trusted_vault_request::current_default_task_queue`,
//!   as `BindPostTaskToCurrentDefault` does. They run when that queue runs.
//!   `record_failed_attempt` returns `MAX_FAILED_ATTEMPTS`, as the C++ does.
//!   `reset_failed_attempts` is a no-op, as in the C++.

pub mod autofill_data_validation;
pub mod create_bnpl_payment_instrument_request;
pub mod create_card_request;
pub mod get_bnpl_payment_instrument_for_fetching_vcn_request;
pub mod get_data_for_agent_request;
pub mod get_details_for_enrollment_request;
pub mod gpm_pin_recovery_factor_impl;
pub mod optimization_guide_proto_util;
pub mod origin_mojom_traits;
pub mod parse_frontier;
pub mod unmask_iban_request;
pub mod update_bnpl_payment_instrument_request;
pub mod upload_iban_request;
pub mod wallet_reminder_notice_metrics;
