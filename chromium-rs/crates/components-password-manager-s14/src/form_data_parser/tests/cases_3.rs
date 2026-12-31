// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: autocomplete attributes, and fields that are
//! skipped for OTP, disabled and credit card fields.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn test_autocomplete() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging:
                "All alternative password autocomplete attributes and some fields without autocomplete",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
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
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("np"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::ConfirmationPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("np"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            // 4 distinct password values in 5 password fields
            number_of_all_alternative_passwords: Some(4),
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Non-password autocomplete attributes are skipped",
            fields: vec![
                FieldDataDescription {
                    autocomplete_attribute: Some("email"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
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
                // NB: 'password' is not a valid autocomplete type hint.
                FieldDataDescription {
                    autocomplete_attribute: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(3),
            number_of_all_alternative_usernames: Some(2),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Basic heuristics kick in if autocomplete analysis fails",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("email"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                // NB: 'password' is not a valid autocomplete type hint.
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Partial autocomplete analysis doesn't fail if no passwords are found",
            // The attribute 'username' is used even if there was no password
            // marked up.
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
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
            description_for_logging: "Multiple username autocomplete attributes, fallback to base heuristics",
            fields: vec![
                FieldDataDescription {
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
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
            description_for_logging: "Parsing complex autocomplete attributes",
            fields: vec![
                // Valid information about form sections, in addition to the
                // username hint.
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("section-test billing username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                // Valid information about form sections, in addition to the
                // username hint.
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("new-password current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Ignored autocomplete attributes",
            fields: vec![
                // 'off' is ignored.
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("off"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                // Invalid composition, the parser ignores all but the last
                // token.
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("new-password abc"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Swapped username/password autocomplete attributes",
            // Swap means ignoring autocomplete analysis and falling back to basic
            // heuristics.
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Autocomplete mark-up overrides visibility",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    is_focusable: false,
                    autocomplete_attribute: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: true,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: false,
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Autocomplete single username",
            fields: vec![FieldDataDescription {
                role: ElementRole::Username,
                is_focusable: false,
                autocomplete_attribute: Some("username"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            }],
            ..Default::default()
        },
    ]);
}
