// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: contradicting predictions, single username
//! predictions, invalid URLs, the search for usernames in the HTML classifier
//! result, and hidden values.

use std::collections::BTreeSet;

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;
use url_parse_s1::gurl;

use super::super::{
    find_username_in_html_parser_result, AutocompleteFlag, Interactability, Mode, ProcessedField,
};
use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn contradicting_password_server_prediction_and_autocomplete() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Server data and autocomplete contradict each other",
        // Server predictions have priority over autocomplete.
        fields: vec![FieldDataDescription {
            role: ElementRole::CurrentPassword,
            autocomplete_attribute: Some("new-password"),
            form_control_type: FormControlType::kInputPassword,
            server_predicted_type: Some(FieldType::PASSWORD),
            ..Default::default()
        }],
        ..Default::default()
    }]);
}

#[test]
fn single_username_server_prediction() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "1 field",
            fields: vec![FieldDataDescription {
                role: ElementRole::Username,
                form_control_type: FormControlType::kInputText,
                server_predicted_type: Some(FieldType::SINGLE_USERNAME),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Field labeled as seach field",
            fields: vec![FieldDataDescription {
                role: ElementRole::None,
                name: Some("search_bar"),
                form_control_type: FormControlType::kInputText,
                server_predicted_type: Some(FieldType::SINGLE_USERNAME),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Field with HTML type=search",
            fields: vec![FieldDataDescription {
                role: ElementRole::None,
                name: Some("mysterious_field"),
                form_control_type: FormControlType::kInputSearch,
                server_predicted_type: Some(FieldType::SINGLE_USERNAME),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Nameless field",
            fields: vec![FieldDataDescription {
                role: ElementRole::None,
                id_attribute: Some(""),
                name: Some(""),
                form_control_type: FormControlType::kInputText,
                server_predicted_type: Some(FieldType::SINGLE_USERNAME),
                ..Default::default()
            }],
            ..Default::default()
        },
    ]);
}

// When the form has both user input in password fields and single
// username server prediction, the later should be ignored  when the form is
// parsed for saving to avoid losing the password.
#[test]
fn both_single_username_and_password() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging:
            "Form with a SINGLE_USERNAME server prediction and user-typed password value.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                user_input: "typed_username",
                form_control_type: FormControlType::kInputText,
                server_predicted_type: Some(FieldType::SINGLE_USERNAME),
                ..Default::default()
            },
            FieldDataDescription {
                role_saving: ElementRole::CurrentPassword,
                user_input: "typed_password",
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        fallback_only: false,
        ..Default::default()
    }]);
}

// Invalid form URLs should cause the parser to fail.
#[test]
fn invalid_url() {
    let mut fixture = FormParserFixture::default();
    let mut prepared = fixture.get_form_data_and_expectation(&FormParsingTestCase {
        fields: vec![
            FieldDataDescription {
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    // URL comes from https://crbug.com/1075515.
    prepared.form.set_url(gurl("FilEsysteM:htTp:E=/."));
    let mut parser = fixture.new_parser();
    assert!(parser
        .parse(&prepared.form, Mode::Filling, &BTreeSet::new(), None)
        .is_none());
    assert!(parser
        .parse(&prepared.form, Mode::Saving, &BTreeSet::new(), None)
        .is_none());
}

// Searching username field should skip prediction that is less likely to be
// user interaction. For example, if a field has no user input while others
// have, the field cannot be an username field.
#[test]
fn find_username_in_html_parser_result_skip_prediction() {
    // Create a form containing username, email, id, password, submit.
    let form_desc = FormParsingTestCase {
        fields: vec![
            FieldDataDescription {
                name: Some("username"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                name: Some("email"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                name: Some("id"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                name: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
            FieldDataDescription {
                name: Some("submit"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let prepared = FormParserFixture::default().get_form_data_and_expectation(&form_desc);
    let fields = prepared.form.fields();

    // Add all form fields in ProcessedField. A user typed only into "id" and
    // "password" fields. So, the prediction for "email" field should be ignored
    // despite it is more reliable than prediction for "id" field.
    let mut processed_fields: Vec<ProcessedField<'_>> = fields
        .iter()
        .map(|field| ProcessedField {
            field,
            autocomplete_flag: AutocompleteFlag::None,
            is_password: false,
            is_predicted_as_password: false,
            server_hints_non_credential_field: false,
            accepts_webauthn_credentials: false,
            interactability: Interactability::Unlikely,
        })
        .collect();
    processed_fields[2].interactability = Interactability::Certain; // id
    processed_fields[3].interactability = Interactability::Certain; // password

    // Add predictions for "email" and "id" fields. The "email" is in front of
    // "id", indicating "email" is more reliable.
    let username_predictions = [
        fields[1].renderer_id(), // email
        fields[2].renderer_id(), // id
    ];

    // Now search the username field. The username field is supposed to be "id",
    // not "email".
    let field_data = find_username_in_html_parser_result(
        &username_predictions,
        &processed_fields,
        Interactability::Certain,
    );
    let field_data = field_data.expect("a username field");
    assert_eq!(
        "id".encode_utf16().collect::<Vec<u16>>(),
        field_data.name().to_vec()
    );
}

// Tests that the form parser is not considering fields with values consisting
// of one repeated non alphanumeric symbol for saving.
#[test]
fn skip_hidden_value_field() {
    let form_descs = [
        FormParsingTestCase {
            fields: vec![
                FieldDataDescription {
                    value: Some("foo"),
                    name: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("***********"),
                    name: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            fields: vec![
                FieldDataDescription {
                    value: Some("foo"),
                    name: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("**"),
                    name: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            fields: vec![
                FieldDataDescription {
                    value: Some("foo"),
                    name: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("••••••••"),
                    name: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ];
    for form_desc in &form_descs {
        let mut fixture = FormParserFixture::default();
        let prepared = fixture.get_form_data_and_expectation(form_desc);
        let mut parser = fixture.new_parser();
        assert!(parser
            .parse(&prepared.form, Mode::Filling, &BTreeSet::new(), None)
            .is_some());
        assert!(parser
            .parse(&prepared.form, Mode::Saving, &BTreeSet::new(), None)
            .is_none());
    }
}

// Tests that the form parser is not considering fields with values consisting
// of one repeated non alphanumeric symbol for saving.
#[test]
fn dont_skip_not_hidden_values() {
    let form_descs = [
        FormParsingTestCase {
            fields: vec![
                FieldDataDescription {
                    value: Some("foo"),
                    name: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("a*******a"),
                    name: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            fields: vec![
                FieldDataDescription {
                    value: Some("foo"),
                    name: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some(".....*****"),
                    name: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            fields: vec![
                FieldDataDescription {
                    value: Some("foo"),
                    name: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("0 0 0 0 0"),
                    name: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ];
    for form_desc in &form_descs {
        let mut fixture = FormParserFixture::default();
        let prepared = fixture.get_form_data_and_expectation(form_desc);
        let mut parser = fixture.new_parser();
        assert!(parser
            .parse(&prepared.form, Mode::Filling, &BTreeSet::new(), None)
            .is_some());
        assert!(parser
            .parse(&prepared.form, Mode::Saving, &BTreeSet::new(), None)
            .is_some());
    }
}
