// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: the readonly status, and empty values.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_field_data::field_properties_flags;

use super::super::ReadonlyPasswordFields;
use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

// Check that "readonly status" is reported accordingly.
#[test]
fn readonly_status() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server predictions prevent heuristics from using readonly.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: true,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            readonly_status: Some(ReadonlyPasswordFields::NoHeuristics),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "Autocomplete attributes prevent heuristics from using readonly.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: true,
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            readonly_status: Some(ReadonlyPasswordFields::NoHeuristics),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "No password fields are a special case of not going through local heuristics.",
            fields: vec![FieldDataDescription {
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            }],
            readonly_status: Some(ReadonlyPasswordFields::NoHeuristics),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "No readonly passwords ignored.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    // While readonly, this field is not ignored because it was
                    // autofilled before.
                    is_readonly: true,
                    properties_mask: field_properties_flags::AUTOFILLED_ON_PAGE_LOAD,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    is_readonly: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            readonly_status: Some(ReadonlyPasswordFields::NoneIgnored),
            form_has_autofilled_value: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Some readonly passwords ignored.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    is_readonly: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: false,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            readonly_status: Some(ReadonlyPasswordFields::SomeIgnored),
            // The result should be trusted for more than just fallback, because
            // the chosen password was not readonly.
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "All readonly passwords ignored, only returned as a fallback.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    is_readonly: true,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            readonly_status: Some(ReadonlyPasswordFields::AllIgnored),
            fallback_only: true,
            ..Default::default()
        },
    ]);
}

// Check that empty values are ignored when parsing for saving.
#[test]
fn no_empty_values() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server hints overridden for non-empty values.",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_filling: ElementRole::NewPassword,
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Autocomplete attributes overridden for non-empty values.",
            fields: vec![
                FieldDataDescription {
                    role_filling: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    value: Some(""),
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role_saving: ElementRole::Username,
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
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            is_new_password_reliable: Some(true),
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Structure heuristics overridden for non-empty values.",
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
                FieldDataDescription {
                    role_filling: ElementRole::NewPassword,
                    value: Some(""),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
