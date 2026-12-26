// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/form_parsing/
//! password_field_prediction.{h,cc}`.

use std::collections::BTreeMap;

use autofill_core_browser_1::server_prediction::{AutofillServerPrediction, FieldTypeCatalog};
use components_autofill_s3::unique_ids::{FieldGlobalId, FieldRendererId};
use components_autofill_s4::field_types::{
    group_type_of_field_type, to_safe_field_type, FieldType, FieldTypeGroup,
};
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::signatures::{
    calculate_field_signature_for_field, calculate_form_signature, FieldSignature, FormSignature,
};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// The field types of Autofill, as [`AutofillServerPrediction`] reads them.
pub struct AutofillFieldTypes;

impl FieldTypeCatalog for AutofillFieldTypes {
    type FieldType = FieldType;

    fn no_server_data() -> FieldType {
        FieldType::NO_SERVER_DATA
    }

    fn to_safe_field_type(raw: i32) -> Option<FieldType> {
        to_safe_field_type(raw)
    }
}

/// `password_manager::CredentialFieldType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CredentialFieldType {
    #[default]
    None,
    Username,
    SingleUsername,
    CurrentPassword,
    NewPassword,
    ConfirmationPassword,
    NonCredential,
}

/// `IsPaymentRelated`: true for the credit card, standalone CVC and IBAN
/// groups.
fn is_payment_related(field_type: FieldType) -> bool {
    let group = group_type_of_field_type(field_type);
    group == FieldTypeGroup::CreditCard
        || group == FieldTypeGroup::StandaloneCvcField
        || group == FieldTypeGroup::Iban
}

/// `GetServerType`: chooses the prediction that the password manager uses.
///
/// A prediction whose raw value is not a known field type is skipped. The C++
/// code casts it, and no check below accepts such a value, so the result is
/// the same.
fn get_server_type<R>(prediction: &AutofillServerPrediction<R>) -> FieldType {
    // 1. A payment related prediction is returned first.
    for server_prediction in &prediction.server_predictions {
        if let Some(field_type) = to_safe_field_type(server_prediction.field_type) {
            if is_payment_related(field_type) {
                return field_type;
            }
        }
    }
    // 2. Then a password related prediction.
    for server_prediction in &prediction.server_predictions {
        if let Some(field_type) = to_safe_field_type(server_prediction.field_type) {
            if derive_from_field_type(field_type) != CredentialFieldType::None {
                return field_type;
            }
        }
    }
    // 3. Otherwise the main prediction.
    prediction.server_type::<AutofillFieldTypes>()
}

/// `DeriveFromFieldType`: the credential role of a field type.
pub fn derive_from_field_type(field_type: FieldType) -> CredentialFieldType {
    if is_payment_related(field_type) {
        return CredentialFieldType::NonCredential;
    }
    match field_type {
        FieldType::USERNAME | FieldType::USERNAME_AND_EMAIL_ADDRESS => {
            CredentialFieldType::Username
        }
        FieldType::SINGLE_USERNAME
        | FieldType::SINGLE_USERNAME_FORGOT_PASSWORD
        | FieldType::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES => {
            CredentialFieldType::SingleUsername
        }
        FieldType::PASSWORD => CredentialFieldType::CurrentPassword,
        FieldType::ACCOUNT_CREATION_PASSWORD | FieldType::NEW_PASSWORD => {
            CredentialFieldType::NewPassword
        }
        FieldType::CONFIRMATION_PASSWORD => CredentialFieldType::ConfirmationPassword,
        FieldType::NOT_PASSWORD | FieldType::NOT_USERNAME | FieldType::ONE_TIME_CODE => {
            CredentialFieldType::NonCredential
        }
        _ => CredentialFieldType::None,
    }
}

/// `PasswordFieldPrediction`: the server prediction for one field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasswordFieldPrediction {
    /// `renderer_id`.
    pub renderer_id: FieldRendererId,
    /// `signature`.
    pub signature: FieldSignature,
    /// `type`. Renamed, because `type` is a Rust keyword.
    pub field_type: FieldType,
    /// `is_override`.
    pub is_override: bool,
}

impl PasswordFieldPrediction {
    /// `PasswordFieldPrediction(renderer_id, signature, type, is_override)`.
    ///
    /// The C++ constructor applies `ToSafeFieldType(type).value_or(NO_SERVER_DATA)`.
    /// A `FieldType` is always a known value, so the conversion keeps it.
    pub fn new(
        renderer_id: FieldRendererId,
        signature: FieldSignature,
        field_type: FieldType,
        is_override: bool,
    ) -> Self {
        Self {
            renderer_id,
            signature,
            field_type,
            is_override,
        }
    }
}

/// `FormPredictions`: the server predictions for a form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormPredictions {
    /// `form_signature`.
    pub form_signature: FormSignature,
    /// `fields`.
    pub fields: Vec<PasswordFieldPrediction>,
}

/// `ConvertToFormPredictions`: extracts the password related server predictions
/// from `form` and `predictions`.
///
/// `deps` is the hash that the signatures need.
///
/// # Panics
///
/// Panics if a field of `form` has no entry in `predictions`, as the C++
/// `CHECK` does.
pub fn convert_to_form_predictions<R>(
    deps: &dyn ObsoletePrimitives,
    form: &FormData,
    predictions: &BTreeMap<FieldGlobalId, AutofillServerPrediction<R>>,
) -> FormPredictions {
    // This is a mostly mechanical transformation, except for the following case:
    // If there is no explicit CONFIRMATION_PASSWORD field, and there are two
    // fields with the same signature and one of the "new password" types, then
    // the latter of those two should be marked as CONFIRMATION_PASSWORD. For
    // fields which have the same signature, the server has no means to hint
    // different types, and it is likely that one of them is the confirmation
    // field.

    // Stores the signature of the last field with the server type
    // ACCOUNT_CREATION_PASSWORD or NEW_PASSWORD. The default signature (0) means
    // that no such field has been seen yet.
    let mut last_new_password = FieldSignature::default();
    let mut explicit_confirmation_hint_present = false;
    for field in form.fields() {
        if let Some(prediction) = predictions.get(&field.global_id()) {
            if prediction.server_type::<AutofillFieldTypes>() == FieldType::CONFIRMATION_PASSWORD {
                explicit_confirmation_hint_present = true;
                break;
            }
        }
    }

    let mut field_predictions = Vec::with_capacity(form.fields().len());
    for field in form.fields() {
        let Some(autofill_prediction) = predictions.get(&field.global_id()) else {
            panic!("CHECK failed: no server prediction for the field");
        };
        let mut server_type = get_server_type(autofill_prediction);
        let current_signature = calculate_field_signature_for_field(deps, field);

        if !explicit_confirmation_hint_present
            && (server_type == FieldType::ACCOUNT_CREATION_PASSWORD
                || server_type == FieldType::NEW_PASSWORD)
        {
            if last_new_password != FieldSignature::default()
                && last_new_password == current_signature
            {
                server_type = FieldType::CONFIRMATION_PASSWORD;
            } else {
                last_new_password = current_signature;
            }
        }

        field_predictions.push(PasswordFieldPrediction::new(
            field.renderer_id(),
            current_signature,
            server_type,
            autofill_prediction.is_override(),
        ));
    }

    FormPredictions {
        form_signature: calculate_form_signature(deps, form),
        fields: field_predictions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autofill_core_browser_1::server_prediction::FieldPrediction;
    use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
    use components_autofill_s4::field_types::FieldType as F;
    use components_autofill_s8::form_field_data::FormFieldData;
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::HashState;
    use crypto_s1::primitives::HmacState;
    use crypto_s1::reference::{digest, Alg};
    use url_parse_s1::gurl;

    /// SHA-1 from the reference implementation, for the signatures.
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
        }
    }

    /// The primitives of the tests. Only SHA-1 is used.
    struct ReferencePrimitives;

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    fn deps() -> ReferencePrimitives {
        ReferencePrimitives
    }

    /// A field with the given renderer id, name and control type.
    fn field(renderer_id: u64, name: &str, control_type: FormControlType) -> FormFieldData {
        let mut field = FormFieldData::new();
        field.set_renderer_id(FieldRendererId::new(renderer_id));
        field.set_name(name.encode_utf16().collect());
        field.set_form_control_type(control_type);
        field
    }

    /// A prediction that has one server prediction of `field_type`.
    fn prediction(field_type: F) -> AutofillServerPrediction<()> {
        AutofillServerPrediction {
            password_requirements: None,
            server_predictions: vec![FieldPrediction {
                field_type: field_type as i32,
                is_override: false,
            }],
        }
    }

    fn form_with(fields: Vec<FormFieldData>) -> FormData {
        let mut form = FormData::new();
        form.set_url(gurl("https://example.com/"));
        form.set_fields(fields);
        form
    }

    #[test]
    fn test_convert_to_form_predictions() {
        struct TestField {
            name: &'static str,
            form_control_type: FormControlType,
            input_type: F,
            expected_type: F,
            additional_types: Vec<F>,
        }
        let test_fields = vec![
            TestField {
                name: "full_name",
                form_control_type: FormControlType::kInputText,
                input_type: F::UNKNOWN_TYPE,
                expected_type: F::UNKNOWN_TYPE,
                additional_types: vec![],
            },
            // Password Manager is interested only in credential related types.
            TestField {
                name: "Email",
                form_control_type: FormControlType::kInputEmail,
                input_type: F::EMAIL_ADDRESS,
                expected_type: F::EMAIL_ADDRESS,
                additional_types: vec![],
            },
            TestField {
                name: "username",
                form_control_type: FormControlType::kInputText,
                input_type: F::USERNAME,
                expected_type: F::USERNAME,
                additional_types: vec![],
            },
            TestField {
                name: "Password",
                form_control_type: FormControlType::kInputPassword,
                input_type: F::PASSWORD,
                expected_type: F::PASSWORD,
                additional_types: vec![],
            },
            TestField {
                name: "confirm_password",
                form_control_type: FormControlType::kInputPassword,
                input_type: F::CONFIRMATION_PASSWORD,
                expected_type: F::CONFIRMATION_PASSWORD,
                additional_types: vec![],
            },
            // username in `additional_types` takes precedence.
            TestField {
                name: "email",
                form_control_type: FormControlType::kInputText,
                input_type: F::EMAIL_ADDRESS,
                expected_type: F::USERNAME,
                additional_types: vec![F::USERNAME],
            },
            // cvc in `additional_types` takes precedence.
            TestField {
                name: "cvc",
                form_control_type: FormControlType::kInputPassword,
                input_type: F::PASSWORD,
                expected_type: F::CREDIT_CARD_VERIFICATION_CODE,
                additional_types: vec![F::CREDIT_CARD_VERIFICATION_CODE],
            },
            // standalone cvc in `additional_types` takes precedence.
            TestField {
                name: "standalone_cvc",
                form_control_type: FormControlType::kInputPassword,
                input_type: F::PASSWORD,
                expected_type: F::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
                additional_types: vec![F::CREDIT_CARD_STANDALONE_VERIFICATION_CODE],
            },
            // iban in `additional_types` takes precedence.
            TestField {
                name: "iban",
                form_control_type: FormControlType::kInputPassword,
                input_type: F::PASSWORD,
                expected_type: F::IBAN_VALUE,
                additional_types: vec![F::IBAN_VALUE],
            },
            // `CREDIT_CARD_NUMBER` takes precedence over any credential related types.
            TestField {
                name: "cc-number",
                form_control_type: FormControlType::kInputPassword,
                input_type: F::PASSWORD,
                expected_type: F::CREDIT_CARD_NUMBER,
                additional_types: vec![F::CREDIT_CARD_NUMBER],
            },
            // non-password, non-cvc types in `additional_types` are ignored.
            TestField {
                name: "email",
                form_control_type: FormControlType::kInputText,
                input_type: F::UNKNOWN_TYPE,
                expected_type: F::UNKNOWN_TYPE,
                additional_types: vec![F::EMAIL_ADDRESS],
            },
        ];

        let mut fields = Vec::new();
        let mut predictions = BTreeMap::new();
        for (i, test_field) in test_fields.iter().enumerate() {
            let form_field = field(
                i as u64 + 1000,
                test_field.name,
                test_field.form_control_type,
            );
            let mut autofill_prediction = prediction(test_field.input_type);
            for &extra in &test_field.additional_types {
                autofill_prediction
                    .server_predictions
                    .push(FieldPrediction {
                        field_type: extra as i32,
                        is_override: false,
                    });
            }
            predictions.insert(form_field.global_id(), autofill_prediction);
            fields.push(form_field);
        }
        let form = form_with(fields);

        let actual = convert_to_form_predictions(&deps(), &form, &predictions);

        assert_eq!(
            calculate_form_signature(&deps(), &form),
            actual.form_signature
        );
        assert_eq!(test_fields.len(), actual.fields.len());
        for (i, test_field) in test_fields.iter().enumerate() {
            assert_eq!(test_field.expected_type, actual.fields[i].field_type);
            assert_eq!(
                calculate_field_signature_for_field(&deps(), &form.fields()[i]),
                actual.fields[i].signature
            );
        }
    }

    #[test]
    fn test_convert_to_form_predictions_synthesise_confirmation() {
        struct TestField {
            name: &'static str,
            form_control_type: FormControlType,
            input_type: F,
            expected_type: F,
        }
        let test_forms = vec![
            vec![
                TestField {
                    name: "username",
                    form_control_type: FormControlType::kInputText,
                    input_type: F::USERNAME,
                    expected_type: F::USERNAME,
                },
                TestField {
                    name: "new password",
                    form_control_type: FormControlType::kInputPassword,
                    input_type: F::ACCOUNT_CREATION_PASSWORD,
                    expected_type: F::ACCOUNT_CREATION_PASSWORD,
                },
                // Same name and type means same signature. As a second new-password
                // field with this signature, the next field is re-classified to
                // confirmation password.
                TestField {
                    name: "new password",
                    form_control_type: FormControlType::kInputPassword,
                    input_type: F::ACCOUNT_CREATION_PASSWORD,
                    expected_type: F::CONFIRMATION_PASSWORD,
                },
            ],
            vec![
                TestField {
                    name: "username",
                    form_control_type: FormControlType::kInputText,
                    input_type: F::USERNAME,
                    expected_type: F::USERNAME,
                },
                TestField {
                    name: "new password duplicate",
                    form_control_type: FormControlType::kInputPassword,
                    input_type: F::ACCOUNT_CREATION_PASSWORD,
                    expected_type: F::ACCOUNT_CREATION_PASSWORD,
                },
                // An explicit confirmation password overrides the
                // two-new-passwords heuristic.
                TestField {
                    name: "new password duplicate",
                    form_control_type: FormControlType::kInputPassword,
                    input_type: F::ACCOUNT_CREATION_PASSWORD,
                    expected_type: F::ACCOUNT_CREATION_PASSWORD,
                },
                TestField {
                    name: "confirm_password",
                    form_control_type: FormControlType::kInputPassword,
                    input_type: F::CONFIRMATION_PASSWORD,
                    expected_type: F::CONFIRMATION_PASSWORD,
                },
            ],
        ];

        for test_form in &test_forms {
            let mut fields = Vec::new();
            let mut predictions = BTreeMap::new();
            for (i, test_field) in test_form.iter().enumerate() {
                let form_field = field(
                    i as u64 + 1000,
                    test_field.name,
                    test_field.form_control_type,
                );
                predictions.insert(form_field.global_id(), prediction(test_field.input_type));
                fields.push(form_field);
            }
            let form = form_with(fields);

            let actual = convert_to_form_predictions(&deps(), &form, &predictions);

            for (i, test_field) in test_form.iter().enumerate() {
                assert_eq!(
                    test_field.expected_type, actual.fields[i].field_type,
                    "field {} ({})",
                    i, test_field.name
                );
            }
        }
    }

    #[test]
    fn test_derive_from_field_type() {
        let test_cases = [
            (F::NO_SERVER_DATA, CredentialFieldType::None),
            (F::EMAIL_ADDRESS, CredentialFieldType::None),
            (F::USERNAME, CredentialFieldType::Username),
            (F::USERNAME_AND_EMAIL_ADDRESS, CredentialFieldType::Username),
            (F::SINGLE_USERNAME, CredentialFieldType::SingleUsername),
            (F::PASSWORD, CredentialFieldType::CurrentPassword),
            (F::NEW_PASSWORD, CredentialFieldType::NewPassword),
            (
                F::ACCOUNT_CREATION_PASSWORD,
                CredentialFieldType::NewPassword,
            ),
            (
                F::CONFIRMATION_PASSWORD,
                CredentialFieldType::ConfirmationPassword,
            ),
            (F::CREDIT_CARD_NUMBER, CredentialFieldType::NonCredential),
            (
                F::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
                CredentialFieldType::NonCredential,
            ),
            (F::IBAN_VALUE, CredentialFieldType::NonCredential),
            (F::NOT_PASSWORD, CredentialFieldType::NonCredential),
            (F::NOT_USERNAME, CredentialFieldType::NonCredential),
            (F::ONE_TIME_CODE, CredentialFieldType::NonCredential),
            (
                F::SINGLE_USERNAME_WITH_INTERMEDIATE_VALUES,
                CredentialFieldType::SingleUsername,
            ),
        ];
        for (server_type, expected) in test_cases {
            assert_eq!(
                expected,
                derive_from_field_type(server_type),
                "{server_type:?}"
            );
        }
    }

    #[test]
    fn test_derive_from_field_type_standalone_cvc_and_iban_siblings() {
        assert_eq!(
            CredentialFieldType::NonCredential,
            derive_from_field_type(F::CREDIT_CARD_STANDALONE_VERIFICATION_CODE)
        );
        assert_eq!(
            CredentialFieldType::NonCredential,
            derive_from_field_type(F::IBAN_VALUE)
        );
    }

    #[test]
    fn test_convert_to_form_predictions_override_flag_propagated() {
        let single_username_field = field(1000, "", FormControlType::kInputText);
        let form = form_with(vec![single_username_field.clone()]);

        let mut predictions = BTreeMap::new();
        predictions.insert(
            single_username_field.global_id(),
            AutofillServerPrediction::<()> {
                password_requirements: None,
                server_predictions: vec![FieldPrediction {
                    field_type: F::SINGLE_USERNAME as i32,
                    is_override: true,
                }],
            },
        );

        let expected = FormPredictions {
            form_signature: calculate_form_signature(&deps(), &form),
            fields: vec![PasswordFieldPrediction::new(
                single_username_field.renderer_id(),
                calculate_field_signature_for_field(&deps(), &single_username_field),
                F::SINGLE_USERNAME,
                true,
            )],
        };
        assert_eq!(
            expected,
            convert_to_form_predictions(&deps(), &form, &predictions)
        );
    }
}
