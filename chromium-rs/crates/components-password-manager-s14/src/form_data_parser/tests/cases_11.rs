// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: credit card, SSN, OTP and not-password fields,
//! and the server hints that mark usernames as not usernames.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn server_hints_for_cvc_fields_override_autocomplete() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Credit card server hints override autocomplete=*-password",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("current-password"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_NUMBER),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    autocomplete_attribute: Some("new-password"),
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
            fallback_only: false,
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Server hint turns autocomplete=cc-csc into a password field",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("cc-csc"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                },
            ],
            fallback_only: false,
            ..Default::default()
        },
    ]);
}

// The parser should avoid identifying Credit Card Number fields as passwords
// if the server identifies the fields as CC Number fields. This should be
// relatively safe as it should be unlikely that the server misclassifies a
// field as a CC Number field.
#[test]
fn cc_number() {
    // The C++ test sets up an empty ScopedFeatureList, so every feature keeps its
    // default state.
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Server hints: CREDIT_CARD_NUMBER.",
            fields: vec![
                FieldDataDescription {
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_NUMBER),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Name of 'ccnumber' matches the CC Number regex pattern (but there is no confirmation from the server), ignore that one.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    name: Some("ccnumber"),
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        // Server prediction `CREDIT_CARD_VERIFICATION_CODE` or
        // `CREDIT_CARD_NUMBER` on the password field must force Password Manager
        // to ignore the password field completely.
        FormParsingTestCase {
            description_for_logging: "Example where CC Number and Expiration date are both password fields.",
            fields: vec![
                FieldDataDescription {
                    name: Some("cardholder"),
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_NAME_FULL),
                    ..Default::default()
                },
                FieldDataDescription {
                    name: Some("ccnumber"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_NUMBER),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
                FieldDataDescription {
                    name: Some("expiration"),
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_EXP_DATE_4_DIGIT_YEAR),
                    ..Default::default()
                },
                FieldDataDescription {
                    name: Some("cvc"),
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::CREDIT_CARD_VERIFICATION_CODE),
                    manual_generation_enabled: Some(false),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

#[test]
fn ssn_and_otp() {
    let mut fixture = FormParserFixture::default();
    for field_name in [
        "SocialSecurityNumber",
        "OneTimePassword",
        "SMS-token",
        "otp-code",
        "input_SMS",
        "second.factor",
        "2FA",
        "Sms{Otp}",
        "login$$verif_vcode",
    ] {
        fixture.check_test_data(&[
            FormParsingTestCase {
                description_for_logging: "Field name matches the SSN/OTP pattern,Ignore that one.",
                fields: vec![
                    FieldDataDescription {
                        role: ElementRole::Username,
                        form_control_type: FormControlType::kInputText,
                        ..Default::default()
                    },
                    FieldDataDescription {
                        name: Some(field_name),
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
                // there is an actual password field present.
                fallback_only: false,
                ..Default::default()
            },
            FormParsingTestCase {
                description_for_logging:
                    "Create a fallback for the only password field being an SSN/OTP field.",
                fields: vec![
                    FieldDataDescription {
                        role: ElementRole::Username,
                        form_control_type: FormControlType::kInputText,
                        ..Default::default()
                    },
                    FieldDataDescription {
                        role: ElementRole::CurrentPassword,
                        name: Some(field_name),
                        form_control_type: FormControlType::kInputPassword,
                        ..Default::default()
                    },
                ],
                fallback_only: true,
                ..Default::default()
            },
        ]);
    }
}

#[test]
fn otp_regex_metric() {
    let mut fixture = FormParserFixture::default();
    fixture.check_test_data(&[FormParsingTestCase {
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                name: Some("OneTimePassword"),
                form_control_type: FormControlType::kInputPassword,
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
    }]);
    // Two samples because `check_test_data` parses the form in two modes:
    // filling and saving.
    let name = "PasswordManager.ParserDetectedOtpFieldWithRegex";
    assert_eq!(fixture.histograms.total(name), 2);
    assert_eq!(fixture.histograms.count(name, 1), 2);
}

// The parser should avoid identifying NOT_PASSWORD fields as passwords.
#[test]
fn not_password_field() {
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
fn one_time_code_field() {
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

// The parser should avoid identifying ONE_TIME_CODE fields as usernames.
#[test]
fn one_time_code_field_not_username() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Server hints: ONE_TIME_CODE.",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                form_control_type: FormControlType::kInputText,
                server_predicted_type: Some(FieldType::ONE_TIME_CODE),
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
    }]);
}

// The parser should avoid identifying NOT_USERNAME fields as usernames.
#[test]
fn not_username_field() {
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
                    role: ElementRole::None,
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
        FormParsingTestCase {
            description_for_logging: "Server hints: NOT_USERNAME, despite 'predicted_username'.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::None,
                    form_control_type: FormControlType::kInputText,
                    server_predicted_type: Some(FieldType::NOT_USERNAME),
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
            fallback_only: false,
            ..Default::default()
        },
    ]);
}
