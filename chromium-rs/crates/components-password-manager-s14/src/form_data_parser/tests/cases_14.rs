// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: multiple usernames and new passwords.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_field_data::field_properties_flags;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

// Check that multiple usernames in server hints are handled properly.
#[test]
fn multiple_usernames() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "More than two usernames are ignored.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "No current password -> ignore additional usernames.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "2 current passwods -> ignore additional usernames.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::None,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "No new password -> ignore additional usernames.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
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
            description_for_logging: "Two usernames in sign-in, sign-up order.",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Two usernames in sign-up, sign-in order.",
            fields: vec![
                FieldDataDescription {
                    role_saving: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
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
            description_for_logging:
                "Two usernames in sign-in, sign-up order; sign-in is pre-filled.",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    properties_mask: field_properties_flags::AUTOFILLED_ON_PAGE_LOAD,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

// If multiple hints for new-password fields are given (e.g., because of more
// fields having the same signature), the first one should be marked as
// new-password. That way the generation can be offered before the user has
// thought of and typed their new password elsewhere. See
// https://crbug.com/902700 for more details.
#[test]
fn multiple_new_passwords() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Only one new-password recognised.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::None,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Only one new-password recognised, confirmation unaffected.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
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
            ],
            ..Default::default()
        },
    ]);
}
