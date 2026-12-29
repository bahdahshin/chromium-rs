// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: the interactability of fields.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s8::form_field_data::field_properties_flags;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn interactability() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "If all fields are hidden, all are considered",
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
            description_for_logging: "If some fields are hidden, only visible are considered",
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
            number_of_all_alternative_passwords: Some(2),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "If user typed somewhere, only typed-into fields are considered, even if not currently visible",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    is_focusable: false,
                    properties_mask: field_properties_flags::USER_TYPED,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: true,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: true,
                    properties_mask: field_properties_flags::AUTOFILLED,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    is_focusable: true,
                    properties_mask: field_properties_flags::USER_TYPED,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            number_of_all_alternative_passwords: Some(3),
            form_has_autofilled_value: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Interactability for usernames is only considered before the first relevant password. That way, if, e.g., the username gets filled and hidden (to let the user enter password), and there is another text field visible below, the maximum Interactability won't end up being kPossible, which would exclude the hidden username.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    is_focusable: false,
                    properties_mask: field_properties_flags::AUTOFILLED,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_focusable: true,
                    properties_mask: field_properties_flags::AUTOFILLED,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_focusable: true,
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
            ],
            form_has_autofilled_value: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Interactability also matters for HTML classifier.",
            fields: vec![
                FieldDataDescription {
                    is_focusable: false,
                    form_control_type: FormControlType::kInputText,
                    predicted_username: Some(0),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::Username,
                    is_focusable: true,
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
    ]);
}
