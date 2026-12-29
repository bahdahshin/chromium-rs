// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: the confirmation password, and server hints.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn infer_confirmation_password_field() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Infer confirmation password during saving with server prediction.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::ConfirmationPassword,
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Infer confirmation password during saving with auto-complete attribute.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::None,
                    role_saving: ElementRole::ConfirmationPassword,
                    autocomplete_attribute: Some("off"),
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Don't infer confirmation password during saving with server predictions and different passwords.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("pw1"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::None,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Don't infer confirmation password during saving with autocomplete attribute and different passwords.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("pw1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::None,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

#[test]
fn server_hints() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Empty server predictions don't cause panic",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Username-only server predictions are not ignored",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Simple server predictions work",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME_AND_EMAIL_ADDRESS),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Longer server predictions work",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(4),
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "password server prediction for a non-password field is ignored",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
