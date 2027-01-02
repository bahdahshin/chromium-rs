// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/actor/actor_critical_action_util.{h,cc}`.

use components_autofill_s4::field_types::FieldTypeGroup;
use components_autofill_s7::actor_form_filling_types::ActorFormFillingRequestedData;
use components_critical_actions_s1::critical_action_types::{ActionType, FormFillType};

/// Maps a filled field's group to a contact info or card details attribute.
/// Returns `None` for groups that are not logged as form fills, including
/// IBAN, loyalty card and Enhanced Autofill, which are not supported yet.
pub fn to_form_fill_type(group: FieldTypeGroup) -> Option<FormFillType> {
    match group {
        FieldTypeGroup::Address | FieldTypeGroup::Company => Some(FormFillType::Address),
        FieldTypeGroup::Name => Some(FormFillType::Name),
        FieldTypeGroup::Email => Some(FormFillType::Email),
        FieldTypeGroup::Phone => Some(FormFillType::Phone),
        FieldTypeGroup::CreditCard | FieldTypeGroup::StandaloneCvcField => {
            Some(FormFillType::CreditCard)
        }
        // Not supported yet.
        FieldTypeGroup::Iban | FieldTypeGroup::LoyaltyCard | FieldTypeGroup::AutofillAi => None,
        FieldTypeGroup::NoGroup
        | FieldTypeGroup::PasswordField
        | FieldTypeGroup::UsernameField
        | FieldTypeGroup::Transaction
        | FieldTypeGroup::Unfillable
        | FieldTypeGroup::OneTimePassword => None,
    }
}

/// Maps the data requested by the actor to its form fill action group
/// (`ActionType::FormFillContactInfo` or `ActionType::FormFillPayments`).
/// Returns `None` for `ActorFormFillingRequestedData::Unknown`.
///
/// Intentionally maps only to the group (not `FormFillType`), since requested
/// data does not determine which fields are actually filled.
pub fn to_form_fill_action_group(data: ActorFormFillingRequestedData) -> Option<ActionType> {
    match data {
        ActorFormFillingRequestedData::Address
        | ActorFormFillingRequestedData::ShippingAddress
        | ActorFormFillingRequestedData::BillingAddress
        | ActorFormFillingRequestedData::HomeAddress
        | ActorFormFillingRequestedData::WorkAddress
        | ActorFormFillingRequestedData::ContactInformation => {
            Some(ActionType::FormFillContactInfo)
        }
        ActorFormFillingRequestedData::CreditCard => Some(ActionType::FormFillPayments),
        ActorFormFillingRequestedData::Unknown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_type_groups() {
        assert_eq!(
            to_form_fill_type(FieldTypeGroup::Address),
            Some(FormFillType::Address)
        );
        assert_eq!(
            to_form_fill_type(FieldTypeGroup::Company),
            Some(FormFillType::Address)
        );
        assert_eq!(
            to_form_fill_type(FieldTypeGroup::Name),
            Some(FormFillType::Name)
        );
        assert_eq!(
            to_form_fill_type(FieldTypeGroup::Email),
            Some(FormFillType::Email)
        );
        assert_eq!(
            to_form_fill_type(FieldTypeGroup::Phone),
            Some(FormFillType::Phone)
        );
        assert_eq!(
            to_form_fill_type(FieldTypeGroup::CreditCard),
            Some(FormFillType::CreditCard)
        );
        assert_eq!(
            to_form_fill_type(FieldTypeGroup::StandaloneCvcField),
            Some(FormFillType::CreditCard)
        );
        // Not supported by the agent yet.
        assert_eq!(to_form_fill_type(FieldTypeGroup::Iban), None);
        assert_eq!(to_form_fill_type(FieldTypeGroup::LoyaltyCard), None);
        assert_eq!(to_form_fill_type(FieldTypeGroup::AutofillAi), None);
        // Covered by other action types or not user data.
        assert_eq!(to_form_fill_type(FieldTypeGroup::PasswordField), None);
        assert_eq!(to_form_fill_type(FieldTypeGroup::OneTimePassword), None);
        assert_eq!(to_form_fill_type(FieldTypeGroup::NoGroup), None);
    }

    #[test]
    fn actor_requested_data_action_groups() {
        for data in [
            ActorFormFillingRequestedData::Address,
            ActorFormFillingRequestedData::ShippingAddress,
            ActorFormFillingRequestedData::BillingAddress,
            ActorFormFillingRequestedData::HomeAddress,
            ActorFormFillingRequestedData::WorkAddress,
            ActorFormFillingRequestedData::ContactInformation,
        ] {
            assert_eq!(
                to_form_fill_action_group(data),
                Some(ActionType::FormFillContactInfo),
                "{data:?}"
            );
        }
        assert_eq!(
            to_form_fill_action_group(ActorFormFillingRequestedData::CreditCard),
            Some(ActionType::FormFillPayments)
        );
        assert_eq!(
            to_form_fill_action_group(ActorFormFillingRequestedData::Unknown),
            None
        );
    }
}
