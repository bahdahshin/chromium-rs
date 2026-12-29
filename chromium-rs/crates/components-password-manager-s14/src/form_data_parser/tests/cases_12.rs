// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: server hints that win over the autocomplete
//! attributes.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

// The parser should avoid identifying NOT_USERNAME fields as usernames despite
// autocomplete attribute.
#[test]
fn not_username_field_despite_autocompelte_atrribute() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server hints: NOT_USERNAME.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::NOT_USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server hints: NOT_USERNAME on only username.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::None,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::NOT_USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            fallback_only: false,
            ..Default::default()
        },
    ]);
}

// The parser should avoid identifying NOT_PASSWORD fields as passwords.
#[test]
fn not_password_field_despite_autocomplete_attribute() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server hints: NOT_PASSWORD.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::NOT_PASSWORD),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("new-password"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::NOT_PASSWORD),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::NOT_PASSWORD),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server hints: NOT_PASSWORD on only password.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::NOT_PASSWORD),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

// The parser should avoid identifying ONE_TIME_CODE fields as passwords.
#[test]
fn one_time_code_field_despite_autocomplete_attribute() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server hints: ONE_TIME_CODE.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ONE_TIME_CODE),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server hints: ONE_TIME_CODE on only password.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ONE_TIME_CODE),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
