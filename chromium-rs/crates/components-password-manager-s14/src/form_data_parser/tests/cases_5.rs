// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: readonly fields, server predictions for clear text
//! password fields, and passwords of length one.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_field_data::field_properties_flags;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn readonly_fields() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "For usernames, readonly does not matter",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    is_readonly: true,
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
            description_for_logging: "For passwords, readonly means: 'give up', perhaps there is a virtual keyboard, filling might be ignored",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            // And "give-up" means "fallback-only".
            fallback_only: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "But correctly marked passwords are accepted even if readonly",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    is_readonly: true,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("newpass"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    is_readonly: true,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("newpass"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: true,
                    autocomplete_attribute: Some("current-password"),
                    value: Some("oldpass"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "And passwords already filled by user or Chrome on pageload are accepted even if readonly",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: true,
                    properties_mask: field_properties_flags::AUTOFILLED_ON_PAGE_LOAD,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    is_readonly: true,
                    properties_mask: field_properties_flags::USER_TYPED,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_readonly: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(3),
            form_has_autofilled_value: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "And passwords already filled by user or Chrome with FOAS are accepted even if readonly",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: true,
                    properties_mask: field_properties_flags::AUTOFILLED_ON_USER_TRIGGER,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    is_readonly: true,
                    properties_mask: field_properties_flags::USER_TYPED,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_readonly: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(3),
            form_has_autofilled_value: true,
            ..Default::default()
        },
    ]);
}

#[test]
fn server_predictions_for_clear_text_password_fields() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging:
                "Server prediction for account change password and username field.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME_AND_EMAIL_ADDRESS),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::NEW_PASSWORD),
                    manual_generation_enabled: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server prediction for account change password field only.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::NEW_PASSWORD),
                    manual_generation_enabled: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server prediction for account password and username field.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME_AND_EMAIL_ADDRESS),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server prediction for account password field only.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "Server prediction for account creation password and username field.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME_AND_EMAIL_ADDRESS),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    manual_generation_enabled: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server prediction for account creation password field only.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    manual_generation_enabled: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

// Checks that passwords of length one can only be saved on manual fallback.
#[test]
fn passwords_with_length_one_are_saved_only_on_manual_fallback() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Passwords of length 1 can be saved only on manual fallback.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("1"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::PASSWORD),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::NewPassword,
                value: Some("2"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::ConfirmationPassword,
                value: Some("3"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                ..Default::default()
            },
            FieldDataDescription {
                value: Some("4"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        fallback_only: true,
        ..Default::default()
    }]);
}
