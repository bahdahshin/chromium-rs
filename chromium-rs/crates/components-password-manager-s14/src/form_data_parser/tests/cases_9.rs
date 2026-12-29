// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: username predictions and complementing results.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn username_predictions() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Username prediction overrides structure",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    predicted_username: Some(0),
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
            description_for_logging:
                "Username prediction does not override structure if empty and mode is SAVING",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    predicted_username: Some(2),
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::Username,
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
            description_for_logging: "Username prediction does not override autocomplete analysis",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    predicted_username: Some(0),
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
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Username prediction does not override server hints",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME_AND_EMAIL_ADDRESS),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    predicted_username: Some(0),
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
            description_for_logging: "Username prediction order matters",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    predicted_username: Some(1),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    predicted_username: Some(4),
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

// In some situations, server hints or autocomplete mark-up do not provide the
// username might be omitted. Sometimes this is a truthful signal (there might
// be no username despite the presence of plain text fields), but often this is
// just incomplete data. In the long term, the server hints should be complete
// and also cover cases when the autocomplete mark-up is lacking; at that point,
// the parser should just trust that the signal is truthful. Until then,
// however, the parser is trying to complement the signal with its structural
// heuristics.
#[test]
fn complementing_results() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging:
                "Current password from autocomplete analysis, username from basic heuristics",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "New and confirmation passwords from server, username from basic heuristics",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::NEW_PASSWORD),
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "No password from server still means. Username hint from server is used.",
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
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
