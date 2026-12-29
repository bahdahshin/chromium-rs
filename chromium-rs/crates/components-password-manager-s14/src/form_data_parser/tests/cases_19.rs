// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: max length, manual generation, and model
//! predictions.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn password_fields_with_max_length() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging:
                "New password with maxlength attr sufficient for password generation",
            fields: vec![FieldDataDescription {
                role: ElementRole::NewPassword,
                autocomplete_attribute: Some("new-password"),
                value: Some("LoooongStrooongPassword"),
                form_control_type: FormControlType::kInputPassword,
                max_length_attr: 13,
                ..Default::default()
            }],
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "New password with small maxlength attr",
            fields: vec![FieldDataDescription {
                role: ElementRole::NewPassword,
                autocomplete_attribute: Some("new-password"),
                value: Some("Short"),
                form_control_type: FormControlType::kInputPassword,
                max_length_attr: 5,
                ..Default::default()
            }],
            is_new_password_reliable: Some(false),
            ..Default::default()
        },
    ]);
}

#[test]
fn manual_generation_enabled_fields() {
    let mut fixture = FormParserFixture::default();
    fixture.check_test_data(&[FormParsingTestCase {
        description_for_logging: "Fields with variations of the word password are eligible for manual password generation.",
        fields: vec![FieldDataDescription {
            name: Some("password"),
            form_control_type: FormControlType::kInputText,
            manual_generation_enabled: Some(true),
            ..Default::default()
        }],
        ..Default::default()
    }]);
    fixture.check_test_data(&[FormParsingTestCase {
        description_for_logging: "One field must be classified as password while others must be eligible for manual password generation.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("helloworld"),
                name: Some("password1"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
            FieldDataDescription {
                name: Some("password2"),
                form_control_type: FormControlType::kInputPassword,
                manual_generation_enabled: Some(true),
                ..Default::default()
            },
            FieldDataDescription {
                name: Some("password3"),
                form_control_type: FormControlType::kInputPassword,
                manual_generation_enabled: Some(true),
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}

// Check that complete and adequate predictions are applied properly.
#[test]
fn model_predictions_complete() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Login form.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    value: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    model_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Sign up form.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    value: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    model_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("email@somewhere.com"),
                    form_control_type: FormControlType::kInputText,
                    model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("new_password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    value: Some("new_password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Change pssword form.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("old_password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("new_password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    value: Some("new_password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Single username form.",
            fields: vec![FieldDataDescription {
                role: ElementRole::Username,
                value: Some("username"),
                form_control_type: FormControlType::kInputText,
                model_predicted_type: Some(FieldType::USERNAME),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Form unrelated to passwords.",
            fields: vec![FieldDataDescription {
                value: Some("one_time_password"),
                form_control_type: FormControlType::kInputPassword,
                model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                ..Default::default()
            }],
            ..Default::default()
        },
    ]);
}

// Theck that incomplete or inadequate predictions are not applied, and other
// parsing mechanisms are used.
#[test]
fn model_predictions_incomplete() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "If model predictions contain no types for some of the fields, parsing continues using other methods.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    value: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    model_predicted_type: Some(FieldType::NO_SERVER_DATA),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "If model predictions do not contain some of the fields, parsing continues using other methods.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    value: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Confirmation password prediction is ignored without a new password prediction, parsing continues using other methods.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    value: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    model_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
