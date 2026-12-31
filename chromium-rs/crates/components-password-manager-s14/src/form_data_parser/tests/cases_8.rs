// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: the alternative passwords and usernames.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s3::unique_ids::FieldRendererId;
use components_password_manager_s4::browser::password_form::AlternativeElement;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `AlternativeElement(Value(value), FieldRendererId(id), Name(name))`.
fn alternative(value: &str, id: u64, name: &str) -> AlternativeElement {
    AlternativeElement::new(utf16(value), FieldRendererId::new(id), utf16(name))
}

#[test]
fn all_alternative_passwords() {
    // The renderer ids of the fields are fixed by the fixture: each field takes
    // the next ids for its renderer id, and for each default id, name and value.
    let passwords = vec![
        alternative("password1", 10, "p1"),
        alternative("password2", 22, "p3"),
    ];
    let usernames = vec![
        alternative("username1", 12, "chosen"),
        alternative("username2", 17, "first"),
    ];
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
        description_for_logging: "It is always the first field name which is associated with a duplicated password value",
        fields: vec![
            FieldDataDescription {
                value: Some("password1"),
                name: Some("p1"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::Username,
                autocomplete_attribute: Some("username"),
                value: Some("username1"),
                name: Some("chosen"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                autocomplete_attribute: Some("current-password"),
                value: Some("password1"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
            FieldDataDescription {
                value: Some("username2"),
                name: Some("first"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                value: Some("username2"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                value: Some("password2"),
                name: Some("p3"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
            FieldDataDescription {
                value: Some("password2"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        number_of_all_alternative_passwords: Some(2),
        number_of_all_alternative_usernames: Some(2),
        all_alternative_passwords: Some(passwords),
        all_alternative_usernames: Some(usernames),
        ..Default::default()
    },
        FormParsingTestCase {
            description_for_logging: "Empty values don't get added to all_alternative_passwords",
            fields: vec![
                FieldDataDescription {
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(0),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Empty values don't get added to all_alternative_passwords even if form gets parsed",
            fields: vec![
                FieldDataDescription {
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(1),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "A particular type of a squashed form (sign-in + sign-up)",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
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
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(3),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "A strange but not squashed form",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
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
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(4),
            ..Default::default()
        },
    ]);
}
