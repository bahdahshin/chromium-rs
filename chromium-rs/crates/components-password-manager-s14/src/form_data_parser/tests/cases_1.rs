// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The first tests of `FormParserTest`, in the order of the C++ file.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn not_password_form() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "No fields",
            fields: vec![],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "No password fields",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(0),
            number_of_all_alternative_usernames: Some(0),
            ..Default::default()
        },
    ]);
}

#[test]
fn skip_not_text_fields() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "A 'select' between username and password fields",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                ..Default::default()
            },
            FieldDataDescription {
                form_control_type: FormControlType::kSelectOne,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        number_of_all_alternative_passwords: Some(1),
        number_of_all_alternative_usernames: Some(1),
        ..Default::default()
    }]);
}

#[test]
fn only_password_fields() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "1 password field",
            fields: vec![FieldDataDescription {
                role: ElementRole::CurrentPassword,
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            }],
            number_of_all_alternative_passwords: Some(1),
            number_of_all_alternative_usernames: Some(0),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "2 password fields, new and confirmation password",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(false),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "2 password fields, current and new password",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("pw1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(false),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "3 password fields, current, new, confirm password",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("pw1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(false),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "3 password fields with different values",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("pw1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("pw3"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(3),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "4 password fields, only the first 3 are considered",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("pw1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("pw3"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "4 password fields, 4th same value as 3rd and 2nd, only the first 3 are considered",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("pw1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("pw2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "4 password fields, all same value",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("pw"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
