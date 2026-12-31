// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: the histogram of the username detection method,
//! the submission event, the signon realm and typed values.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    FormControlType, SubmissionIndicatorEvent,
};
use components_autofill_s4::field_types::FieldType;
use url_parse_s1::gurl;

use super::super::UsernameDetectionMethod;
use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

#[test]
fn histograms_for_username_detection_method() {
    let cases = [
        (
            FormParsingTestCase {
                description_for_logging: "No username",
                fields: vec![FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    form_control_type: FormControlType::kInputPassword,
                    server_predicted_type: Some(FieldType::PASSWORD),
                    ..Default::default()
                }],
                ..Default::default()
            },
            UsernameDetectionMethod::NoUsernameDetected,
        ),
        (
            FormParsingTestCase {
                description_for_logging: "Reporting server analysis",
                fields: vec![
                    FieldDataDescription {
                        role: ElementRole::Username,
                        form_control_type: FormControlType::kInputText,
                        server_predicted_type: Some(FieldType::USERNAME),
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
            UsernameDetectionMethod::ServerSidePrediction,
        ),
        (
            FormParsingTestCase {
                description_for_logging: "Reporting autocomplete analysis",
                fields: vec![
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
            UsernameDetectionMethod::AutocompleteAttribute,
        ),
        (
            FormParsingTestCase {
                description_for_logging: "Reporting HTML classifier",
                fields: vec![
                    FieldDataDescription {
                        role: ElementRole::Username,
                        form_control_type: FormControlType::kInputText,
                        predicted_username: Some(0),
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
            UsernameDetectionMethod::HtmlBasedClassifier,
        ),
        (
            FormParsingTestCase {
                description_for_logging: "Reporting basic heuristics",
                fields: vec![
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
                ],
                ..Default::default()
            },
            UsernameDetectionMethod::BaseHeuristic,
        ),
        (
            FormParsingTestCase {
                description_for_logging: "Mixing server analysis on password and HTML classifier on username is reported as HTML classifier",
                fields: vec![
                    FieldDataDescription {
                        role: ElementRole::Username,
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
            UsernameDetectionMethod::HtmlBasedClassifier,
        ),
        (
            FormParsingTestCase {
                description_for_logging: "Mixing autocomplete analysis on password and basic heuristics on username is reported as basic heuristics",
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
            UsernameDetectionMethod::BaseHeuristic,
        ),
    ];
    for (parsing_data, expected_method) in cases {
        // Each case has its own histograms, as a new HistogramTester has in C++.
        let mut fixture = FormParserFixture::default();
        let description = parsing_data.description_for_logging;
        fixture.check_test_data(&[parsing_data]);
        // Expect two samples, because parsing is done once for filling and once
        // for saving mode.
        let name = "PasswordManager.UsernameDetectionMethod";
        assert_eq!(fixture.histograms.total(name), 2, "{description}");
        assert_eq!(
            fixture.histograms.count(name, expected_method as i64),
            2,
            "{description}"
        );
    }
}

#[test]
fn submission_event() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Sign-in form, submission event is not None",
        fields: vec![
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
        ],
        submission_event: SubmissionIndicatorEvent::XHR_SUCCEEDED,
        ..Default::default()
    }]);
}

#[test]
fn get_signon_realm() {
    let test_cases = [
        ("http://example.com/", "http://example.com/"),
        ("http://example.com/signup", "http://example.com/"),
        ("https://google.com/auth?a=1#b", "https://google.com/"),
    ];
    for (input, expected_output) in test_cases {
        let input_url = gurl(input);
        assert_eq!(
            expected_output,
            super::super::get_signon_realm(&input_url),
            "Input: {input}"
        );
    }
}

#[test]
fn typed_values() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Form with changed by JavaScript values",
            // Tests that typed values are taken as username, password and
            // new password instead of values that are set by JavaScript.
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    value: Some("js_username"),
                    user_input: "typed_username",
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    value: Some("js_password"),
                    user_input: "typed_password",
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some("js_new_password"),
                    user_input: "typed_new_password",
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Form with cleared by JavaScript values",
            // Tests that typed values are taken as username, password and
            // new password instead of values that are cleared by JavaScript.
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    autocomplete_attribute: Some("username"),
                    value: Some(""),
                    user_input: "typed_username",
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    value: Some(""),
                    user_input: "typed_password",
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some(""),
                    user_input: "typed_new_password",
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Form autocomplete with cleared by JavaScript values",
            // Username autocomplete tests that typed values are taken as
            // username, password and new password instead of values that are
            // cleared by JavaScript.
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::Username,
                    value: Some(""),
                    user_input: "typed_username",
                    form_control_type: FormControlType::kInputText,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::CurrentPassword,
                    autocomplete_attribute: Some("current-password"),
                    value: Some(""),
                    user_input: "typed_password",
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    autocomplete_attribute: Some("new-password"),
                    value: Some(""),
                    user_input: "typed_new_password",
                    form_control_type: FormControlType::kInputPassword,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}
