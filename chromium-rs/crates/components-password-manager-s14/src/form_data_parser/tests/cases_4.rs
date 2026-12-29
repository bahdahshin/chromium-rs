// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: OTP, disabled and credit card fields.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

// Checks that fields with "one-time-code" autocomplete attribute are
// not parsed as usernames or passwords.
#[test]
fn skipping_fields_with_otp_autocomplete() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "The only password field marked as OTP in autocomplete",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("one-time-code"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            fallback_only: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Non-OTP fields are considered",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("one-time-code"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("one-time-code"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(2),
            ..Default::default()
        },
    ]);
}

#[test]
fn disabled_fields() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "The disabled attribute is ignored",
        fields: vec![
            FieldDataDescription {
                is_enabled: true,
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::Username,
                is_enabled: false,
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                is_enabled: false,
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::NewPassword,
                is_enabled: true,
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        number_of_all_alternative_passwords: Some(2),
        ..Default::default()
    }]);
}

// The C++ test sets up an empty ScopedFeatureList, so every feature keeps its
// default state.
#[test]
fn skipping_fields_with_credit_card_fields() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Simple form, all fields are credit-card-related",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("cc-name"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("cc-any-string"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            fallback_only: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Non-CC fields are considered",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("cc-name"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("cc-any-string"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(2),
            ..Default::default()
        },
    ]);
}
