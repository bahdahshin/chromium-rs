// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: CVC and IBAN fields are not passwords.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

// The parser should avoid identifying CVC fields as passwords.
#[test]
fn ignore_cvc_fields() {
    // The C++ test sets up an empty ScopedFeatureList, so every feature keeps its
    // default state.
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server hints: CREDIT_CARD_VERIFICATION_CODE.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_VERIFICATION_CODE),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            // The result should be trusted for more than just fallback, because
            // the chosen password was not a suspected CVC.
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server hints: CREDIT_CARD_STANDALONE_VERIFICATION_CODE.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(
                        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
                    ),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            // The result should be trusted for more than just fallback, because
            // the chosen password was not a suspected CVC.
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "Server hints: CREDIT_CARD_VERIFICATION_CODE on only password.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_VERIFICATION_CODE),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "Server hints: CREDIT_CARD_STANDALONE_VERIFICATION_CODE on only password.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(
                        FieldType::CREDIT_CARD_STANDALONE_VERIFICATION_CODE,
                    ),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging:
                "Name of 'verification_type' matches the CVC pattern, ignore that one.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    name: Some("verification_type"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            // The result should be trusted for more than just fallback, because
            // the chosen password was not a suspected CVC.
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Create a fallback for the only password being a CVC field.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    name: Some("verification_type"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            fallback_only: true,
            ..Default::default()
        },
    ]);
}

// The parser should avoid identifying IBAN fields as passwords.
#[test]
fn ignore_iban_fields() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server hints: IBAN_VALUE.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::IBAN_VALUE),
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
            description_for_logging: "Server hints: IBAN_VALUE on only password.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::IBAN_VALUE),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
