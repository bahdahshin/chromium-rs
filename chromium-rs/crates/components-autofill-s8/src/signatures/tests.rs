// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/autofill/core/common/signatures_unittest.cc`.

use super::*;
use crate::form_data::FormData;
use crate::form_field_data::FormFieldData;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::HashState;
use crypto_s1::primitives::HmacState;
use crypto_s1::reference::{digest, Alg};
use url_parse_s1::gurl;

/// SHA-1 from the reference implementation, for the known answers.
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }

    fn digest_size(&self) -> usize {
        20
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 {
            data: self.data.clone(),
        })
    }
}

/// The primitives of the tests. Only SHA-1 is used by these tests.
struct ReferencePrimitives;

impl ObsoletePrimitives for ReferencePrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        panic!("MD5 is not used by these tests")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        panic!("HMAC is not used by these tests")
    }
}

/// The C++ `test_api(form).Append(field)`.
fn append(form: &mut FormData, field: FormFieldData) {
    form.mutable_fields().push(field);
}

fn field_of_type(form_control_type: FormControlType) -> FormFieldData {
    let mut field = FormFieldData::default();
    field.set_form_control_type(form_control_type);
    field
}

fn sha1_64(input: &str) -> u64 {
    str_to_hash_64_bit(&ReferencePrimitives, input.as_bytes())
}

#[test]
fn strip_digits() {
    let mut actual_form = FormData::default();
    actual_form.set_url(gurl("http://foo.com"));
    actual_form.set_name("form_name_12345".encode_utf16().collect());

    let mut field1 = field_of_type(FormControlType::kInputText);
    field1.set_name("field_name_12345".encode_utf16().collect());
    append(&mut actual_form, field1);

    let mut field2 = field_of_type(FormControlType::kInputText);
    field2.set_name("field_name_1234".encode_utf16().collect());
    append(&mut actual_form, field2);

    // Sequences of 5 digits or longer should be stripped.
    let mut expected_form = actual_form.clone();
    expected_form.set_name("form_name_".encode_utf16().collect());
    expected_form.mutable_fields()[0].set_name("field_name_".encode_utf16().collect());

    assert_eq!(
        calculate_form_signature(&ReferencePrimitives, &expected_form).value(),
        calculate_form_signature(&ReferencePrimitives, &actual_form).value()
    );
    assert_eq!(
        sha1_64("http://foo.com&form_name_&field_name_&field_name_1234"),
        calculate_form_signature(&ReferencePrimitives, &actual_form).value()
    );
}

#[test]
fn alternative_form_signature_large() {
    let mut large_form = FormData::default();
    large_form.set_url(gurl("http://foo.com/login?q=a#ref"));
    append(&mut large_form, field_of_type(FormControlType::kInputText));
    append(&mut large_form, field_of_type(FormControlType::kInputText));
    append(&mut large_form, field_of_type(FormControlType::kInputEmail));
    append(
        &mut large_form,
        field_of_type(FormControlType::kInputTelephone),
    );

    // Alternative form signature string of a form with more than two fields
    // should only concatenate scheme, host, and field types.
    assert_eq!(
        sha1_64("http://foo.com&text&text&email&tel"),
        calculate_alternative_form_signature(&ReferencePrimitives, &large_form).value()
    );
}

#[test]
fn alternative_form_signature_small_path() {
    let mut small_form_path = FormData::default();
    small_form_path.set_url(gurl("http://foo.com/login?q=a#ref"));
    append(
        &mut small_form_path,
        field_of_type(FormControlType::kInputText),
    );
    append(
        &mut small_form_path,
        field_of_type(FormControlType::kInputText),
    );

    // Alternative form signature string of a form with 2 fields or less should
    // concatenate scheme, host, field types, and path if it is non-empty.
    assert_eq!(
        sha1_64("http://foo.com&text&text/login"),
        calculate_alternative_form_signature(&ReferencePrimitives, &small_form_path).value()
    );
}

#[test]
fn alternative_form_signature_small_ref() {
    let mut small_form_ref = FormData::default();
    small_form_ref.set_url(gurl("http://foo.com?q=a#ref"));
    append(
        &mut small_form_ref,
        field_of_type(FormControlType::kInputText),
    );
    append(
        &mut small_form_ref,
        field_of_type(FormControlType::kInputText),
    );

    // Alternative form signature string of a form with 2 fields or less and
    // without a path should concatenate scheme, host, field types, and reference
    // if it is non-empty.
    assert_eq!(
        sha1_64("http://foo.com&text&text#ref"),
        calculate_alternative_form_signature(&ReferencePrimitives, &small_form_ref).value()
    );
}

#[test]
fn alternative_form_signature_small_query() {
    let mut small_form_query = FormData::default();
    small_form_query.set_url(gurl("http://foo.com?q=a"));
    append(
        &mut small_form_query,
        field_of_type(FormControlType::kInputText),
    );
    append(
        &mut small_form_query,
        field_of_type(FormControlType::kInputText),
    );

    // Alternative form signature string of a form with 2 fields or less and
    // without a path or reference should concatenate scheme, host, field types,
    // and query if it is non-empty.
    assert_eq!(
        sha1_64("http://foo.com&text&text?q=a"),
        calculate_alternative_form_signature(&ReferencePrimitives, &small_form_query).value()
    );
}

#[test]
fn structural_form_signature_small() {
    // Test with a small form (<= 2 fields).
    let mut small_form = FormData::default();
    small_form.set_url(gurl("http://foo.com/login?q=a#ref"));
    append(&mut small_form, field_of_type(FormControlType::kInputText));
    append(&mut small_form, field_of_type(FormControlType::kInputEmail));

    // Structural form signature string of a form with 2 fields or less should
    // only concatenate scheme, host, and field types. It should not include
    // path, ref or query.
    assert_eq!(
        sha1_64("http://foo.com&text&email"),
        calculate_structural_form_signature(&ReferencePrimitives, &small_form).value()
    );
}

#[test]
fn structural_form_signature_large() {
    // Test with a large form (> 2 fields).
    let mut large_form = FormData::default();
    large_form.set_url(gurl("http://foo.com/login?q=a#ref"));
    append(&mut large_form, field_of_type(FormControlType::kInputText));
    append(&mut large_form, field_of_type(FormControlType::kInputEmail));
    append(
        &mut large_form,
        field_of_type(FormControlType::kInputTelephone),
    );

    // Structural form signature string of a form with more than two fields
    // should only concatenate scheme, host, and field types.
    assert_eq!(
        sha1_64("http://foo.com&text&email&tel"),
        calculate_structural_form_signature(&ReferencePrimitives, &large_form).value()
    );
}

#[test]
fn str_to_hash_known_answers() {
    let p = &ReferencePrimitives;
    assert_eq!(str_to_hash_64_bit(p, b""), 0xda39_a3ee_5e6b_4b0d);
    assert_eq!(str_to_hash_32_bit(p, b""), 0xda39_a3ee);
    assert_eq!(str_to_hash_3_bit(p, b""), 6);
    assert_eq!(str_to_hash_3_bit_utf16(p, &[]), 6);

    assert_eq!(str_to_hash_64_bit(p, b"abc"), 0xa999_3e36_4706_816a);
    assert_eq!(str_to_hash_32_bit(p, b"abc"), 0xa999_3e36);
    assert_eq!(str_to_hash_3_bit(p, b"abc"), 5);
    let abc: Vec<u16> = "abc".encode_utf16().collect();
    assert_eq!(str_to_hash_3_bit_utf16(p, &abc), 5);

    let fox = b"The quick brown fox jumps over the lazy dog";
    assert_eq!(str_to_hash_64_bit(p, fox), 0x2fd4_e1c6_7a2d_28fc);
    assert_eq!(str_to_hash_32_bit(p, fox), 0x2fd4_e1c6);
    assert_eq!(str_to_hash_3_bit(p, fox), 1);
    let fox16: Vec<u16> = "The quick brown fox jumps over the lazy dog"
        .encode_utf16()
        .collect();
    assert_eq!(str_to_hash_3_bit_utf16(p, &fox16), 1);
}
