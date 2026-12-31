// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: wrong autocomplete attributes, username
//! predictions and webauthn credentials.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

// Tests that 'new-password' autocomplete attribute is ignored when two
// or more fields that have it have different values.
#[test]
fn autocomplete_attributes_error() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Wrong autocomplete attributes, 2 fields.",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::NewPassword,
                    role_saving: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("oldpass"),
                    name: Some("password1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::ConfirmationPassword,
                    role_saving: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("newpass"),
                    name: Some("password2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Wrong autocomplete attributes, 3 fields.",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::NewPassword,
                    role_saving: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("oldpass"),
                    name: Some("password1"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::ConfirmationPassword,
                    role_saving: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("newpass"),
                    name: Some("password2"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::ConfirmationPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("newpass"),
                    name: Some("password3"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

// Tests that if the field is parsed as username based on server predictions,
// than it cannot be picked as password based on local heuristics.
#[test]
fn username_with_type_password_and_server_predictions() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Username with server predictions and type 'password'",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                value: Some("testusername"),
                name: Some("field1"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::USERNAME),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("testpass"),
                name: Some("field2"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}

// Tests that if a field is marked as autofill="webauthn" then the
// `accepts_webauthn_credentials` flag is set.
#[test]
fn accepts_webauthn_credentials() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Field tagged with autofill=\"webauthn\"",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                autocomplete_attribute: Some("webauthn"),
                value: Some("rosalina"),
                name: Some("username"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("luma"),
                name: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        accepts_webauthn_credentials: true,
        ..Default::default()
    }]);
}
