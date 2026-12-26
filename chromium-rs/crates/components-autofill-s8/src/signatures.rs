// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/signatures.h` and `.cc`.
//!
//! The signatures are SHA-1 based. SHA-1 is computed by the primitives that
//! the caller passes in as `&dyn ObsoletePrimitives`, so every function that
//! hashes takes them as `deps`.

use crate::form_data::FormData;
use crate::form_field_data::{form_control_type_to_string, FormFieldData};
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

/// `FormSignature`: `base::IdTypeU64<FormSignatureMarker>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormSignature(u64);

impl FormSignature {
    /// `IdType(value)`.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// `value()`.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// `FieldSignature`: `base::IdTypeU32<FieldSignatureMarker>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldSignature(u32);

impl FieldSignature {
    /// `IdType(value)`.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// `value()`.
    pub const fn value(self) -> u32 {
        self.0
    }
}

/// `StripDigitsIfRequired`: a copy of `input` without the runs of 5 or more
/// consecutive ASCII digits.
fn strip_digits_if_required(input: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if !input[i].is_ascii_digit() {
            result.push(input[i]);
            i += 1;
            continue;
        }
        // A run of digits from `i`. Runs shorter than 5 are kept.
        let run_len = input[i..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if run_len < 5 {
            result.extend_from_slice(&input[i..i + run_len]);
        }
        i += run_len;
    }
    result
}

/// `GetDOMFormName`: the name of the form in the DOM. The Linux and ChromeOS
/// branch: the name is returned unchanged. The iOS branch, which drops the
/// synthetic `gChrome~form~` names, is not ported.
pub fn get_dom_form_name(form_name: &[u8]) -> Vec<u8> {
    form_name.to_vec()
}

/// `FormControlType`s of the fields that are part of the form signatures.
/// `kInputDate` and `kSyntheticSelectOne` are not, and give `false`.
fn is_control_type_in_signature(field_type: FormControlType) -> bool {
    match field_type {
        FormControlType::kInputDate | FormControlType::kSyntheticSelectOne => false,
        FormControlType::kContentEditable
        | FormControlType::kInputEmail
        | FormControlType::kInputMonth
        | FormControlType::kInputNumber
        | FormControlType::kInputPassword
        | FormControlType::kInputSearch
        | FormControlType::kInputTelephone
        | FormControlType::kInputText
        | FormControlType::kInputUrl
        | FormControlType::kSelectOne
        | FormControlType::kTextArea => true,
    }
}

/// `CalculateAlternativeFormSignatureBase`: scheme, host and the field types.
fn calculate_alternative_form_signature_base(form_data: &FormData) -> Vec<u8> {
    let mut scheme: &[u8] = form_data.action().scheme();
    let mut host: &[u8] = form_data.action().host();

    // If target host or scheme is empty, set scheme and host of source url.
    // This is done to match the Toolbar's behavior.
    if scheme.is_empty() || host.is_empty() {
        scheme = form_data.url().scheme();
        host = form_data.url().host();
    }

    let mut form_signature_field_types = Vec::new();
    for field in form_data.fields() {
        if is_control_type_in_signature(field.form_control_type()) {
            // The string representation of the FormControlType is used,
            // because changing the signature algorithm is non-trivial.
            form_signature_field_types.push(b'&');
            form_signature_field_types.extend_from_slice(
                form_control_type_to_string(field.form_control_type()).as_bytes(),
            );
        }
    }

    let mut out = Vec::new();
    out.extend_from_slice(scheme);
    out.extend_from_slice(b"://");
    out.extend_from_slice(host);
    out.extend_from_slice(&form_signature_field_types);
    out
}

/// `CalculateFormSignature`: the signature from the scheme, the host, the
/// form name and the names of the fields.
pub fn calculate_form_signature(
    deps: &dyn ObsoletePrimitives,
    form_data: &FormData,
) -> FormSignature {
    let target_url = form_data.action();
    let source_url = form_data.url();
    let mut scheme: &[u8] = target_url.scheme();
    let mut host: &[u8] = target_url.host();

    // If target host or scheme is empty, set scheme and host of source url.
    // This is done to match the Toolbar's behavior.
    if scheme.is_empty() || host.is_empty() {
        scheme = source_url.scheme();
        host = source_url.host();
    }

    let mut form_signature_field_names = Vec::new();
    for field in form_data.fields() {
        if is_control_type_in_signature(field.form_control_type()) {
            form_signature_field_names.push(b'&');
            form_signature_field_names.extend(strip_digits_if_required(
                String::from_utf16_lossy(field.name()).as_bytes(),
            ));
        }
    }

    let form_name = strip_digits_if_required(&get_dom_form_name(
        String::from_utf16_lossy(form_data.name()).as_bytes(),
    ));
    let mut form_string = Vec::new();
    form_string.extend_from_slice(scheme);
    form_string.extend_from_slice(b"://");
    form_string.extend_from_slice(host);
    form_string.push(b'&');
    form_string.extend_from_slice(&form_name);
    form_string.extend_from_slice(&form_signature_field_names);
    FormSignature::new(str_to_hash_64_bit(deps, &form_string))
}

/// `CalculateStructuralFormSignature`: the scheme, the host and the field
/// types. The path, the query and the reference are not part of it.
pub fn calculate_structural_form_signature(
    deps: &dyn ObsoletePrimitives,
    form_data: &FormData,
) -> FormSignature {
    FormSignature::new(str_to_hash_64_bit(
        deps,
        &calculate_alternative_form_signature_base(form_data),
    ))
}

/// `CalculateAlternativeFormSignature`: as the structural signature, but a
/// form with at most 2 fields adds the first non-empty of the path, the
/// reference and the query.
pub fn calculate_alternative_form_signature(
    deps: &dyn ObsoletePrimitives,
    form_data: &FormData,
) -> FormSignature {
    let mut form_string = calculate_alternative_form_signature_base(form_data);

    // Add more non-empty elements (one of path, reference, or query ordered by
    // preference) for small forms with 1-2 fields in order to prevent signature
    // collisions.
    if form_data.fields().len() <= 2 {
        let url = form_data.url();
        // The path includes the slash "/", so a non-empty path is longer
        // than 1 byte.
        if url.path().len() > 1 {
            form_string.extend_from_slice(url.path());
        } else if url.has_ref() {
            form_string.push(b'#');
            form_string.extend_from_slice(url.r#ref());
        } else if url.has_query() {
            form_string.push(b'?');
            form_string.extend_from_slice(url.query());
        }
    }

    FormSignature::new(str_to_hash_64_bit(deps, &form_string))
}

/// `CalculateFieldSignatureByNameAndType`.
pub fn calculate_field_signature_by_name_and_type(
    deps: &dyn ObsoletePrimitives,
    field_name: &[u16],
    field_type: FormControlType,
) -> FieldSignature {
    let mut input = String::from_utf16_lossy(field_name).into_bytes();
    input.push(b'&');
    input.extend_from_slice(form_control_type_to_string(field_type).as_bytes());
    FieldSignature::new(str_to_hash_32_bit(deps, &input))
}

/// `CalculateFieldSignatureForField`: the signature of the name and the type
/// of a field.
pub fn calculate_field_signature_for_field(
    deps: &dyn ObsoletePrimitives,
    field_data: &FormFieldData,
) -> FieldSignature {
    calculate_field_signature_by_name_and_type(
        deps,
        field_data.name(),
        field_data.form_control_type(),
    )
}

/// `StrToHash64Bit`: the first 8 bytes of the SHA-1 digest, big endian.
pub fn str_to_hash_64_bit(deps: &dyn ObsoletePrimitives, input: &[u8]) -> u64 {
    let digest = Sha1::hash(deps, input);
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    u64::from_be_bytes(first)
}

/// `StrToHash32Bit`: the high 32 bits of [`str_to_hash_64_bit`].
pub fn str_to_hash_32_bit(deps: &dyn ObsoletePrimitives, input: &[u8]) -> u32 {
    (str_to_hash_64_bit(deps, input) >> 32) as u32
}

/// `StrToHash3Bit(std::string_view)`: the first 3 bits of the hash.
pub fn str_to_hash_3_bit(deps: &dyn ObsoletePrimitives, input: &[u8]) -> i32 {
    (str_to_hash_64_bit(deps, input) >> 61) as i32
}

/// `StrToHash3Bit(std::u16string_view)`: the UTF-16 string is converted to
/// UTF-8 first, with invalid code units replaced by U+FFFD.
pub fn str_to_hash_3_bit_utf16(deps: &dyn ObsoletePrimitives, input: &[u16]) -> i32 {
    str_to_hash_3_bit(deps, String::from_utf16_lossy(input).as_bytes())
}

/// `HashFormSignature`: the form signature reduced to a small range, for
/// metrics.
pub fn hash_form_signature(form_signature: FormSignature) -> i64 {
    (form_signature.value() % 1021) as i64
}

/// `HashFieldSignature`: the field signature reduced to a small range, for
/// metrics.
pub fn hash_field_signature(field_signature: FieldSignature) -> i64 {
    (u64::from(field_signature.value()) % 1021) as i64
}

#[cfg(test)]
mod tests;
