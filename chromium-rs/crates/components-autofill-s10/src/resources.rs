// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The resource IDs that `credit_card.cc` uses. The C++ code passes the
//! generated `IDS_*` and `IDR_*` numbers to `l10n_util` and `ResourceBundle`.
//! The generated headers are not in the source tree, so the IDs are enum
//! variants here, named as in C++. The caller maps them to its own strings and
//! images through [`crate::credit_card::CreditCardDeps`].

/// The `IDS_*` string resources used by `credit_card.cc`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StringId {
    AutofillCcAmex,
    AutofillCcAmexShort,
    AutofillCcDiners,
    AutofillCcDiscover,
    AutofillCcElo,
    AutofillCcGeneric,
    AutofillCcJcb,
    AutofillCcMastercard,
    AutofillCcMir,
    AutofillCcTroy,
    AutofillCcUnionPay,
    AutofillCcVerve,
    AutofillCcVisa,
    AutofillCreditCardTwoLineLabelFromCardNumber,
    AutofillCreditCardTwoLineLabelFromName,
    AutofillCreditCardExpirationDateAbbr,
    AutofillCreditCardExpirationDateAbbrV2,
}

/// The `IDR_*` image resources used by `CreditCard::IconResourceId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageResourceId {
    AutofillMetadataCcAmexNew,
    AutofillMetadataCcDiners,
    AutofillMetadataCcDinersOld,
    AutofillMetadataCcDiscover,
    AutofillMetadataCcDiscoverOld,
    AutofillMetadataCcElo,
    AutofillMetadataCcEloOld,
    AutofillMetadataCcJcb,
    AutofillMetadataCcJcbOld,
    AutofillMetadataCcMastercard,
    AutofillMetadataCcMastercardOld,
    AutofillMetadataCcMir,
    AutofillMetadataCcMirOld,
    AutofillMetadataCcTroy,
    AutofillMetadataCcTroyOld,
    AutofillMetadataCcUnionpay,
    AutofillMetadataCcUnionpayOld,
    AutofillMetadataCcVerve,
    AutofillMetadataCcVerveOld,
    AutofillMetadataCcVisa,
    AutofillMetadataCcVisaOld,
    AutofillMetadataCcGeneric,
    AutofillMetadataCcGenericOld,
}
