// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: focusability, text and password fields, and
//! values of text fields.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn test_focusability() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging:
                "non-focusable fields are considered when there are no focusable fields",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "non-focusable should be skipped when there are focusable fields",
            fields: vec![
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "non-focusable text fields before password",
            fields: vec![
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::Username,
                    is_focusable: false,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_usernames: Some(2),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "focusable and non-focusable text fields before password",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    is_focusable: true,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "many passwords, some of them focusable",
            fields: vec![
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    is_focusable: true,
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    is_focusable: true,
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            // 9 distinct values in 10 password fields:
            number_of_all_alternative_passwords: Some(9),
            ..Default::default()
        },
    ]);
}

#[test]
fn text_and_password_fields() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Simple empty sign-in form",
            // Forms with empty fields cannot be saved, so the parsing result for
            // saving is empty.
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::CurrentPassword,
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            // all_alternative_* only count fields with non-empty values.
            number_of_all_alternative_passwords: Some(0),
            number_of_all_alternative_usernames: Some(0),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Simple sign-in form with filled data",
            fields: vec![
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
            number_of_all_alternative_passwords: Some(1),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Empty sign-in form with an extra text field",
            fields: vec![
                FieldDataDescription {
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::CurrentPassword,
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Non-empty sign-in form with an extra text field",
            fields: vec![
                FieldDataDescription {
                    role_saving: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    value: Some(""),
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
            description_for_logging: "Empty sign-in form with an extra invisible text field",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::CurrentPassword,
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Non-empty sign-in form with an extra invisible text field",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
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
            description_for_logging: "Simple empty sign-in form with empty username",
            // Filled forms with a username field which is left empty are
            // suspicious. The parser will just omit the username altogether.
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    value: Some(""),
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
            description_for_logging: "Simple empty sign-in form with empty password",
            // Empty password, nothing to save.
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::CurrentPassword,
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

#[test]
fn text_field_value_is_not_username() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging:
            "Text field value is unlikely username so it should be ignored on saving",
        fields: vec![
            FieldDataDescription {
                role_filling: ElementRole::Username,
                value: Some("12"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("strong_pw"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}
