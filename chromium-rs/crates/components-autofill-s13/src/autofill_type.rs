// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/autofill/core/browser/autofill_type.h` and `autofill_type.cc`.

use components_autofill_s2::dense_set::{intersection, union, DenseSet};
use components_autofill_s4::field_types::{
    field_type_set_to_string, field_types_of_group, group_type_of_field_type, FieldType,
    FieldTypeGroup, FieldTypeGroupSet, FieldTypeSet,
};

use crate::entity_type::AttributeType;
use crate::form_types::{field_type_group_to_form_type, FormType};

/// `AutofillType`: a set of field types that a field can be filled with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutofillType {
    types: FieldTypeSet,
}

/// `Intersection(a, b)`.
fn inter(a: &FieldTypeSet, b: &FieldTypeSet) -> FieldTypeSet {
    intersection(a.clone(), &[b])
}

/// `Union(a, b)`.
fn uni(a: FieldTypeSet, b: &FieldTypeSet) -> FieldTypeSet {
    union(a, &[b])
}

fn address_field_types() -> FieldTypeSet {
    let name = field_types_of_group(FieldTypeGroup::Name);
    let email = field_types_of_group(FieldTypeGroup::Email);
    let company = field_types_of_group(FieldTypeGroup::Company);
    let address = field_types_of_group(FieldTypeGroup::Address);
    let phone = field_types_of_group(FieldTypeGroup::Phone);
    uni(uni(uni(uni(name, &email), &company), &address), &phone)
}

fn credit_card_field_types() -> FieldTypeSet {
    uni(
        field_types_of_group(FieldTypeGroup::CreditCard),
        &field_types_of_group(FieldTypeGroup::StandaloneCvcField),
    )
}

fn identity_credential_field_types() -> FieldTypeSet {
    FieldTypeSet::from_values([FieldType::PASSWORD])
}

fn loyalty_card_field_types() -> FieldTypeSet {
    FieldTypeSet::from_values([
        FieldType::EMAIL_ADDRESS,
        FieldType::LOYALTY_MEMBERSHIP_ID,
        FieldType::LOYALTY_MEMBERSHIP_PROGRAM,
        FieldType::LOYALTY_MEMBERSHIP_PROVIDER,
        FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID,
    ])
}

fn password_manager_field_types() -> FieldTypeSet {
    uni(
        uni(
            field_types_of_group(FieldTypeGroup::UsernameField),
            &field_types_of_group(FieldTypeGroup::PasswordField),
        ),
        &FieldTypeSet::from_values([FieldType::ONE_TIME_CODE]),
    )
}

/// `GetUniqueIfAny()`: the only element of `s`, or `UNKNOWN_TYPE`.
fn get_unique_if_any(s: &FieldTypeSet) -> FieldType {
    debug_assert!(s.size() <= 1, "{}", field_type_set_to_string(s));
    s.iter().next().unwrap_or(FieldType::UNKNOWN_TYPE)
}

/// `Normalize()`: drops `NO_SERVER_DATA`, and keeps only `UNKNOWN_TYPE` if it
/// is present.
fn normalize(mut field_types: FieldTypeSet) -> FieldTypeSet {
    field_types.erase(FieldType::NO_SERVER_DATA);
    if field_types.contains(FieldType::UNKNOWN_TYPE) {
        field_types.clear();
        field_types.insert(FieldType::UNKNOWN_TYPE);
    }
    field_types
}

impl AutofillType {
    /// `AutofillType::AutofillType(FieldTypeSet)`. The C++ DCHECKs
    /// `TestConstraints()` on both sets; that is not ported, see the crate
    /// documentation.
    pub fn new(field_types: FieldTypeSet) -> Self {
        Self {
            types: normalize(field_types),
        }
    }

    /// `AutofillType::AutofillType(FieldType)`.
    pub fn from_field_type(field_type: FieldType) -> Self {
        Self::new(FieldTypeSet::from_values([field_type]))
    }

    /// `AutofillType::GetTypes()`.
    pub fn get_types(&self) -> FieldTypeSet {
        self.types.clone()
    }

    /// `AutofillType::GetGroups()`.
    pub fn get_groups(&self) -> FieldTypeGroupSet {
        let mut groups =
            FieldTypeGroupSet::from_projected(self.types.iter(), group_type_of_field_type);
        groups.erase(FieldTypeGroup::NoGroup);
        groups
    }

    /// `AutofillType::GetFormTypes()`: the form types of the groups of
    /// `get_groups()`, without `kUnknownFormType`.
    pub fn get_form_types(&self) -> DenseSet<FormType> {
        let mut form_types = DenseSet::<FormType>::from_projected(
            self.get_groups().iter(),
            field_type_group_to_form_type,
        );
        form_types.erase(FormType::UnknownFormType);
        form_types
    }

    /// `AutofillType::GetAddressType()`.
    pub fn get_address_type(&self) -> FieldType {
        get_unique_if_any(&inter(&self.types, &address_field_types()))
    }

    /// `AutofillType::GetCreditCardType()`.
    pub fn get_credit_card_type(&self) -> FieldType {
        get_unique_if_any(&inter(&self.types, &credit_card_field_types()))
    }

    /// `AutofillType::GetIdentityCredentialType()`.
    pub fn get_identity_credential_type(&self) -> FieldType {
        get_unique_if_any(&inter(&self.types, &identity_credential_field_types()))
    }

    /// `AutofillType::GetLoyaltyCardType()`.
    pub fn get_loyalty_card_type(&self) -> FieldType {
        get_unique_if_any(&inter(&self.types, &loyalty_card_field_types()))
    }

    /// `AutofillType::GetPasswordManagerType()`.
    pub fn get_password_manager_type(&self) -> FieldType {
        get_unique_if_any(&inter(&self.types, &password_manager_field_types()))
    }

    /// `AutofillType::GetAutofillAiTypes()`: the field types of all attributes
    /// of all entities.
    pub fn get_autofill_ai_types(&self) -> FieldTypeSet {
        let mut field_types = FieldTypeSet::default();
        for attribute in DenseSet::<AttributeType>::all().iter() {
            field_types.insert_all(&attribute.field_subtypes());
        }
        inter(&self.types, &field_types)
    }

    /// `AutofillType::GetStaticAutofillAiTypes()`.
    pub fn get_static_autofill_ai_types(&self) -> FieldTypeSet {
        inter(
            &self.get_autofill_ai_types(),
            &field_types_of_group(FieldTypeGroup::AutofillAi),
        )
    }

    /// `AutofillType::ToString()`.
    pub fn to_string_repr(&self) -> String {
        field_type_set_to_string(&self.types)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_autofill_s4::field_types::group_type_of_field_type;

    /// The `FieldType` set of `FieldTypeSet::all()`, in order.
    fn all_field_types() -> Vec<FieldType> {
        FieldTypeSet::all().iter().collect()
    }

    /// `IsAddressType()` of `field_type_util.h`: the groups of the address
    /// switch in the C++.
    fn is_address_type(field_type: FieldType) -> bool {
        matches!(
            group_type_of_field_type(field_type),
            FieldTypeGroup::Name
                | FieldTypeGroup::Email
                | FieldTypeGroup::Company
                | FieldTypeGroup::Address
                | FieldTypeGroup::Phone
        )
    }

    fn types(field_types: &[FieldType]) -> AutofillType {
        AutofillType::new(FieldTypeSet::from_values(field_types.iter().copied()))
    }

    #[test]
    fn get_types() {
        // NO_SERVER_DATA is ignored.
        assert_eq!(
            FieldTypeSet::default(),
            types(&[FieldType::NO_SERVER_DATA]).get_types()
        );
        assert_eq!(
            FieldTypeSet::from_values([FieldType::NAME_FIRST]),
            types(&[FieldType::NAME_FIRST, FieldType::NO_SERVER_DATA]).get_types()
        );
        // UNKNOWN_TYPE overrides all other predictions.
        assert_eq!(
            FieldTypeSet::from_values([FieldType::UNKNOWN_TYPE]),
            types(&[FieldType::UNKNOWN_TYPE]).get_types()
        );
        assert_eq!(
            FieldTypeSet::from_values([FieldType::UNKNOWN_TYPE]),
            types(&[FieldType::NO_SERVER_DATA, FieldType::UNKNOWN_TYPE]).get_types()
        );
        assert_eq!(
            FieldTypeSet::from_values([FieldType::UNKNOWN_TYPE]),
            types(&[FieldType::NAME_FIRST, FieldType::UNKNOWN_TYPE]).get_types()
        );
        // Ordinary field types.
        assert_eq!(
            FieldTypeSet::from_values([FieldType::NAME_FIRST, FieldType::CREDIT_CARD_NAME_LAST]),
            types(&[FieldType::NAME_FIRST, FieldType::CREDIT_CARD_NAME_LAST]).get_types()
        );
        assert_eq!(
            FieldTypeSet::from_values([FieldType::DRIVERS_LICENSE_REGION]),
            types(&[FieldType::DRIVERS_LICENSE_REGION]).get_types()
        );
    }

    #[test]
    fn get_groups() {
        let groups = |field_types: &[FieldType]| types(field_types).get_groups();
        assert_eq!(
            FieldTypeGroupSet::default(),
            groups(&[FieldType::NO_SERVER_DATA])
        );
        assert_eq!(
            FieldTypeGroupSet::default(),
            groups(&[FieldType::UNKNOWN_TYPE])
        );
        assert_eq!(
            FieldTypeGroupSet::from_values([FieldTypeGroup::Name]),
            groups(&[FieldType::NAME_FIRST])
        );
        assert_eq!(
            FieldTypeGroupSet::from_values([FieldTypeGroup::Name, FieldTypeGroup::CreditCard]),
            groups(&[FieldType::NAME_FIRST, FieldType::CREDIT_CARD_NAME_LAST])
        );
        assert_eq!(
            FieldTypeGroupSet::from_values([FieldTypeGroup::Address, FieldTypeGroup::LoyaltyCard]),
            groups(&[
                FieldType::ADDRESS_HOME_LINE1,
                FieldType::LOYALTY_MEMBERSHIP_ID
            ])
        );
        assert_eq!(
            FieldTypeGroupSet::from_values([
                FieldTypeGroup::CreditCard,
                FieldTypeGroup::AutofillAi
            ]),
            groups(&[FieldType::CREDIT_CARD_NUMBER, FieldType::PASSPORT_NUMBER])
        );
        assert_eq!(
            FieldTypeGroupSet::from_values([FieldTypeGroup::AutofillAi]),
            groups(&[FieldType::DRIVERS_LICENSE_REGION])
        );
    }

    #[test]
    fn get_form_types() {
        let form_types = |field_types: &[FieldType]| types(field_types).get_form_types();
        assert_eq!(
            DenseSet::<FormType>::default(),
            form_types(&[FieldType::NO_SERVER_DATA])
        );
        assert_eq!(
            DenseSet::<FormType>::default(),
            form_types(&[FieldType::UNKNOWN_TYPE])
        );
        assert_eq!(
            DenseSet::from_values([FormType::AddressForm]),
            form_types(&[FieldType::NAME_FIRST])
        );
        assert_eq!(
            DenseSet::from_values([FormType::AddressForm]),
            form_types(&[FieldType::NAME_FIRST, FieldType::NO_SERVER_DATA])
        );
        assert_eq!(
            DenseSet::<FormType>::default(),
            form_types(&[FieldType::NAME_FIRST, FieldType::UNKNOWN_TYPE])
        );
        assert_eq!(
            DenseSet::from_values([FormType::AddressForm, FormType::CreditCardForm]),
            form_types(&[FieldType::NAME_FIRST, FieldType::CREDIT_CARD_NAME_LAST])
        );
        assert_eq!(
            DenseSet::from_values([FormType::AddressForm, FormType::LoyaltyCardForm]),
            form_types(&[
                FieldType::ADDRESS_HOME_LINE1,
                FieldType::LOYALTY_MEMBERSHIP_ID
            ])
        );
        assert_eq!(
            DenseSet::from_values([FormType::CreditCardForm]),
            form_types(&[FieldType::CREDIT_CARD_NUMBER, FieldType::PASSPORT_NUMBER])
        );
        assert_eq!(
            DenseSet::from_values([FormType::AddressForm]),
            form_types(&[
                FieldType::ADDRESS_HOME_ZIP,
                FieldType::DRIVERS_LICENSE_REGION
            ])
        );
        assert_eq!(
            DenseSet::<FormType>::default(),
            form_types(&[FieldType::DRIVERS_LICENSE_REGION])
        );
    }

    #[test]
    fn surprising_mappings() {
        // NAME_FIRST has an Autofill AI type, but no AutofillAi group.
        let name_first = AutofillType::from_field_type(FieldType::NAME_FIRST);
        assert!(!name_first.get_autofill_ai_types().empty());
        assert!(!name_first.get_groups().contains(FieldTypeGroup::AutofillAi));

        // EMAIL_ADDRESS is a loyalty card type, but no LoyaltyCard group.
        let email = AutofillType::from_field_type(FieldType::EMAIL_ADDRESS);
        assert_eq!(FieldType::EMAIL_ADDRESS, email.get_loyalty_card_type());
        assert!(!email.get_groups().contains(FieldTypeGroup::LoyaltyCard));
        assert!(!email.get_form_types().contains(FormType::LoyaltyCardForm));

        // PASSPORT_NUMBER has no form type.
        let passport = AutofillType::from_field_type(FieldType::PASSPORT_NUMBER);
        assert_eq!(
            FieldTypeSet::from_values([FieldType::PASSPORT_NUMBER]),
            passport.get_autofill_ai_types()
        );
        assert!(passport.get_form_types().empty());
    }

    #[test]
    fn get_address_type() {
        let get_type = |field_type| AutofillType::from_field_type(field_type).get_address_type();
        assert_eq!(FieldType::UNKNOWN_TYPE, get_type(FieldType::NO_SERVER_DATA));
        assert_eq!(FieldType::UNKNOWN_TYPE, get_type(FieldType::UNKNOWN_TYPE));
        assert_eq!(FieldType::NAME_FULL, get_type(FieldType::NAME_FULL));
        assert_eq!(
            FieldType::UNKNOWN_TYPE,
            get_type(FieldType::CREDIT_CARD_NAME_FULL)
        );
        assert_eq!(
            FieldType::ADDRESS_HOME_ZIP,
            get_type(FieldType::ADDRESS_HOME_ZIP)
        );
        for field_type in all_field_types() {
            assert_eq!(
                get_type(field_type) != FieldType::UNKNOWN_TYPE,
                is_address_type(field_type),
                "field_type={field_type:?}"
            );
        }
    }

    #[test]
    fn get_credit_card_type() {
        let get_type =
            |field_type| AutofillType::from_field_type(field_type).get_credit_card_type();
        assert_eq!(FieldType::UNKNOWN_TYPE, get_type(FieldType::NO_SERVER_DATA));
        assert_eq!(FieldType::UNKNOWN_TYPE, get_type(FieldType::UNKNOWN_TYPE));
        assert_eq!(
            FieldType::UNKNOWN_TYPE,
            get_type(FieldType::ADDRESS_HOME_ZIP)
        );
        assert_eq!(
            FieldType::CREDIT_CARD_TYPE,
            get_type(FieldType::CREDIT_CARD_TYPE)
        );
        assert_eq!(
            FieldType::CREDIT_CARD_NUMBER,
            get_type(FieldType::CREDIT_CARD_NUMBER)
        );
        assert_eq!(
            FieldType::CREDIT_CARD_EXP_MONTH,
            get_type(FieldType::CREDIT_CARD_EXP_MONTH)
        );
        assert_eq!(
            FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR,
            get_type(FieldType::CREDIT_CARD_EXP_4_DIGIT_YEAR)
        );
        assert_eq!(
            FieldType::CREDIT_CARD_VERIFICATION_CODE,
            get_type(FieldType::CREDIT_CARD_VERIFICATION_CODE)
        );
        assert_eq!(
            FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
            get_type(FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE)
        );
        assert_eq!(FieldType::UNKNOWN_TYPE, get_type(FieldType::PASSWORD));
        assert_eq!(FieldType::UNKNOWN_TYPE, get_type(FieldType::USERNAME));
        assert_eq!(
            FieldType::CREDIT_CARD_TYPE,
            types(&[FieldType::ADDRESS_HOME_ZIP, FieldType::CREDIT_CARD_TYPE])
                .get_credit_card_type()
        );
    }

    #[test]
    fn get_identity_credential_type() {
        let positive = FieldTypeSet::from_values([FieldType::PASSWORD]);
        for field_type in all_field_types() {
            let actual = AutofillType::from_field_type(field_type).get_identity_credential_type();
            if positive.contains(field_type) {
                assert_eq!(field_type, actual);
            } else {
                assert_eq!(FieldType::UNKNOWN_TYPE, actual);
            }
        }
        assert_eq!(
            FieldType::UNKNOWN_TYPE,
            types(&[FieldType::NAME_FULL, FieldType::CREDIT_CARD_NAME_FIRST])
                .get_identity_credential_type()
        );
        assert_eq!(
            FieldType::PASSWORD,
            types(&[FieldType::PASSWORD, FieldType::CREDIT_CARD_NAME_FIRST])
                .get_identity_credential_type()
        );
    }

    #[test]
    fn get_loyalty_card_type() {
        let positive = FieldTypeSet::from_values([
            FieldType::EMAIL_ADDRESS,
            FieldType::LOYALTY_MEMBERSHIP_ID,
            FieldType::LOYALTY_MEMBERSHIP_PROGRAM,
            FieldType::LOYALTY_MEMBERSHIP_PROVIDER,
            FieldType::EMAIL_OR_LOYALTY_MEMBERSHIP_ID,
        ]);
        for field_type in all_field_types() {
            let actual = AutofillType::from_field_type(field_type).get_loyalty_card_type();
            if positive.contains(field_type) {
                assert_eq!(field_type, actual);
            } else {
                assert_eq!(FieldType::UNKNOWN_TYPE, actual);
            }
        }
    }

    #[test]
    fn get_password_manager_type() {
        let positive = FieldTypeSet::from_values([
            FieldType::PASSWORD,
            FieldType::ACCOUNT_CREATION_PASSWORD,
            FieldType::NOT_ACCOUNT_CREATION_PASSWORD,
            FieldType::NEW_PASSWORD,
            FieldType::PROBABLY_NEW_PASSWORD,
            FieldType::NOT_NEW_PASSWORD,
            FieldType::CONFIRMATION_PASSWORD,
            FieldType::NOT_PASSWORD,
            FieldType::SINGLE_USERNAME,
            FieldType::NOT_USERNAME,
            FieldType::SINGLE_USERNAME_FORGOT_PASSWORD,
            FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES,
            FieldType::USERNAME,
            FieldType::ONE_TIME_CODE,
        ]);
        for field_type in all_field_types() {
            let actual = AutofillType::from_field_type(field_type).get_password_manager_type();
            if positive.contains(field_type) {
                assert_eq!(field_type, actual);
            } else {
                assert_eq!(FieldType::UNKNOWN_TYPE, actual);
            }
        }
        assert_eq!(
            FieldType::USERNAME,
            types(&[FieldType::USERNAME, FieldType::EMAIL_ADDRESS]).get_password_manager_type()
        );
        assert_eq!(
            FieldType::ONE_TIME_CODE,
            types(&[FieldType::ONE_TIME_CODE, FieldType::ADDRESS_HOME_ZIP])
                .get_password_manager_type()
        );
    }
}
