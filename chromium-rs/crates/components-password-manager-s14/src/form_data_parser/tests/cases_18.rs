// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: webauthn credentials, and the username detection
//! method when the username is found by server predictions or stored usernames.

use std::collections::BTreeSet;

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_data::FormData;
use url_parse_s1::gurl;

use super::super::{Mode, UsernameDetectionMethod};
use super::fixture::{
    create_field, ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase,
};

// Tests that if there is a single field marked as autofill="webauthn" then the
// form is parsed and the `accepts_webauthn_credentials` flag is set.
// Regression test for crbug.com/1366006.
#[test]
fn single_field_accepts_webauthn_credentials() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Single field tagged with autofill=\"webauthn\"",
        fields: vec![FieldDataDescription {
            role_filling: ElementRole::Webauthn,
            autocomplete_attribute: Some("webauthn"),
            value: Some("rosalina"),
            name: Some("username"),
            form_control_type: FormControlType::kInputText,
            ..Default::default()
        }],
        accepts_webauthn_credentials: true,
        ..Default::default()
    }]);
}

// Tests that if a field is marked as autocomplete="username webauthn" then the
// `accepts_webauthn_credentials` flag is set.
#[test]
fn accepts_username_webauthn_credentials() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Field tagged with autocomplete=\"username webauthn\"",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                autocomplete_attribute: Some("username webauthn"),
                value: Some("rosalina"),
                name: Some("username"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("luma"),
                name: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                ..Default::default()
            },
        ],
        accepts_webauthn_credentials: true,
        ..Default::default()
    }]);
}

// Tests that no field is classified as new password for filling scenario if a
// field is marked as autocomplete="username webauthn".
#[test]
fn no_new_password_on_webauthn_form() {
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        description_for_logging: "Field tagged with autocomplete=\"webauthn\"",
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                autocomplete_attribute: Some("username webauthn"),
                value: Some("rosalina"),
                name: Some("username"),
                form_control_type: FormControlType::kInputText,
                ..Default::default()
            },
            FieldDataDescription {
                role_filling: ElementRole::CurrentPassword,
                role_saving: ElementRole::NewPassword,
                value: Some("luma"),
                name: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                ..Default::default()
            },
        ],
        accepts_webauthn_credentials: true,
        ..Default::default()
    }]);
}

// Tests that if a username field was found by server prediction then the
// `username_detection_method` enum is correctly set.
#[test]
fn username_found_by_server_predictions() {
    let test_case = FormParsingTestCase {
        description_for_logging: "Username with server predictions",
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
    };
    let mut fixture = FormParserFixture::default();
    let prepared = fixture.get_form_data_and_expectation(&test_case);
    let mut parser = fixture.new_parser();
    parser.set_server_predictions(prepared.server_predictions.clone());
    let result = parser.parse_and_return_parsing_result(
        &prepared.form,
        Mode::Saving,
        &BTreeSet::new(),
        Some(super::fixture::TEST_UKM_SOURCE_ID),
    );
    assert_eq!(
        result.username_detection_method,
        UsernameDetectionMethod::ServerSidePrediction
    );
}

#[test]
fn base_heuristics_find_username_field_with_stored_username() {
    let mut fixture = FormParserFixture::default();
    let username: Vec<u16> = "the_username".encode_utf16().collect();
    let mut form_data = FormData::new();
    form_data.set_url(gurl("https://www.example.com"));
    let fields = vec![
        create_field(&mut fixture, FormControlType::kInputText, "the_username"),
        create_field(&mut fixture, FormControlType::kInputText, ""),
        create_field(&mut fixture, FormControlType::kInputPassword, ""),
    ];
    let username_renderer_id = fields[0].renderer_id();
    form_data.set_fields(fields);

    let mut parser = fixture.new_parser();
    let stored_usernames = BTreeSet::from([username.clone()]);
    let result = parser.parse_and_return_parsing_result(
        &form_data,
        Mode::Filling,
        &stored_usernames,
        Some(super::fixture::TEST_UKM_SOURCE_ID),
    );
    let password_form = result.password_form.expect("a password form");
    assert_eq!(
        result.username_detection_method,
        UsernameDetectionMethod::BaseHeuristic
    );
    assert_eq!(password_form.username_value, username);
    assert!(password_form.has_username_element());
    assert_eq!(
        password_form.username_element_renderer_id,
        username_renderer_id
    );
}
