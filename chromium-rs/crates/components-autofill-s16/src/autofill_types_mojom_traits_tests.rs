// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `autofill_types_mojom_traits_unittest.cc`.
//!
//! The C++ tests send each value through a Mojo pipe with
//! `mojo::test::SerializeAndDeserialize`. Here the value is converted to its
//! Mojo message and back, which is what the pipe does.
//!
//! The fixtures are local copies of the helpers of
//! `components/autofill/core/common/autofill_test_util.cc` and
//! `components/autofill/core/browser/test_utils/autofill_form_test_util.h` that
//! these tests use. The copies build the same values, with two differences:
//! the parsed autocomplete attribute of an empty attribute is `None`, and the
//! origins of the form are left empty. Neither is sent over Mojo, and the tests
//! do not compare them.

use chromium_base::token::UnguessableToken;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types as mojom;
use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use components_autofill_s10::form_data_predictions::FormDataPredictions;
use components_autofill_s10::form_field_data_predictions::FormFieldDataPredictions;
use components_autofill_s12::password_form_fill_data::{
    PasswordAndMetadata, PasswordFormFillData, PasswordSuggestionRequest, TriggeringField,
};
use components_autofill_s3::unique_ids::{FieldRendererId, FormRendererId, LocalFrameToken};
use components_autofill_s5::email_verification_params::EmailVerificationParams;
use components_autofill_s5::password_form_generation_data::PasswordFormGenerationData;
use components_autofill_s8::autocomplete_parsing_result::AutocompleteParsingResult;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::{
    field_properties_flags, FormFieldData, SelectOption,
};
use components_autofill_s9::password_generation_util::PasswordGenerationUIData;
use ui_gfx_s2::geometry::rect_f::RectF;
use url_parse_s1::gurl;

use super::*;

/// `kOptions` of the C++ test.
const OPTIONS: [&str; 4] = ["Option1", "Option2", "Option3", "Option4"];

/// `test::MakeLocalFrameToken()` without randomization: the token of
/// `base::UnguessableToken::CreateForTesting(98765, 43210)`.
fn make_local_frame_token() -> LocalFrameToken {
    LocalFrameToken::from_unguessable(
        UnguessableToken::deserialize(98765, 43210).expect("the test token is not zero"),
    )
}

/// `test::CreateTestSelectField` with `FormControlType::kSelectOne`, whose
/// options take their value and their text from the two lists.
fn create_test_select_field(
    label: &str,
    name: &str,
    value: &str,
    values: &[&str],
    contents: &[&str],
) -> FormFieldData {
    let mut field = FormFieldData::new();
    field.set_label(label.encode_utf16().collect());
    field.set_name(name.encode_utf16().collect());
    field.set_value(value.encode_utf16().collect());
    field.set_form_control_type(mojom::FormControlType::kSelectOne);
    field.set_max_length(0);
    field.set_options(
        values
            .iter()
            .zip(contents.iter())
            .map(|(option_value, option_content)| SelectOption {
                value: option_value.encode_utf16().collect(),
                text: option_content.encode_utf16().collect(),
            })
            .collect(),
    );
    field
}

/// `test::CreateTestDatalistField`: a text field with datalist options.
fn create_test_datalist_field(
    label: &str,
    name: &str,
    value: &str,
    values: &[&str],
    labels: &[&str],
) -> FormFieldData {
    let mut field = FormFieldData::new();
    field.set_label(label.encode_utf16().collect());
    field.set_name(name.encode_utf16().collect());
    field.set_value(value.encode_utf16().collect());
    field.set_form_control_type(mojom::FormControlType::kInputText);
    field.set_datalist_options(
        values
            .iter()
            .zip(labels.iter())
            .map(|(entry_value, entry_label)| SelectOption {
                value: entry_value.encode_utf16().collect(),
                text: entry_label.encode_utf16().collect(),
            })
            .collect(),
    );
    field
}

/// `test::CreateTestAddressFormData`: an address form with eleven fields. The
/// fields get renderer ids in order, after the id of the form.
fn create_test_address_form_data() -> FormData {
    let fields = [
        (
            "First Name",
            "firstname",
            mojom::FormControlType::kInputText,
        ),
        (
            "Middle Name",
            "middlename",
            mojom::FormControlType::kInputText,
        ),
        ("Last Name", "lastname", mojom::FormControlType::kInputText),
        (
            "Address Line 1",
            "addr1",
            mojom::FormControlType::kInputText,
        ),
        (
            "Address Line 2",
            "addr2",
            mojom::FormControlType::kInputText,
        ),
        ("City", "city", mojom::FormControlType::kInputText),
        ("State", "state", mojom::FormControlType::kInputText),
        ("Postal Code", "zipcode", mojom::FormControlType::kInputText),
        ("Country", "country", mojom::FormControlType::kInputText),
        (
            "Phone Number",
            "phonenumber",
            mojom::FormControlType::kInputTelephone,
        ),
        ("Email", "email", mojom::FormControlType::kInputEmail),
    ];
    let form_renderer_id = FormRendererId::new(1);
    let mut form = FormData::new();
    form.set_name("MyForm".encode_utf16().collect());
    form.set_url(gurl("https://myform.com/form.html"));
    form.set_action(gurl("https://myform.com/submit.html"));
    form.set_renderer_id(form_renderer_id);
    form.set_host_frame(make_local_frame_token());
    form.set_button_titles(vec![(
        "Submit".encode_utf16().collect(),
        mojom::ButtonTitleType::BUTTON_ELEMENT_SUBMIT_TYPE,
    )]);
    form.set_is_action_empty(true);
    form.set_submission_event(mojom::SubmissionIndicatorEvent::SAME_DOCUMENT_NAVIGATION);
    let form_fields = fields
        .iter()
        .enumerate()
        .map(|(index, (label, name, control_type))| {
            let mut field = FormFieldData::new();
            field.set_label(label.encode_utf16().collect());
            field.set_name(name.encode_utf16().collect());
            field.set_form_control_type(*control_type);
            field.set_renderer_id(FieldRendererId::new(2 + index as u64));
            field.set_host_form_id(form_renderer_id);
            field.set_host_frame(make_local_frame_token());
            field
        })
        .collect();
    form.set_fields(form_fields);
    form
}

/// The values of a form field that Mojo does not send, cleared as the C++
/// `WithoutUnserializedData` does.
fn field_without_unserialized_data(field: &FormFieldData) -> FormFieldData {
    let mut out = field.clone();
    out.set_host_frame(LocalFrameToken::empty());
    out
}

/// Checks that a form field came through the pipe, and is equal to the input
/// without the values that are not sent.
fn expect_form_field_data(input: &FormFieldData, passed: &FormFieldData) {
    assert!(passed.host_frame().is_empty());
    assert_eq!(
        form_field_data_to_mojom(&field_without_unserialized_data(input)),
        form_field_data_to_mojom(passed)
    );
}

/// Checks that a form came through the pipe, and is equal to the input without
/// the values that are not sent.
fn expect_form_data(input: &FormData, passed: &FormData) {
    assert!(passed.host_frame().is_empty());
    let mut expected = input.clone();
    expected.set_host_frame(LocalFrameToken::empty());
    let expected_fields: Vec<FormFieldData> = input
        .fields()
        .iter()
        .map(field_without_unserialized_data)
        .collect();
    expected.set_fields(expected_fields);
    assert_eq!(form_data_to_mojom(&expected), form_data_to_mojom(passed));
}

/// The wire form of a value that is sent and read back, which must not fail.
fn round_trip_form_data(input: &FormData) -> FormData {
    form_data_from_mojom(&form_data_to_mojom(input)).expect("the form reads back")
}

fn field_predictions(signature: &str) -> FormFieldDataPredictions {
    FormFieldDataPredictions {
        host_form_signature: "TestHostFormSignature".to_string(),
        host_form_structural_signature: "TestHostFormStructuralSignature".to_string(),
        signature: signature.to_string(),
        heuristic_type: "TestHeuristicType".to_string(),
        server_type: Some("TestServerType".to_string()),
        html_type: "TestHtmlType".to_string(),
        overall_type: "TestOverallType".to_string(),
        format_string: "TestFormatString".to_string(),
        parseable_name: "TestParseableName".to_string(),
        section: "TestSection".to_string(),
        rank: 0,
        rank_in_signature_group: 1,
        rank_in_host_form: 2,
        rank_in_host_form_signature_group: 3,
        did_trigger_javascript_autofill: true,
        ..FormFieldDataPredictions::default()
    }
}

fn create_password_form_fill_data() -> PasswordFormFillData {
    let mut fill_data = PasswordFormFillData {
        form_renderer_id: FormRendererId::new(1234),
        url: gurl("https://foo.com/"),
        username_element_renderer_id: FieldRendererId::new(1),
        password_element_renderer_id: FieldRendererId::new(2),
        ..PasswordFormFillData::default()
    };
    fill_data.preferred_login = PasswordAndMetadata {
        username_value: "TestUsernameFieldValue".encode_utf16().collect(),
        password_value: "TestPasswordFieldValue".encode_utf16().collect(),
        realm: "https://foo.com/".to_string(),
        uses_account_store: true,
        ..PasswordAndMetadata::default()
    };
    fill_data.additional_logins.push(PasswordAndMetadata {
        username_value: "Tom".encode_utf16().collect(),
        password_value: "Tom_Password".encode_utf16().collect(),
        realm: "https://foo.com/".to_string(),
        uses_account_store: false,
        ..PasswordAndMetadata::default()
    });
    fill_data.additional_logins.push(PasswordAndMetadata {
        username_value: "Jerry".encode_utf16().collect(),
        password_value: "Jerry_Password".encode_utf16().collect(),
        realm: "https://bar.com/".to_string(),
        uses_account_store: true,
        ..PasswordAndMetadata::default()
    });
    fill_data.wait_for_username = true;
    fill_data.has_omitted_credentials = true;
    fill_data
}

fn create_password_generation_ui_data() -> PasswordGenerationUIData {
    PasswordGenerationUIData {
        bounds: RectF::from_xywh(1.0, 1.0, 200.0, 100.0),
        max_length: 20,
        generation_element: "generation_element".encode_utf16().collect(),
        generation_element_id: FieldRendererId::default(),
        is_generation_element_password_type: false,
        text_direction: TextDirection::RIGHT_TO_LEFT,
        form_data: create_test_address_form_data(),
        generation_rejected: false,
    }
}

fn create_triggering_field() -> TriggeringField {
    TriggeringField {
        element_id: components_autofill_s3::unique_ids::GlobalId {
            frame_token: LocalFrameToken::empty(),
            renderer_id: FieldRendererId::new(123),
        },
        trigger_source: mojom::AutofillSuggestionTriggerSource::kFormControlElementClicked,
        text_direction: TextDirection::RIGHT_TO_LEFT,
        typed_username: "username".encode_utf16().collect(),
        show_webauthn_credentials: true,
        show_identity_credentials: true,
        bounds: RectF::default(),
    }
}

fn create_password_suggestion_request() -> PasswordSuggestionRequest {
    let form_data = create_test_address_form_data();
    let username_field_id = form_data.fields()[0].renderer_id();
    let password_field_id = form_data.fields()[1].renderer_id();
    PasswordSuggestionRequest {
        field: create_triggering_field(),
        form_data,
        username_field_id: components_autofill_s3::unique_ids::GlobalId {
            frame_token: LocalFrameToken::empty(),
            renderer_id: username_field_id,
        },
        password_field_id: components_autofill_s3::unique_ids::GlobalId {
            frame_token: LocalFrameToken::empty(),
            renderer_id: password_field_id,
        },
    }
}

#[test]
fn pass_form_field_data() {
    let mut input =
        create_test_select_field("TestLabel", "TestName", "TestValue", &OPTIONS, &OPTIONS);
    // Set other attributes to check if they are passed correctly.
    input.set_host_frame(make_local_frame_token());
    input.set_name("name".encode_utf16().collect());
    input.set_id_attribute("id".encode_utf16().collect());
    input.set_name_attribute("name".encode_utf16().collect());
    input.set_value("value".encode_utf16().collect());
    input.set_form_control_type(mojom::FormControlType::kInputText);
    input.set_autocomplete_attribute(b"on".to_vec());
    input.set_parsed_autocomplete(Some(AutocompleteParsingResult {
        section: "autocomplete_section".to_string(),
        mode: mojom::HtmlFieldMode::kShipping,
        field_type: mojom::HtmlFieldType::kAddressLine1,
        ..AutocompleteParsingResult::default()
    }));
    input.set_pattern("a pattern".encode_utf16().collect());
    input.set_placeholder("placeholder".encode_utf16().collect());
    input.set_css_classes("class1".encode_utf16().collect());
    input.set_aria_label("aria label".encode_utf16().collect());
    input.set_aria_description("aria description".encode_utf16().collect());
    input.set_renderer_id(FieldRendererId::new(1234));
    input.set_host_form_id(FormRendererId::new(123));
    input.set_max_length(12345);
    input.set_is_autofilled_according_to_renderer(true);
    input.set_should_autocomplete(true);
    input.set_role(mojom::FormFieldData_RoleAttribute::kPresentation);
    input.set_text_direction(TextDirection::RIGHT_TO_LEFT);
    input.set_properties_mask(field_properties_flags::HAD_FOCUS);
    input.set_user_input("TestTypedValue".encode_utf16().collect());
    input.set_bounds(RectF::from_xywh(1.0, 2.0, 10.0, 100.0));
    assert!(!input.host_frame().is_empty());

    let passed = form_field_data_from_mojom(&form_field_data_to_mojom(&input))
        .expect("the field reads back");
    expect_form_field_data(&input, &passed);
}

#[test]
fn pass_datalist_form_field_data() {
    let mut input = create_test_datalist_field(
        "DatalistLabel",
        "DatalistName",
        "DatalistValue",
        &OPTIONS,
        &OPTIONS,
    );
    // Set other attributes to check if they are passed correctly.
    input.set_host_frame(make_local_frame_token());
    input.set_renderer_id(FieldRendererId::new(1234));
    input.set_id_attribute("id".encode_utf16().collect());
    input.set_name_attribute("name".encode_utf16().collect());
    input.set_autocomplete_attribute(b"on".to_vec());
    input.set_parsed_autocomplete(None);
    input.set_pattern("a pattern".encode_utf16().collect());
    input.set_placeholder("placeholder".encode_utf16().collect());
    input.set_css_classes("class1".encode_utf16().collect());
    input.set_aria_label("aria label".encode_utf16().collect());
    input.set_aria_description("aria description".encode_utf16().collect());
    input.set_max_length(12345);
    input.set_is_autofilled_according_to_renderer(true);
    input.set_should_autocomplete(true);
    input.set_role(mojom::FormFieldData_RoleAttribute::kPresentation);
    input.set_text_direction(TextDirection::RIGHT_TO_LEFT);
    input.set_properties_mask(field_properties_flags::HAD_FOCUS);
    input.set_user_input("TestTypedValue".encode_utf16().collect());
    input.set_bounds(RectF::from_xywh(1.0, 2.0, 10.0, 100.0));
    assert!(!input.host_frame().is_empty());

    let passed = form_field_data_from_mojom(&form_field_data_to_mojom(&input))
        .expect("the field reads back");
    expect_form_field_data(&input, &passed);
}

#[test]
fn pass_form_data() {
    let mut input = create_test_address_form_data();
    input.set_username_predictions(vec![
        FieldRendererId::new(1),
        FieldRendererId::new(13),
        FieldRendererId::new(2),
    ]);
    let mut button_titles = input.button_titles().clone();
    button_titles.push((
        "Sign-up".encode_utf16().collect(),
        mojom::ButtonTitleType::BUTTON_ELEMENT_SUBMIT_TYPE,
    ));
    input.set_button_titles(button_titles);
    assert!(!input.host_frame().is_empty());

    let passed = round_trip_form_data(&input);
    expect_form_data(&input, &passed);
}

#[test]
fn pass_form_field_data_predictions() {
    let input = field_predictions("TestSignature");
    let wire = form_field_data_predictions_to_mojom(&input);
    assert_eq!(input, form_field_data_predictions_from_mojom(&wire));
}

#[test]
fn pass_form_data_predictions() {
    let mut input = FormDataPredictions {
        data: create_test_address_form_data(),
        signature: "TestSignature".to_string(),
        alternative_signature: "TestAlternativeSignature".to_string(),
        structural_form_signature: "TestStructuralFormSignature".to_string(),
        fields: Vec::new(),
    };
    input.fields.push(field_predictions("Tom"));
    input.fields.push(field_predictions("Jerry"));
    input.fields.push(field_predictions("NoOne"));

    let passed = form_data_predictions_from_mojom(&form_data_predictions_to_mojom(&input))
        .expect("the predictions read back");
    expect_form_data(&input.data, &passed.data);
    assert_eq!(input.signature, passed.signature);
    assert_eq!(input.alternative_signature, passed.alternative_signature);
    assert_eq!(
        input.structural_form_signature,
        passed.structural_form_signature
    );
    assert_eq!(input.fields, passed.fields);
}

#[test]
fn pass_password_form_fill_data() {
    let input = create_password_form_fill_data();
    let passed = password_form_fill_data_from_mojom(&password_form_fill_data_to_mojom(&input))
        .expect("the fill data reads back");
    assert_eq!(input.form_renderer_id, passed.form_renderer_id);
    assert_eq!(
        input.username_element_renderer_id,
        passed.username_element_renderer_id
    );
    assert_eq!(
        input.password_element_renderer_id,
        passed.password_element_renderer_id
    );
    assert_eq!(input.preferred_login, passed.preferred_login);
    assert_eq!(input.additional_logins, passed.additional_logins);
    assert_eq!(input.wait_for_username, passed.wait_for_username);
    assert_eq!(
        input.has_omitted_credentials,
        passed.has_omitted_credentials
    );
}

#[test]
fn password_form_generation_data() {
    let input = PasswordFormGenerationData {
        new_password_renderer_id: FieldRendererId::new(1234),
        confirmation_password_renderer_id: FieldRendererId::new(5789),
    };
    let passed =
        password_form_generation_data_from_mojom(&password_form_generation_data_to_mojom(&input));
    assert_eq!(
        input.new_password_renderer_id,
        passed.new_password_renderer_id
    );
    assert_eq!(
        input.confirmation_password_renderer_id,
        passed.confirmation_password_renderer_id
    );
}

#[test]
fn pass_password_generation_ui_data() {
    let input = create_password_generation_ui_data();
    let passed =
        password_generation_ui_data_from_mojom(&password_generation_ui_data_to_mojom(&input))
            .expect("the UI data reads back");
    assert_eq!(input.bounds, passed.bounds);
    assert_eq!(input.max_length, passed.max_length);
    assert_eq!(input.generation_element, passed.generation_element);
    assert_eq!(
        input.is_generation_element_password_type,
        passed.is_generation_element_password_type
    );
    assert_eq!(input.text_direction, passed.text_direction);
    expect_form_data(&input.form_data, &passed.form_data);
}

#[test]
fn pass_password_suggestion_request() {
    let input = create_password_suggestion_request();
    let passed =
        password_suggestion_request_from_mojom(&password_suggestion_request_to_mojom(&input))
            .expect("the request reads back");
    assert_eq!(input.field.element_id, passed.field.element_id);
    assert_eq!(input.field.trigger_source, passed.field.trigger_source);
    assert_eq!(input.field.text_direction, passed.field.text_direction);
    assert_eq!(input.field.typed_username, passed.field.typed_username);
    assert_eq!(
        input.field.show_webauthn_credentials,
        passed.field.show_webauthn_credentials
    );
    assert_eq!(
        input.field.show_identity_credentials,
        passed.field.show_identity_credentials
    );
    assert_eq!(input.field.bounds, passed.field.bounds);
    expect_form_data(&input.form_data, &passed.form_data);
    assert!(passed.username_field_id.frame_token.is_empty());
    assert!(passed.password_field_id.frame_token.is_empty());
    assert_eq!(
        input.username_field_id.renderer_id,
        passed.username_field_id.renderer_id
    );
    assert_eq!(
        input.password_field_id.renderer_id,
        passed.password_field_id.renderer_id
    );
}

#[test]
fn autocomplete_parsing_result() {
    // Simulate a parsed "section-test name webauthn webidentity" attribute.
    let original = AutocompleteParsingResult {
        section: "section-test".to_string(),
        mode: mojom::HtmlFieldMode::kNone,
        field_type: mojom::HtmlFieldType::kName,
        webauthn: true,
        webidentity: true,
        email_verification_token: true,
    };
    let copy =
        autocomplete_parsing_result_from_mojom(&autocomplete_parsing_result_to_mojom(&original));
    assert_eq!(original, copy);
}

#[test]
#[should_panic(expected = "Grouped credentials must be stripped")]
fn password_and_metadata_rejects_grouped_affiliation() {
    let grouped = PasswordAndMetadata {
        username_value: "grouped_user".encode_utf16().collect(),
        realm: "https://grouped.example/".to_string(),
        is_grouped_affiliation: true,
        ..PasswordAndMetadata::default()
    };
    // The C++ CHECK stops the process before anything is sent.
    let _ = password_and_metadata_to_mojom(&grouped);
}

#[test]
fn email_verification_params() {
    let cases = [
        EmailVerificationParams {
            nonce: String::new(),
            accepted_algs: None,
        },
        EmailVerificationParams {
            nonce: "nonce1".to_string(),
            accepted_algs: None,
        },
        EmailVerificationParams {
            nonce: "nonce2".to_string(),
            accepted_algs: Some(Vec::new()),
        },
        EmailVerificationParams {
            nonce: "nonce3".to_string(),
            accepted_algs: Some(vec!["ML-DSA-44".to_string(), "RS256".to_string()]),
        },
    ];
    for original in cases {
        let copy =
            email_verification_params_from_mojom(&email_verification_params_to_mojom(&original))
                .expect("the params read back");
        assert_eq!(original, copy);
    }
}

#[test]
fn email_verification_params_rejects_oversized() {
    let long_string = "a".repeat(K_MAX_STRING_LENGTH as usize + 1);
    let cases = [
        EmailVerificationParams {
            nonce: long_string.clone(),
            accepted_algs: None,
        },
        EmailVerificationParams {
            nonce: "nonce".to_string(),
            accepted_algs: Some(vec![
                "a".to_string();
                K_MAX_EMAIL_VERIFICATION_ACCEPTED_ALGS + 1
            ]),
        },
        EmailVerificationParams {
            nonce: "nonce".to_string(),
            accepted_algs: Some(vec!["ES256".to_string(), long_string]),
        },
    ];
    for original in cases {
        assert_eq!(
            None,
            email_verification_params_from_mojom(&email_verification_params_to_mojom(&original))
        );
    }
}
