// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/autofill/core/common/form_data_unittest.cc`.

use super::*;
use crate::form_field_data::{serialize_form_field_data, FormFieldData, SelectOption};
use crate::signatures::FormSignature;
use chromium_base::pickle::Pickle;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use url_parse_s1::{gurl, Url};

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Compares every member of two forms, as the C++ `FormDataEq` does.
fn assert_form_data_eq(actual: &FormData, expected: &FormData) {
    assert_eq!(actual.host_frame(), expected.host_frame());
    assert_eq!(actual.renderer_id(), expected.renderer_id());
    assert_eq!(actual.child_frames(), expected.child_frames());
    assert_eq!(actual.fields(), expected.fields());
    assert_eq!(actual.id_attribute(), expected.id_attribute());
    assert_eq!(actual.name_attribute(), expected.name_attribute());
    assert_eq!(actual.name(), expected.name());
    assert_eq!(actual.button_titles(), expected.button_titles());
    assert_eq!(actual.url(), expected.url());
    assert_eq!(actual.full_url(), expected.full_url());
    assert_eq!(actual.action(), expected.action());
    assert_eq!(actual.is_action_empty(), expected.is_action_empty());
    assert_eq!(actual.main_frame_origin(), expected.main_frame_origin());
    assert_eq!(actual.submission_event(), expected.submission_event());
    assert_eq!(
        actual.username_predictions(),
        expected.username_predictions()
    );
    assert_eq!(
        actual.is_gaia_with_skip_save_password_form(),
        expected.is_gaia_with_skip_save_password_form()
    );
    assert_eq!(
        actual.likely_contains_captcha(),
        expected.likely_contains_captcha()
    );
    assert_eq!(actual.version(), expected.version());
}

/// `WithoutUnserializedData(FormData)`: the members that a pickle does not
/// carry are set to fixed values, so that forms can be compared.
fn without_unserialized_data(mut form: FormData) -> FormData {
    form.set_url(GURL::empty_gurl().clone());
    form.set_full_url(GURL::empty_gurl().clone());
    form.set_main_frame_origin(Origin::create_from_normalized_tuple(
        b"http".to_vec(),
        b"placeholder".to_vec(),
        80,
    ));
    form.set_host_frame(LocalFrameToken::empty());
    for field in form.mutable_fields() {
        *field = without_unserialized_data_field(field.clone());
    }
    form
}

/// `WithoutUnserializedData(FormFieldData)`.
fn without_unserialized_data_field(mut field: FormFieldData) -> FormFieldData {
    field.set_host_frame(LocalFrameToken::empty());
    field.set_host_form_signature(FormSignature::default());
    field.set_host_form_structural_signature(FormSignature::default());
    field.set_origin(Origin::create_from_normalized_tuple(
        b"http".to_vec(),
        b"placeholder".to_vec(),
        80,
    ));
    field
}

/// The `Url` that parses the URLs of the tests, for the `deps` argument.
fn deps() -> Url<'static> {
    Url::default()
}

/// Writes the fields of a form in the layout of the versions 1 to 8.
fn write_fields(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(form_data.fields().len() as i32);
    for field in form_data.fields() {
        serialize_form_field_data(field, pickle);
    }
}

/// `SerializeInVersion1Format`.
fn serialize_in_version1_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(1);
    pickle.write_string16(form_data.name());
    pickle.write_string16(&utf16("POST"));
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    pickle.write_bool(true); // Used to be |user_submitted|, which was removed.
    write_fields(form_data, pickle);
}

/// `SerializeInVersion2Format`.
fn serialize_in_version2_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(2);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    pickle.write_bool(true); // Used to be |user_submitted|, which was removed.
    write_fields(form_data, pickle);
}

/// `SerializeInVersion3Format`.
fn serialize_in_version3_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(3);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    pickle.write_bool(true); // Used to be |user_submitted|, which was removed.
    write_fields(form_data, pickle);
    pickle.write_bool(false); // Used to be `is_form_tag`, which was removed.
}

/// `SerializeInVersion4Format`.
fn serialize_in_version4_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(4);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    write_fields(form_data, pickle);
    pickle.write_bool(false); // Used to be `is_form_tag`, which was removed.
}

/// `SerializeInVersion5Format`.
fn serialize_in_version5_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(5);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    write_fields(form_data, pickle);
    pickle.write_bool(false); // Used to be `is_form_tag`, which was removed.
    pickle.write_bool(true); // is_formless_checkout.
}

/// `SerializeInVersion6Format`.
fn serialize_in_version6_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(6);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    write_fields(form_data, pickle);
    pickle.write_bool(false); // Used to be `is_form_tag`, which was removed.
    pickle.write_bool(true); // is_formless_checkout.
    pickle.write_string(form_data.main_frame_origin().serialize());
}

/// `SerializeInVersion7Format`.
fn serialize_in_version7_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(7);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    write_fields(form_data, pickle);
    pickle.write_bool(false); // Used to be `is_form_tag`, which was removed.
    pickle.write_string(form_data.main_frame_origin().serialize());
}

/// `SerializeInVersion8Format`.
fn serialize_in_version8_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_int(8);
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    write_fields(form_data, pickle);
    pickle.write_string(form_data.main_frame_origin().serialize());
}

/// `SerializeIncorrectFormat`: a pickle without a version number.
fn serialize_incorrect_format(form_data: &FormData, pickle: &mut Pickle) {
    pickle.write_string16(form_data.name());
    pickle.write_string(form_data.url().spec());
    pickle.write_string(form_data.action().spec());
    pickle.write_bool(true); // Used to be |user_submitted|, which was removed.
    write_fields(form_data, pickle);
}

fn fill_in_dummy_form_data(data: &mut FormData) {
    data.set_name(utf16("name"));
    data.set_url(gurl("https://example.com"));
    data.set_action(gurl("https://example.com/action"));
    data.set_main_frame_origin(Origin::create(&deps(), &gurl("https://origin-example.com")));

    let mut field_data = FormFieldData::default();
    field_data.set_label(utf16("label"));
    field_data.set_name(utf16("name"));
    field_data.set_value(utf16("value"));
    field_data.set_form_control_type(FormControlType::kInputPassword);
    field_data.set_autocomplete_attribute(b"off".to_vec());
    field_data.set_max_length(200);
    field_data.set_is_autofilled_according_to_renderer(true);
    field_data.set_is_focusable(true);
    field_data.set_should_autocomplete(false);
    field_data.set_text_direction(TextDirection::RIGHT_TO_LEFT);
    field_data.set_options(vec![
        SelectOption {
            value: utf16("First"),
            text: utf16("First"),
        },
        SelectOption {
            value: utf16("Second"),
            text: utf16("Second"),
        },
    ]);
    data.mutable_fields().push(field_data.clone());

    // Change a few fields.
    field_data.set_max_length(150);
    field_data.set_options(vec![SelectOption {
        value: utf16("Third"),
        text: utf16("Third"),
    }]);
    data.mutable_fields().push(field_data);
}

/// Deserializes the pickle, and returns the result with the pickle's outcome.
fn deserialize(pickle: &Pickle) -> (bool, FormData) {
    let mut iter = pickle.iter();
    let mut actual = FormData::default();
    let ok = deserialize_form_data(&deps(), &mut iter, &mut actual);
    (ok, actual)
}

#[test]
fn serialize_and_deserialize() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_form_data(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v1_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version1_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v2_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version2_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v3_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version3_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v3_deserialize_v_current_is_form_tag_false() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    data.set_renderer_id(FormRendererId::default());
    let mut pickle = Pickle::new();
    serialize_in_version3_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v4_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version4_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v5_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version5_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v6_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version6_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v7_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version7_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_v8_deserialize_v_current() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_in_version8_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(data),
    );
}

#[test]
fn serialize_incorrect_format_and_deserialize() {
    let mut data = FormData::default();
    fill_in_dummy_form_data(&mut data);
    let mut pickle = Pickle::new();
    serialize_incorrect_format(&data, &mut pickle);
    let (ok, actual) = deserialize(&pickle);
    assert!(!ok);
    assert_form_data_eq(
        &without_unserialized_data(actual),
        &without_unserialized_data(FormData::default()),
    );
}
