// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these Chromium files:
//!
//! - `components/autofill/core/browser/data_model/payments/iban.h` and `iban.cc`
//!   (module [`iban`]).
//! - `components/autofill/core/browser/payments/payments_autofill_client.h` and
//!   `.cc` (module [`payments_autofill_client`]).
//! - `components/autofill/core/browser/payments/payments_requests/payments_request.h`
//!   and `.cc` (module [`payments_request`]).
//! - `components/autofill/core/browser/webdata/autofill_sync_metadata_table.h`
//!   and `.cc` (module [`autofill_sync_metadata_table`]).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The members that exist only for Android or iOS: the bottom sheet bridges,
//!   the account name and expiration date fix flows (Android and iOS), the
//!   progress dialog and OTP dialog models of iOS, the card unmask prompt model
//!   of iOS, and the `nickname` field of `UserProvidedCardSaveAndFillDetails`
//!   on iOS. They are marked `other-system` in `PORTED.tsv`.
//! - `payments_autofill_client` names the classes of other slices as associated
//!   types of the trait. It does not port those classes.
//! - `autofill_sync_metadata_table` does not run the statements on SQLite. The
//!   database is the `third_party_api::sql::Database` trait, and the statements
//!   are its SQL text. The tests do not open a `WebDatabase`: they set the
//!   table up on the model described below.
//!
//! ## Tests not ported
//!
//! - `components/autofill/core/browser/data_model/payments/iban_unittest.cc`: all 27
//!   TESTs are ported in the tests of [`iban`].
//! - `components/autofill/core/browser/payments/payments_requests/payments_request_unittest.cc`:
//!   all 4 TESTs are ported in the tests of [`payments_request`]. The C++ tests
//!   use `CreateCardRequest`, which is in no crate, so they use a test request
//!   with the same overrides. `chrome_major_version` is compared with the value
//!   that the test request gives for the build, since no crate has
//!   `version_info::GetMajorVersionNumberAsInt()`.
//! - `components/autofill/core/browser/webdata/autofill_sync_metadata_table_unittest.cc`:
//!   all 5 TEST_P are ported in the tests of [`autofill_sync_metadata_table`], each
//!   for the 9 supported data types. The C++ tests run on SQLite. The tests here
//!   run on a model database that runs only the statements of the table, and
//!   fails any other statement. The model is not SQLite.
//!
//! ## Differences from the C++
//!
//! - `base::i18n::LanguageTag` is a BCP 47 tag given as `&str`.
//! - `PaymentsAutofillClient` and `PaymentsRequest` are traits. A C++ constructor
//!   check is a function that the implementor calls, and the C++ destructors are
//!   `Drop`.
//! - `UserProvidedCardSaveAndFillDetails` holds the fields of
//!   `UserProvidedCardDetails` in a field named `details`, not by inheritance.
//! - `SaveCreditCardOptions` is generic over the save card prompt offer type,
//!   and its builders take the options by value. A C++ default argument of a
//!   builder must be given by the caller.
//! - `PaymentsRequest::ClientType` is the Linux value. `GetChromeUserContextClientType`
//!   is the Linux branch of the C++ preprocessor chain.
//! - The trimming of the bin range parser uses the Unicode White_Space property
//!   of `str::trim`.
//! - `FromWebDatabase` gives the table as `&mut dyn WebDatabaseTable`, since a
//!   trait object cannot be cast back to its type. The table's own methods are
//!   on [`autofill_sync_metadata_table::AutofillSyncMetadataTable`].
//! - Without a database, the methods of the table return false.
//! - C++ `while (s.Step())` ignores a statement error, and so does the port.
//!   `GetDataTypeState` reads only the first row, as the C++ does.
//! - A C++ `sql::Transaction` is begun, and rolled back if a step or the commit
//!   fails. The port does the same explicitly.
//! - Serialized protocol messages are stored as blobs, and read as bytes whether
//!   the stored value is text or a blob.
//! - A storage key is written as text, since the API takes a `&str`. A storage
//!   key that is stored as a blob is read with U+FFFD for each byte sequence
//!   that is not UTF-8. The C++ keeps the bytes.
//! - The `Guid` and `InstrumentId` strong aliases are a `String` and an `i64` in
//!   [`iban::Identifier`].
//! - `Iban::IsValid` and `Iban::SetValue` take the ICU character classes as a
//!   [`components_autofill_s5::credit_card_number_validation::CardNumberIcu`]. The
//!   upper-casing uses the standard library's Unicode mapping, and whitespace is
//!   that of `char::is_whitespace`.
//! - The IBAN regular expression is matched by hand, with the same rules.
//! - `Iban::RecordAndLogUse` takes the logging call as a closure, because
//!   `LogDaysSinceLastIbanUse` is in no crate.
//! - `GetObfuscatedIban` of `payments_suggestion_generator_util.cc` is copied
//!   into [`iban`], since that file is in no crate.
//! - `Iban::compare` always returns -1, 0 or 1.
//! - `Iban::get_length_of_iban_country` for `kUnsupported` returns 0 and is a
//!   `debug_assert!` failure. The C++ code has `NOTREACHED` for this case.
//! - Random GUIDs in the tests are fixed strings.
//!
pub mod autofill_sync_metadata_table;
pub mod iban;
pub mod payments_autofill_client;
pub mod payments_request;
