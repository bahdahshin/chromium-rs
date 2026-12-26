// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/autofill/core/common/form_field_data_unittest.cc`.

use super::*;
use crate::signatures::FormSignature;
use chromium_base::pickle::Pickle;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use url_s3::origin::Origin;

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `WithoutUnserializedData(FormFieldData)`: the members that a pickle does
/// not carry are set to fixed values.
fn without_unserialized_data(mut field: FormFieldData) -> FormFieldData {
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

fn fill_common_fields(data: &mut FormFieldData) {
    data.set_label(utf16("label"));
    data.set_name(utf16("name"));
    data.set_value(utf16("value"));
    data.set_form_control_type(FormControlType::kInputPassword);
    data.set_autocomplete_attribute(b"off".to_vec());
    data.set_max_length(200);
    data.set_is_autofilled_according_to_renderer(true);
    data.set_is_focusable(true);
    data.set_should_autocomplete(false);
    data.set_text_direction(TextDirection::RIGHT_TO_LEFT);
    data.set_options(vec![
        SelectOption {
            value: utf16("First"),
            text: utf16("First"),
        },
        SelectOption {
            value: utf16("Second"),
            text: utf16("Second"),
        },
    ]);
}

fn fill_version2_fields(data: &mut FormFieldData) {
    data.set_role(FormFieldData_RoleAttribute::kPresentation);
}

fn fill_version3_fields(data: &mut FormFieldData) {
    data.set_placeholder(utf16("placeholder"));
}

fn fill_version5_fields(data: &mut FormFieldData) {
    data.set_css_classes(utf16("class1 class2"));
}

fn fill_version6_fields(data: &mut FormFieldData) {
    data.set_properties_mask(
        field_properties_flags::USER_TYPED | field_properties_flags::HAD_FOCUS,
    );
}

fn fill_version7_fields(data: &mut FormFieldData) {
    data.set_id_attribute(utf16("id"));
}

fn fill_version8_fields(data: &mut FormFieldData) {
    data.set_name_attribute(utf16("name"));
}

fn fill_version10_fields(data: &mut FormFieldData) {
    data.set_nonce(utf16("nonce"));
}

// The sections that the test writes. They are the layouts that the pickle
// versions had, and are read by the sections of `deserialize_form_field_data`.

/// `WriteSection1`.
fn write_section1(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_string16(data.label());
    pickle.write_string16(data.name());
    pickle.write_string16(data.value());
    pickle.write_string(form_control_type_to_string(data.form_control_type()));
    pickle.write_string(data.autocomplete_attribute());
    pickle.write_u64(data.max_length());
    pickle.write_bool(data.is_autofilled_according_to_renderer());
}

/// `WriteSection3`: the checked and checkable flags of checkboxes and radios.
fn write_section3(pickle: &mut Pickle) {
    pickle.write_bool(false);
    pickle.write_bool(false);
}

/// `WriteSection4`: the check status.
fn write_section4(pickle: &mut Pickle) {
    pickle.write_int(0);
}

/// `WriteSection5`: focusable and should_autocomplete.
fn write_section5(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_bool(data.is_focusable());
    pickle.write_bool(data.should_autocomplete());
}

/// `WriteSection2`: text direction, then the option values, then the texts.
fn write_section2(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_int(data.text_direction() as i32);
    pickle.write_int(data.options().len() as i32);
    for option in data.options() {
        pickle.write_string16(&option.value);
    }
    pickle.write_int(data.options().len() as i32);
    for option in data.options() {
        pickle.write_string16(&option.text);
    }
}

/// `WriteVersion9Specific`: text direction, then the value and text of each option.
fn write_version9_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_int(data.text_direction() as i32);
    pickle.write_int(data.options().len() as i32);
    for option in data.options() {
        pickle.write_string16(&option.value);
        pickle.write_string16(&option.text);
    }
}

fn write_version2_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_int(data.role() as i32);
}

fn write_version3_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_string16(data.placeholder());
}

fn write_version5_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_string16(data.css_classes());
}

fn write_version6_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_u32(data.properties_mask());
}

fn write_version7_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_string16(data.id_attribute());
}

fn write_version8_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_string16(data.name_attribute());
}

fn write_version10_specific(data: &FormFieldData, pickle: &mut Pickle) {
    pickle.write_string16(data.nonce());
}

fn serialize_in_version1_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section3(pickle);
    write_section5(data, pickle);
    write_section2(data, pickle);
}

fn serialize_in_version2_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section3(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_section2(data, pickle);
}

fn serialize_in_version3_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section3(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_section2(data, pickle);
    write_version3_specific(data, pickle);
}

fn serialize_in_version4_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section4(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_section2(data, pickle);
    write_version3_specific(data, pickle);
}

fn serialize_in_version5_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section4(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_section2(data, pickle);
    write_version3_specific(data, pickle);
    write_version5_specific(data, pickle);
}

fn serialize_in_version6_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section4(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_section2(data, pickle);
    write_version3_specific(data, pickle);
    write_version5_specific(data, pickle);
    write_version6_specific(data, pickle);
}

fn serialize_in_version7_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section4(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_section2(data, pickle);
    write_version3_specific(data, pickle);
    write_version5_specific(data, pickle);
    write_version6_specific(data, pickle);
    write_version7_specific(data, pickle);
}

fn serialize_in_version8_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section4(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_section2(data, pickle);
    write_version3_specific(data, pickle);
    write_version5_specific(data, pickle);
    write_version6_specific(data, pickle);
    write_version7_specific(data, pickle);
    write_version8_specific(data, pickle);
}

fn serialize_in_version9_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section4(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_version9_specific(data, pickle);
    write_version3_specific(data, pickle);
    write_version5_specific(data, pickle);
    write_version6_specific(data, pickle);
    write_version7_specific(data, pickle);
    write_version8_specific(data, pickle);
}

fn serialize_in_version10_format(data: &FormFieldData, pickle: &mut Pickle) {
    write_section1(data, pickle);
    write_section4(pickle);
    write_section5(data, pickle);
    write_version2_specific(data, pickle);
    write_version9_specific(data, pickle);
    write_version3_specific(data, pickle);
    write_version5_specific(data, pickle);
    write_version6_specific(data, pickle);
    write_version7_specific(data, pickle);
    write_version8_specific(data, pickle);
    write_version10_specific(data, pickle);
}

/// Writes the version number, then the data of that version, and checks that
/// the field reads back the same.
fn check_deserialize_version(
    version: i32,
    data: &FormFieldData,
    serialize: fn(&FormFieldData, &mut Pickle),
) {
    let mut pickle = Pickle::new();
    pickle.write_int(version);
    serialize(data, &mut pickle);
    let mut iter = pickle.iter();
    let mut actual = FormFieldData::default();
    assert!(deserialize_form_field_data(&mut iter, &mut actual));
    assert_eq!(
        without_unserialized_data(actual),
        without_unserialized_data(data.clone())
    );
}

#[test]
fn serialize_and_deserialize() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    fill_version5_fields(&mut data);
    fill_version6_fields(&mut data);
    fill_version7_fields(&mut data);
    fill_version8_fields(&mut data);
    fill_version10_fields(&mut data);

    let mut pickle = Pickle::new();
    serialize_form_field_data(&data, &mut pickle);
    let mut iter = pickle.iter();
    let mut actual = FormFieldData::default();
    assert!(deserialize_form_field_data(&mut iter, &mut actual));
    assert_eq!(
        without_unserialized_data(actual),
        without_unserialized_data(data)
    );
}

#[test]
fn deserialize_version1() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    check_deserialize_version(1, &data, serialize_in_version1_format);
}

#[test]
fn deserialize_version2() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    check_deserialize_version(2, &data, serialize_in_version2_format);
}

#[test]
fn deserialize_version3() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    check_deserialize_version(3, &data, serialize_in_version3_format);
}

#[test]
fn deserialize_version4() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    check_deserialize_version(4, &data, serialize_in_version4_format);
}

#[test]
fn deserialize_version5() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    fill_version5_fields(&mut data);
    check_deserialize_version(5, &data, serialize_in_version5_format);
}

#[test]
fn deserialize_version6() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    fill_version5_fields(&mut data);
    fill_version6_fields(&mut data);
    check_deserialize_version(6, &data, serialize_in_version6_format);
}

#[test]
fn deserialize_version7() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    fill_version5_fields(&mut data);
    fill_version6_fields(&mut data);
    fill_version7_fields(&mut data);
    check_deserialize_version(7, &data, serialize_in_version7_format);
}

#[test]
fn deserialize_version8() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    fill_version5_fields(&mut data);
    fill_version6_fields(&mut data);
    fill_version7_fields(&mut data);
    fill_version8_fields(&mut data);
    check_deserialize_version(8, &data, serialize_in_version8_format);
}

#[test]
fn deserialize_version9() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    fill_version5_fields(&mut data);
    fill_version6_fields(&mut data);
    fill_version7_fields(&mut data);
    fill_version8_fields(&mut data);
    check_deserialize_version(9, &data, serialize_in_version9_format);
}

#[test]
fn deserialize_version10() {
    let mut data = FormFieldData::default();
    fill_common_fields(&mut data);
    fill_version2_fields(&mut data);
    fill_version3_fields(&mut data);
    fill_version5_fields(&mut data);
    fill_version6_fields(&mut data);
    fill_version7_fields(&mut data);
    fill_version8_fields(&mut data);
    fill_version10_fields(&mut data);
    check_deserialize_version(10, &data, serialize_in_version10_format);
}

// Verify that if the data isn't valid, the FormFieldData isn't populated
// during deserialization.
#[test]
fn deserialize_bad_data() {
    let mut pickle = Pickle::new();
    pickle.write_int(255);
    pickle.write_string16(&utf16("random"));
    pickle.write_string16(&utf16("data"));
    let mut iter = pickle.iter();
    let mut actual = FormFieldData::default();
    assert!(!deserialize_form_field_data(&mut iter, &mut actual));
    assert_eq!(
        without_unserialized_data(actual),
        without_unserialized_data(FormFieldData::default())
    );
}

#[test]
fn is_text_input_element() {
    let test_data = [
        (FormControlType::kInputText, true),
        (FormControlType::kInputSearch, true),
        (FormControlType::kInputTelephone, true),
        (FormControlType::kInputUrl, true),
        (FormControlType::kInputEmail, true),
        (FormControlType::kInputPassword, true),
        (FormControlType::kInputNumber, true),
        (FormControlType::kSelectOne, false),
        (FormControlType::kTextArea, false),
    ];
    for (form_control_type, expected) in test_data {
        let mut data = FormFieldData::default();
        data.set_form_control_type(form_control_type);
        assert_eq!(data.is_text_input_element(), expected);
    }
}

#[test]
fn print_shows_bounds_and_the_optional_parsed_autocomplete() {
    let mut field = FormFieldData::default();
    let printed = print_form_field_data(&field);
    assert!(printed.contains("\n  parsed_autocomplete: std::nullopt,\n"));
    assert!(printed.contains("\n  bounds: \"0,0 0x0\",\n"));

    field.set_parsed_autocomplete(Some(AutocompleteParsingResult::default()));
    let printed = print_form_field_data(&field);
    assert!(printed.contains("\n  parsed_autocomplete: std::optional(\""));
}

#[test]
fn print_quotes_the_global_id() {
    let printed = print_form_field_data(&FormFieldData::default());
    assert!(printed.contains("\n  global_id: \""));
    assert!(printed.contains("\n  host_form_id: \""));
}
