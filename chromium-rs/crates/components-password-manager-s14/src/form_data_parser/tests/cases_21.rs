// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: server overrides and conflicting predictions of
//! model, server and heuristics.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn model_predictions_and_manual_overrides() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server overrides have priority over model predictions.",
            fields: vec![FieldDataDescription {
                role: ElementRole::NewPassword,
                value: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                is_server_override: true,
                model_predicted_type: Some(FieldType::PASSWORD),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server override is respected when it says the field is not related to passwords.",
            fields: vec![FieldDataDescription {
                value: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::CREDIT_CARD_VERIFICATION_CODE),
                is_server_override: true,
                model_predicted_type: Some(FieldType::PASSWORD),
                manual_generation_enabled: Some(false),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Nothing happens when the model prediction matches the override.",
            fields: vec![FieldDataDescription {
                role: ElementRole::NewPassword,
                value: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                is_server_override: true,
                model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Manual generation enabled fields are handled correctly when model predictions are overridden.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::NO_SERVER_DATA),
                    model_predicted_type: Some(FieldType::USERNAME),
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::NO_SERVER_DATA),
                    model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    is_server_override: true,
                    model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                    manual_generation_enabled: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

#[test]
fn model_predictions_webauthn_rationalization() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Mispredicted login form.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username webauthn"),
                    value: Some("username"),
                    form_control_type: FormControlType::kInputText,
                    model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password webauthn"),
                    value: Some("password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                    ..Default::default()
                },
            ],
            accepts_webauthn_credentials: true,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Single field tagged with autofill=\"webauthn\"",
            fields: vec![FieldDataDescription {
                role_filling: ElementRole::Webauthn,
                autocomplete_attribute: Some("webauthn"),
                value: Some("rosalina"),
                name: Some("username"),
                form_control_type: FormControlType::kInputText,
                model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                ..Default::default()
            }],
            accepts_webauthn_credentials: true,
            ..Default::default()
        },
    ]);
}

#[test]
fn conflicting_username_and_password() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging:
            "Conflicting model (USERNAME) and server (PASSWORD) predictions on the same field.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::PASSWORD),
                model_predicted_type: Some(FieldType::USERNAME),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::NewPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::PASSWORD),
                model_predicted_type: None,
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}

#[test]
fn conflicting_password_and_new_password_with_confirmation() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Conflicting model (NEW_PASSWORD) and server (PASSWORD) predictions on the same field, with confirmation present.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::PASSWORD),
                model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::NewPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                model_predicted_type: None,
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}

#[test]
fn conflicting_password_and_new_password_without_confirmation() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Conflicting model (NEW_PASSWORD) and server (PASSWORD) predictions on the same field, without confirmation.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::PASSWORD),
                model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::NewPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                model_predicted_type: None,
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}

#[test]
fn conflicting_new_password_and_confirmation_password() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Conflicting model (NEW_PASSWORD) and server (CONFIRMATION_PASSWORD) predictions on the same field.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::CONFIRMATION_PASSWORD),
                model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::NewPassword,
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                model_predicted_type: None,
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}

#[test]
fn heuristics_conflict_sanitizes_role() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Conflicting heuristic prediction (PASSWORD) and HTML context prediction (USERNAME) on the same field.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                form_control_type: FormControlType::kInputPassword,
                predicted_username: Some(0),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::NewPassword,
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);
}
