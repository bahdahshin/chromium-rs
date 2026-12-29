// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/constants.h`: constants
//! specific to the payments Autofill used in the browser process.
//!
//! `kCvcFieldTypes` is a function, because a `DenseSet` cannot be built in a
//! `const`. `kPayLaterSuggestionTabIndex` uses the [`SuggestionTabIndex`]
//! type of this crate, which is the part of `suggestion.h` that is needed here.

use components_autofill_s4::field_types::FieldType;
use components_autofill_s4::field_types::FieldTypeSet;

use crate::suggestion_tab_index::SuggestionTabIndex;

// Credit card issuer ids. These are server-generated values that must be
// consistent between server and client.
pub const AMEX_CARD_ISSUER_ID: &str = "amex";
pub const ANZ_CARD_ISSUER_ID: &str = "anz";
pub const BMO_CARD_ISSUER_ID: &str = "bmo";
pub const CAPITAL_ONE_CARD_ISSUER_ID: &str = "capitalone";
pub const CHASE_CARD_ISSUER_ID: &str = "chase";
pub const CITI_CARD_ISSUER_ID: &str = "citi";
pub const DISCOVER_CARD_ISSUER_ID: &str = "discover";
pub const LLOYDS_CARD_ISSUER_ID: &str = "lloyds";
pub const MARQETA_CARD_ISSUER_ID: &str = "marqeta";
pub const NAB_CARD_ISSUER_ID: &str = "nab";
pub const NATWEST_CARD_ISSUER_ID: &str = "natwest";

// Bnpl issuer ids. These are server-generated values that must be
// consistent between server and client.
pub const BNPL_AFFIRM_ISSUER_ID: &str = "affirm";
pub const BNPL_ZIP_ISSUER_ID: &str = "zip";
pub const BNPL_AFTERPAY_ISSUER_ID: &str = "afterpay";
pub const BNPL_KLARNA_ISSUER_ID: &str = "klarna";

// Credit card benefit sources. These are server-generated values that must be
// consistent between server and client.
pub const AMEX_CARD_BENEFIT_SOURCE: &str = "amex";
pub const BMO_CARD_BENEFIT_SOURCE: &str = "bmo";
pub const CURINOS_CARD_BENEFIT_SOURCE: &str = "curinos";

// The urls to the static card art images used by Capital One cards.
pub const CAPITAL_ONE_CARD_ART_URL: &str =
    "https://www.gstatic.com/autofill/virtualcard/icon/capitalone.png";
pub const CAPITAL_ONE_LARGE_CARD_ART_URL: &str =
    "https://www.gstatic.com/autofill/virtualcard/icon/capitalone_40_24.png";

// The conversion multiplier to go from standard currency units to
// micro-currency units.
pub const MICROS_PER_DOLLAR: i64 = 1_000_000;

/// `kCvcFieldTypes`: the field types that are specified as the CVC field.
pub fn cvc_field_types() -> FieldTypeSet {
    FieldTypeSet::from_values([
        FieldType::CREDIT_CARD_VERIFICATION_CODE,
        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
    ])
}

// The diameter of the loading throbber used in dialogs.
pub const DIALOG_THROBBER_DIAMETER: i32 = 24;

/// The index of the tab that shows all Pay Later suggestions in the suggestion
/// bubble.
pub const PAY_LATER_SUGGESTION_TAB_INDEX: SuggestionTabIndex = SuggestionTabIndex(1);
