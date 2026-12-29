// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `components/autofill/core/common` that are the
//! logging of Autofill internals, its preferences, the validation of credit
//! card numbers, and two small data types.
//!
//! C++ files covered:
//!
//! - `components/autofill/core/common/autofill_internals/log_message.h` and
//!   `.cc` as [`autofill_internals::log_message`]
//! - `components/autofill/core/common/autofill_internals/logging_scope.h` and
//!   `.cc` as [`autofill_internals::logging_scope`]
//! - `components/autofill/core/common/autofill_prefs.h` and `.cc` as
//!   [`autofill_prefs`]
//! - `components/autofill/core/common/credit_card_number_validation.h` and
//!   `.cc` as [`credit_card_number_validation`]
//! - `components/autofill/core/common/email_verification_params.h` and `.cc`
//!   as [`email_verification_params`]
//! - `components/autofill/core/common/password_form_generation_data.h` as
//!   [`password_form_generation_data`]
//!
//! ## Not ported
//!
//! - The constants and functions that the C++ compiles only for Android:
//!   the facilitated payments and Android autofill preferences, the
//!   `kAutofillCreditCardFidoAuthOfferCheckboxState` preference, and the
//!   automotive check in `SetPaymentMethodsMandatoryReauthEnabled`. The
//!   functions of facilitated payments that the C++ also defines off Android
//!   are here, with the same results as in the C++ on Linux. See
//!   [`autofill_prefs`].
//! - The `form_renderer_id` field of `PasswordFormGenerationData`, which the C++
//!   has only for iOS.
//! - The iOS branch of the mandatory reauth preference.
//!
//! ## Tests not ported
//!
//! No tests of the C++ files are left out. Every `TEST` and `TEST_P` of the
//! four unit test files is in the `tests` module of its Rust file.
//!
//! ## Differences from the C++
//!
//! - ICU is not in the standard library. [`credit_card_number_validation`]
//!   takes a [`CardNumberIcu`], which is a `RegexEngine` with three
//!   character property calls. Every function that uses ICU takes it as its
//!   first argument. `GetCardNetwork` matches the Elo pattern with the
//!   engine, and `IsValidCreditCardNumber`, `HasCorrectCreditCardNumberLength`
//!   and `GetFormattedCardNumberForDisplay` depend on that. The tests use a
//!   small matcher for the syntax of that pattern, and a table of the
//!   character properties of the code points in the tests.
//! - Functions that read a feature flag take a `FeatureList` argument, and
//!   [`set_autofill_profile_enabled`] records into a `Histograms` argument.
//!   The C++ reads the global feature list and records into the global
//!   histograms.
//! - [`register_profile_prefs`] takes a [`ProfilePrefRegistry`]. It is
//!   implemented for the syncable registry, the simple registry and the
//!   registry of a `PrefService`.
//! - The C++ conditions that name Chrome OS are selected with the `chromeos`
//!   feature of this crate. Without it (the default) the Linux side is built:
//!   the Chrome OS preferences (`autofill_ai.reauth_before_viewing_sensitive_data`,
//!   `payment_methods_mandatory_reauth` and its promo counter) are not
//!   registered, and the functions that read or write them return `false` or
//!   do nothing, as the C++ Linux build does. With `--features chromeos` they
//!   are registered and used. The functions `IsAutofillAiReauthBeforeFillingEnabled`,
//!   `SetAutofillAiReauthBeforeFillingEnabled`, `IsPaymentMethodsMandatoryReauthEnabled`,
//!   `SetPaymentMethodsMandatoryReauthEnabled`,
//!   `IsPaymentMethodsMandatoryReauthSetExplicitly`,
//!   `IsPaymentMethodsMandatoryReauthPromoShownCounterBelowMaxCap` and
//!   `IncrementPaymentMethodsMandatoryReauthPromoShownCounter` differ between
//!   the two sides. The Chrome OS side is tested only with
//!   `cargo test --features chromeos`.
//! - In `MigrateOffersAndLoyaltyCards`, a preference that is not found is
//!   treated as not user controlled and without a user setting. The preferences
//!   that this reads are registered by [`register_profile_prefs`].
//! - `Time::default` is the null time, as `base::Time()` is in the C++.

pub mod autofill_internals;
pub mod autofill_prefs;
pub mod credit_card_number_validation;
pub mod email_verification_params;
pub mod password_form_generation_data;

pub use autofill_prefs::{
    register_profile_prefs, set_autofill_profile_enabled, ProfilePrefRegistry,
};
pub use credit_card_number_validation::CardNumberIcu;
