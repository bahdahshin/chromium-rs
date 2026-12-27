// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Part of `components/autofill/core/browser/form_types.h` and `.cc`: the enum
//! `FormType` and `FieldTypeGroupToFormType()`. The rest of that file (the
//! logging names, `FormHasAllCreditCardFields()` and the stream operators) is
//! not ported here.

use components_autofill_s2::dense_set::DenseEnum;
use components_autofill_s4::field_types::FieldTypeGroup;

/// `autofill::FormType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormType {
    UnknownFormType = 0,
    AddressForm = 1,
    CreditCardForm = 2,
    PasswordForm = 3,
    StandaloneCvcForm = 4,
    LoyaltyCardForm = 5,
    OneTimePasswordForm = 6,
}

impl FormType {
    /// `FormType::kMaxValue`.
    pub const MAX_VALUE: Self = Self::OneTimePasswordForm;
}

impl DenseEnum for FormType {
    const MAX: i128 = Self::MAX_VALUE as i128;
    fn to_i128(self) -> i128 {
        self as i128
    }
    fn from_i128(x: i128) -> Self {
        match x {
            0 => Self::UnknownFormType,
            1 => Self::AddressForm,
            2 => Self::CreditCardForm,
            3 => Self::PasswordForm,
            4 => Self::StandaloneCvcForm,
            5 => Self::LoyaltyCardForm,
            _ => Self::OneTimePasswordForm,
        }
    }
}

/// `autofill::FieldTypeGroupToFormType()`.
pub fn field_type_group_to_form_type(field_type_group: FieldTypeGroup) -> FormType {
    match field_type_group {
        FieldTypeGroup::Name
        | FieldTypeGroup::Email
        | FieldTypeGroup::Company
        | FieldTypeGroup::Address
        | FieldTypeGroup::Phone => FormType::AddressForm,
        FieldTypeGroup::CreditCard => FormType::CreditCardForm,
        FieldTypeGroup::UsernameField | FieldTypeGroup::PasswordField => FormType::PasswordForm,
        FieldTypeGroup::StandaloneCvcField => FormType::StandaloneCvcForm,
        FieldTypeGroup::LoyaltyCard => FormType::LoyaltyCardForm,
        FieldTypeGroup::OneTimePassword => FormType::OneTimePasswordForm,
        FieldTypeGroup::Iban
        | FieldTypeGroup::NoGroup
        | FieldTypeGroup::Transaction
        | FieldTypeGroup::Unfillable
        | FieldTypeGroup::AutofillAi => FormType::UnknownFormType,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s2::dense_set::DenseSet;

    #[test]
    fn group_to_form_type() {
        assert_eq!(
            FormType::AddressForm,
            field_type_group_to_form_type(FieldTypeGroup::Phone)
        );
        assert_eq!(
            FormType::PasswordForm,
            field_type_group_to_form_type(FieldTypeGroup::UsernameField)
        );
        assert_eq!(
            FormType::UnknownFormType,
            field_type_group_to_form_type(FieldTypeGroup::AutofillAi)
        );
    }

    #[test]
    fn dense_set_round_trip() {
        let set = DenseSet::<FormType>::from_values([FormType::LoyaltyCardForm]);
        assert!(set.contains(FormType::LoyaltyCardForm));
        assert!(!set.contains(FormType::AddressForm));
        assert_eq!(FormType::OneTimePasswordForm, FormType::from_i128(6));
        assert_eq!(6, FormType::MAX);
    }
}
