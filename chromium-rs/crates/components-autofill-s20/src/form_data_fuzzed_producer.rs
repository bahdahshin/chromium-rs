// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/form_data_fuzzed_producer.h` and
//! `.cc`.
//!
//! The C++ reads its input from libFuzzer's `FuzzedDataProvider`, a header that
//! is not in the source tree. The methods that the file uses are the trait
//! [`FuzzedDataProvider`], which the caller implements.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FormFieldData;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// The methods of libFuzzer's `FuzzedDataProvider` that
/// `GenerateFormData` uses.
pub trait FuzzedDataProvider {
    /// `ConsumeRandomLengthString()`: arbitrary bytes, with a length that the
    /// provider chooses.
    fn consume_random_length_string(&mut self) -> Vec<u8>;

    /// `ConsumeIntegralInRange<size_t>(min, max)`: a value in `min..=max`.
    fn consume_integral_in_range(&mut self, min: usize, max: usize) -> usize;

    /// `ConsumeIntegral<uint8_t>()`.
    fn consume_integral_u8(&mut self) -> u8;

    /// `ConsumeEnum<T>()` for an enum whose underlying type is `int32_t`. The
    /// value is returned as the number, which need not be a listed enumerator.
    fn consume_enum_i32(&mut self) -> i32;
}

/// `ConsumeU16String`: the bytes of a random-length string read as UTF-16 code
/// units in little-endian order. The result is arbitrary, not necessarily valid
/// UTF-16. An odd last byte is dropped.
fn consume_u16_string(provider: &mut dyn FuzzedDataProvider) -> Vec<u16> {
    // The provider picks the length of the string, as the C++ does.
    let bytes = provider.consume_random_length_string();
    bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

/// `ConsumeFormControlType`: a random enumerator that `FormControlType` lists,
/// since the enum has gaps in its numbers.
fn consume_form_control_type(provider: &mut dyn FuzzedDataProvider) -> FormControlType {
    loop {
        if let Some(result) = FormControlType::from_i32(provider.consume_enum_i32()) {
            return result;
        }
    }
}

/// `FindNthUnusedRendererId(unused_ids, n)`: takes the `n`th id out of
/// `unused_ids`, by moving the last id into its place. Returns `None` if `n` is
/// out of range, and then `unused_ids` is not changed.
pub fn find_nth_unused_renderer_id(
    unused_ids: &mut Vec<FieldRendererId>,
    n: usize,
) -> Option<FieldRendererId> {
    if n >= unused_ids.len() {
        return None;
    }
    let last = unused_ids.len() - 1;
    unused_ids.swap(n, last);
    unused_ids.pop()
}

/// `GenerateFormData(provider)`: a `FormData` built from the values of
/// `provider`.
pub fn generate_form_data(provider: &mut dyn FuzzedDataProvider) -> FormData {
    let url_functions = Url::default();
    let mut result = FormData::new();
    result.set_name(consume_u16_string(provider));
    result.set_action(GURL::from_bytes(
        &url_functions,
        &provider.consume_random_length_string(),
    ));
    result.set_url(GURL::from_bytes(
        &url_functions,
        &provider.consume_random_length_string(),
    ));
    let main_frame_url = GURL::from_bytes(&url_functions, &provider.consume_random_length_string());
    result.set_main_frame_origin(Origin::create(&url_functions, &main_frame_url));

    // Determine how many fields this form will have. Pick a low value because
    // after the fuzzer's seed is exhausted, all will be 0s anyway.
    let number_of_fields = provider.consume_integral_in_range(0, 15);

    // The renderer ids that no field has yet. The null id, then 1 to the number
    // of fields.
    let mut unused_renderer_ids = vec![FieldRendererId::default()];
    for i in 1..=number_of_fields {
        unused_renderer_ids.push(FieldRendererId::new(i as u64));
    }

    let mut fields: Vec<FormFieldData> = (0..number_of_fields)
        .map(|_| FormFieldData::new())
        .collect();
    let mut first_field_with_same_value: Option<usize> = None;
    for i in 0..number_of_fields {
        // Batch the bits of one byte, because each one of the booleans would
        // otherwise need its own call.
        let bools = provider.consume_integral_u8();
        // All instances with `same_value_field` true share the same value.
        let same_value_field = bools & 1 != 0;
        // Empty values are interesting from the parsing perspective. Ensure that
        // at least half of the cases ends up with an empty value.
        let force_empty_value = bools & 2 != 0;
        fields[i].set_is_focusable(bools & 4 != 0);
        fields[i].set_form_control_type(consume_form_control_type(provider));
        fields[i].set_autocomplete_attribute(provider.consume_random_length_string());
        fields[i].set_label(consume_u16_string(provider));
        fields[i].set_name(consume_u16_string(provider));
        let name = fields[i].name().to_vec();
        fields[i].set_name_attribute(name);
        fields[i].set_id_attribute(consume_u16_string(provider));
        let index = provider.consume_integral_in_range(0, unused_renderer_ids.len() - 1);
        let renderer_id = find_nth_unused_renderer_id(&mut unused_renderer_ids, index);
        fields[i].set_renderer_id(renderer_id.unwrap_or_default());
        if same_value_field {
            match first_field_with_same_value {
                None => first_field_with_same_value = Some(i),
                Some(first) => {
                    let value = fields[first].value().to_vec();
                    fields[i].set_value(value);
                }
            }
        } else if !force_empty_value {
            fields[i].set_value(consume_u16_string(provider));
        }
    }

    result.set_fields(fields);
    result
}
