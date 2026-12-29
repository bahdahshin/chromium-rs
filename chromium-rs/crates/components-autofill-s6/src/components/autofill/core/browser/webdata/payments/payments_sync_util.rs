// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/payments/payments_sync_util.h`
//! and `.cc`.

use chromium_proto::components::sync::protocol::autofill_specifics::{
    AutofillWalletSpecifics, AutofillWalletSpecifics_WalletInfoType,
};
use chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics;

/// `GetUnhashedClientTagFromAutofillWalletSpecifics`: the client tag before it
/// is hashed, for each type of wallet entry. Types that have no tag, and types
/// this build does not know, give an empty string.
pub fn get_unhashed_client_tag_from_autofill_wallet_specifics(
    specifics: &AutofillWalletSpecifics,
) -> String {
    let wallet_type = specifics.r#type();
    if wallet_type == AutofillWalletSpecifics_WalletInfoType::MASKED_CREDIT_CARD {
        specifics.masked_card().id().to_owned()
    } else if wallet_type == AutofillWalletSpecifics_WalletInfoType::POSTAL_ADDRESS {
        specifics.address().id().to_owned()
    } else if wallet_type == AutofillWalletSpecifics_WalletInfoType::CUSTOMER_DATA {
        specifics.customer_data().id().to_owned()
    } else if wallet_type == AutofillWalletSpecifics_WalletInfoType::CREDIT_CARD_CLOUD_TOKEN_DATA {
        specifics.cloud_token_data().instrument_token().to_owned()
    } else if wallet_type == AutofillWalletSpecifics_WalletInfoType::PAYMENT_INSTRUMENT {
        // Append a string to the instrument ID, since the same ID may be used for
        // a MASKED_CREDIT_CARD entry.
        format!(
            "payment_instrument:{}",
            specifics.payment_instrument().instrument_id()
        )
    } else if wallet_type
        == AutofillWalletSpecifics_WalletInfoType::PAYMENT_INSTRUMENT_CREATION_OPTION
    {
        // Append a string to the ID since the ID is randomly generated without
        // restrictions so it could be a duplicate ID of another type.
        format!(
            "payment_instrument_creation_option:{}",
            specifics.payment_instrument_creation_option().id()
        )
    } else {
        // MASKED_IBAN, UNKNOWN and any other value. The C++ logs a debug message
        // for UNKNOWN, which this port leaves out.
        String::new()
    }
}

/// `GetUnhashedClientTagFromAutofillValuableSpecifics`: the ID of a valuable.
pub fn get_unhashed_client_tag_from_autofill_valuable_specifics(
    specifics: &AutofillValuableSpecifics,
) -> String {
    specifics.id().to_owned()
}
