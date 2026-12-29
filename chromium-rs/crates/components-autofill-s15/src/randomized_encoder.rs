// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/crowdsourcing/randomized_encoder.{h,cc}`.
//!
//! [`RandomizedEncoder`] encodes string values with the differential-privacy
//! scheme of the C++ class. Where the C++ uses `base::UnguessableToken::Create()`
//! and HKDF from `crypto`, the port takes a [`Random`] source and a
//! [`Primitives`] implementation as arguments.

use chromium_base::token::{Random, UnguessableToken};
use chromium_proto::components::autofill::core::browser::proto::server::AutofillRandomizedValue_EncodingType;
use components_autofill_s5::autofill_prefs::AUTOFILL_UPLOAD_ENCODING_SEED;
use components_autofill_s8::signatures::{FieldSignature, FormSignature};
use components_prefs_s2::pref_service::PrefService;
use crypto_s1::hash::HashKind;
use crypto_s1::kdf::hkdf;
use crypto_s1::primitives::Primitives;

// Size related constants.
const BITS_PER_BYTE: usize = 8;
const ENCODED_CHUNK_LENGTH_IN_BYTES: usize = 64;
const MAX_CHUNKS: usize = 8;

/// `RandomizedEncoder::kFormId` and the other data-type identifiers. These are
/// the strings that name what is encoded.
pub const FORM_ID: &str = "form-id";
/// `RandomizedEncoder::kFormName`.
pub const FORM_NAME: &str = "form-name";
/// `RandomizedEncoder::kFormAction`.
pub const FORM_ACTION: &str = "form-action";
/// `RandomizedEncoder::kFormUrl`.
pub const FORM_URL: &str = "form-url";
/// `RandomizedEncoder::kFormCssClass`.
pub const FORM_CSS_CLASS: &str = "form-css-class";
/// `RandomizedEncoder::kFormButtonTitles`.
pub const FORM_BUTTON_TITLES: &str = "button-titles";

/// `RandomizedEncoder::kFieldId`.
pub const FIELD_ID: &str = "field-id";
/// `RandomizedEncoder::kFieldName`.
pub const FIELD_NAME: &str = "field-name";
/// `RandomizedEncoder::kFieldControlType`.
pub const FIELD_CONTROL_TYPE: &str = "field-control-type";
/// `RandomizedEncoder::kFieldLabel`.
pub const FIELD_LABEL: &str = "field-label";
/// `RandomizedEncoder::kFieldAriaLabel`.
pub const FIELD_ARIA_LABEL: &str = "field-aria-label";
/// `RandomizedEncoder::kFieldAriaDescription`.
pub const FIELD_ARIA_DESCRIPTION: &str = "field-aria-description";
/// `RandomizedEncoder::kFieldCssClasses`.
pub const FIELD_CSS_CLASSES: &str = "field-css-classes";
/// `RandomizedEncoder::kFieldPlaceholder`.
pub const FIELD_PLACEHOLDER: &str = "field-placeholder";
/// `RandomizedEncoder::kFieldInitialValueHash`.
pub const FIELD_INITIAL_VALUE_HASH: &str = "field-initial-hash-value";
/// `RandomizedEncoder::kFieldAutocomplete`.
pub const FIELD_AUTOCOMPLETE: &str = "field-autocomplete";
/// `RandomizedEncoder::kFieldPattern`.
pub const FIELD_PATTERN: &str = "field-pattern";
/// `RandomizedEncoder::kFieldMaxLength`.
pub const FIELD_MAX_LENGTH: &str = "field-max-length";
/// `RandomizedEncoder::kFieldSelectOptionText`.
pub const FIELD_SELECT_OPTION_TEXT: &str = "field-select-option-text";
/// `RandomizedEncoder::kFieldSelectOptionValue`.
pub const FIELD_SELECT_OPTION_VALUE: &str = "field-select-option-value";

/// `RandomizedEncoder::kUrlKeyedAnonymizedDataCollectionEnabled`: a copy of the
/// pref name in `components/unified_consent/pref_names.cc`, which the C++
/// cannot use because of a circular dependency.
pub const URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED: &str =
    "url_keyed_anonymized_data_collection.enabled";

/// Returns the pseudo-random bytes of `encoding_length_in_bytes` that are
/// derived from `secret`, `purpose`, the signatures and `data_type`
/// (`GetPseudoRandomBits` in the C++ anonymous namespace).
fn get_pseudo_random_bits(
    primitives: &dyn Primitives,
    secret: &[u8],
    purpose: &str,
    form_signature: FormSignature,
    field_signature: FieldSignature,
    data_type: &[u8],
    encoding_length_in_bytes: usize,
) -> Vec<u8> {
    // The purpose and data_type strings are expect to be small semantic
    // identifiers: "noise", "coins", "css_class", "html-name", "html_id", etc.
    let purpose = purpose.as_bytes();
    // Join the descriptive information about the encoding about to be performed.
    // `%08PRIx64` pads the hexadecimal number with zeros to 8 digits.
    let info = format!(
        "{}:{};{:08x};{:08x};{}:",
        purpose.len(),
        String::from_utf8_lossy(purpose),
        form_signature.value(),
        u64::from(field_signature.value()),
        data_type.len(),
    );
    let mut info = info.into_bytes();
    info.extend_from_slice(data_type);

    // Generate the pseudo-random bits.
    let mut result = vec![0u8; encoding_length_in_bytes];
    hkdf(
        primitives,
        HashKind::Sha256,
        secret,
        &[],
        &info,
        &mut result,
    );
    result
}

/// Returns the "random" encoding type to use for encoding (`GetEncodingType`).
fn get_encoding_type(seed: &[u8]) -> AutofillRandomizedValue_EncodingType {
    // "Randomly" select one of eligible encodings. This "random" selection is
    // persistent in that it is based directly on the persistent seed.
    let rand_byte = seed.first().copied().unwrap_or(0);
    // Send either the EVEN_BITS or ODD_BITS.
    if rand_byte % 2 == 1 {
        AutofillRandomizedValue_EncodingType::ODD_BITS
    } else {
        AutofillRandomizedValue_EncodingType::EVEN_BITS
    }
}

/// Returns the "random" seed to use for encoding (`GetEncodingSeed`). If the
/// pref is empty, a new seed is created and stored.
fn get_encoding_seed(pref_service: &PrefService, random: &dyn Random) -> String {
    // Get the persistent seed to use for the randomization.
    let s = pref_service.get_string(AUTOFILL_UPLOAD_ENCODING_SEED);
    if s.is_empty() {
        let s = UnguessableToken::create(random).to_string();
        pref_service.set_string(AUTOFILL_UPLOAD_ENCODING_SEED, &s);
        return s;
    }
    s
}

/// `RandomizedEncoder::EncodingInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EncodingInfo {
    /// The number of bytes of output for one chunk.
    pub chunk_length_in_bytes: usize,
    /// The bit of the noise and coins at which the selection starts.
    pub bit_offset: usize,
    /// The distance in bits between two selected bits.
    pub bit_stride: usize,
}

/// The lookup table of `RandomizedEncoder::encoding_info()`, indexed by the
/// value of the encoding type.
const ENCODING_INFO: [EncodingInfo; 11] = [
    // One bit per byte. These all require 8 bytes to encode and have
    // 8-bit strides, starting from a different initial bit offset.
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 0,
        bit_stride: 8,
    },
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 1,
        bit_stride: 8,
    },
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 2,
        bit_stride: 8,
    },
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 3,
        bit_stride: 8,
    },
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 4,
        bit_stride: 8,
    },
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 5,
        bit_stride: 8,
    },
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 6,
        bit_stride: 8,
    },
    EncodingInfo {
        chunk_length_in_bytes: 8,
        bit_offset: 7,
        bit_stride: 8,
    },
    // Four bits per byte. These require 32 bytes to encode and have 2-bit
    // strides.
    EncodingInfo {
        chunk_length_in_bytes: 32,
        bit_offset: 0,
        bit_stride: 2,
    },
    EncodingInfo {
        chunk_length_in_bytes: 32,
        bit_offset: 1,
        bit_stride: 2,
    },
    // All bits per byte. This require 64 bytes to encode and has a 1-bit
    // stride.
    EncodingInfo {
        chunk_length_in_bytes: 64,
        bit_offset: 0,
        bit_stride: 1,
    },
];

/// Gets the `i`-th bit of `s`, where `i` counts up from the 0-bit of the first
/// byte of `s`. Bits past the end read as 0.
fn get_bit(s: &[u8], i: usize) -> u8 {
    s.get(i / BITS_PER_BYTE)
        .map_or(0, |byte| u8::from(byte & (1u8 << (i % BITS_PER_BYTE)) != 0))
}

/// Sets the `i`-th bit of `s` to `bit_value`. Bits past the end are ignored.
fn set_bit(i: usize, bit_value: u8, s: &mut [u8]) {
    if let Some(byte) = s.get_mut(i / BITS_PER_BYTE) {
        // Clear the target bit value, then set the target bit to the input.
        *byte &= !(1u8 << (i % BITS_PER_BYTE));
        *byte |= bit_value << (i % BITS_PER_BYTE);
    }
}

/// `RandomizedEncoder`: encodes string values using the differential-privacy
/// scheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RandomizedEncoder {
    seed: Vec<u8>,
    encoding_type: AutofillRandomizedValue_EncodingType,
    anonymous_url_collection_is_enabled: bool,
}

impl RandomizedEncoder {
    /// `RandomizedEncoder::Create`: returns `None` if there is no pref service.
    /// For a given `pref_service`, the seed and encoding type are constant.
    /// `random` creates the seed when the pref is still empty.
    pub fn create(pref_service: Option<&PrefService>, random: &dyn Random) -> Option<Self> {
        // Early abort if metadata uploads are not enabled.
        let pref_service = pref_service?;
        let seed = get_encoding_seed(pref_service, random).into_bytes();
        let encoding_type = get_encoding_type(&seed);
        let anonymous_url_collection_is_enabled =
            pref_service.get_boolean(URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED);
        Some(Self::new(
            seed,
            encoding_type,
            anonymous_url_collection_is_enabled,
        ))
    }

    /// `RandomizedEncoder(seed, encoding_type, anonymous_url_collection_is_enabled)`.
    pub fn new(
        seed: Vec<u8>,
        encoding_type: AutofillRandomizedValue_EncodingType,
        anonymous_url_collection_is_enabled: bool,
    ) -> Self {
        debug_assert!(encoding_type.0 >= 0 && encoding_type.0 <= 10);
        debug_assert_ne!(
            encoding_type,
            AutofillRandomizedValue_EncodingType::UNSPECIFIED_ENCODING_TYPE
        );
        Self {
            seed,
            encoding_type,
            anonymous_url_collection_is_enabled,
        }
    }

    /// `encoding_type()`.
    pub fn encoding_type(&self) -> AutofillRandomizedValue_EncodingType {
        self.encoding_type
    }

    /// `AnonymousUrlCollectionIsEnabled()`.
    pub fn anonymous_url_collection_is_enabled(&self) -> bool {
        self.anonymous_url_collection_is_enabled
    }

    /// `encoding_info()`. Returns `None` for an encoding type that has no
    /// entry in the table (the C++ reads outside the table then).
    fn encoding_info(&self) -> Option<EncodingInfo> {
        let index = usize::try_from(self.encoding_type.0).ok()?;
        ENCODING_INFO.get(index).copied()
    }

    /// `Encode(form_signature, field_signature, data_type, data_value)`.
    /// If `data_type` is not `FORM_URL`, the output is limited by
    /// [`ENCODED_CHUNK_LENGTH_IN_BYTES`]. The output may hold any bytes.
    pub fn encode(
        &self,
        primitives: &dyn Primitives,
        form_signature: FormSignature,
        field_signature: FieldSignature,
        data_type: &str,
        data_value: &[u8],
    ) -> Vec<u8> {
        let chunk_count = self.get_chunk_count(data_value, data_type);
        let padded_input_length_in_bytes = chunk_count * ENCODED_CHUNK_LENGTH_IN_BYTES;
        let padded_input_length_in_bits = padded_input_length_in_bytes * BITS_PER_BYTE;

        let coins = self.get_coins(
            primitives,
            form_signature,
            field_signature,
            data_type,
            padded_input_length_in_bytes,
        );
        let noise = self.get_noise(
            primitives,
            form_signature,
            field_signature,
            data_type,
            padded_input_length_in_bytes,
        );

        // If we're encoding the bits encoding we can simply repurpose the noise
        // vector and use the coins vector merge in the selected data value bits.
        // For each bit, the encoded value is the true value if the coin-toss is
        // TRUE or the noise value if the coin-toss is FALSE. The trailing bytes
        // are all noise.
        if self.encoding_type == AutofillRandomizedValue_EncodingType::ALL_BITS {
            let mut all_bits = noise;
            let value_length = data_value.len().min(padded_input_length_in_bytes);
            for ((all_bit, coin), value) in all_bits
                .iter_mut()
                .zip(coins.iter())
                .zip(data_value.iter())
                .take(value_length)
            {
                // Initially this byte is all noise, we're replacing the bits for
                // which the coin toss is 1 with the corresponding data_value bits,
                // and keeping the noise bits where the coin toss is 0.
                *all_bit = (value & coin) | (*all_bit & !coin);
            }
            return all_bits;
        }

        // Otherwise, pack the select the subset of bits into an output buffer.
        // This encodes every `bit_stride` bit starting from `bit_offset`.
        let Some(info) = self.encoding_info() else {
            return Vec::new();
        };
        let output_length_in_bytes = info.chunk_length_in_bytes * chunk_count;
        let mut output = vec![0u8; output_length_in_bytes];
        let value_length_in_bits = data_value.len() * BITS_PER_BYTE;
        let mut dst_offset = 0;
        let mut src_offset = info.bit_offset;
        while src_offset < padded_input_length_in_bits {
            let mut output_bit = get_bit(&noise, src_offset);
            if src_offset < value_length_in_bits {
                let coin_bit = get_bit(&coins, src_offset);
                let data_bit = get_bit(data_value, src_offset);
                output_bit = (coin_bit & data_bit) | ((coin_bit ^ 1) & output_bit);
            }
            set_bit(dst_offset, output_bit, &mut output);
            src_offset += info.bit_stride;
            dst_offset += 1;
        }
        output
    }

    /// `EncodeForTesting(...)`: converts `data_value` to UTF-8 and calls
    /// [`Self::encode`]. Unpaired surrogates become U+FFFD, as in
    /// `base::UTF16ToUTF8`.
    pub fn encode_for_testing(
        &self,
        primitives: &dyn Primitives,
        form_signature: FormSignature,
        field_signature: FieldSignature,
        data_type: &str,
        data_value: &[u16],
    ) -> Vec<u8> {
        let utf8 = String::from_utf16_lossy(data_value);
        self.encode(
            primitives,
            form_signature,
            field_signature,
            data_type,
            utf8.as_bytes(),
        )
    }

    /// `GetCoins`: the pseudo-random string for the coin bit-field. This
    /// function is internal in C++, and exposed here to facilitate testing.
    pub fn get_coins(
        &self,
        primitives: &dyn Primitives,
        form_signature: FormSignature,
        field_signature: FieldSignature,
        data_type: &str,
        encoding_length_in_bytes: usize,
    ) -> Vec<u8> {
        get_pseudo_random_bits(
            primitives,
            &self.seed,
            "coins",
            form_signature,
            field_signature,
            data_type.as_bytes(),
            encoding_length_in_bytes,
        )
    }

    /// `GetNoise`: the pseudo-random string for the noise bit-field. This
    /// function is internal in C++, and exposed here to facilitate testing.
    pub fn get_noise(
        &self,
        primitives: &dyn Primitives,
        form_signature: FormSignature,
        field_signature: FieldSignature,
        data_type: &str,
        encoding_length_in_bytes: usize,
    ) -> Vec<u8> {
        get_pseudo_random_bits(
            primitives,
            &self.seed,
            "noise",
            form_signature,
            field_signature,
            data_type.as_bytes(),
            encoding_length_in_bytes,
        )
    }

    /// `GetChunkCount`: for `data_type == FORM_URL`, the number of chunks to
    /// fit `data_value`, but at most [`MAX_CHUNKS`]. Otherwise, 1.
    pub fn get_chunk_count(&self, data_value: &[u8], data_type: &str) -> usize {
        if data_type == FORM_URL {
            // ceil(data_value.length / kEncodedChunkLengthInBytes).
            let chunks = data_value
                .len()
                .saturating_add(ENCODED_CHUNK_LENGTH_IN_BYTES - 1)
                / ENCODED_CHUNK_LENGTH_IN_BYTES;
            chunks.min(MAX_CHUNKS)
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    const PRIMITIVES: &ReferencePrimitives = &ReferencePrimitives;

    fn form_sig() -> FormSignature {
        FormSignature::new(0x1234_5678_1234_5678)
    }

    fn field_sig() -> FieldSignature {
        FieldSignature::new(0xCAFE_BABE)
    }

    fn enc(seed: &str, encoding_type: AutofillRandomizedValue_EncodingType) -> RandomizedEncoder {
        RandomizedEncoder::new(seed.as_bytes().to_vec(), encoding_type, true)
    }

    /// `GetBit` of the test file. Bits past the end read as 0.
    fn get_bit_of_test(s: &[u8], i: usize) -> bool {
        s.get(i / 8)
            .is_some_and(|byte| byte & (1u8 << (i % 8)) != 0)
    }

    /// The reference encoder implementation of the C++ test. It encodes all
    /// bits one byte at a time, then packs the selected bits into the output.
    fn reference_encode_impl(
        coins: &[u8],
        noise: &[u8],
        value: &[u8],
        bit_offset: usize,
        bit_stride: usize,
    ) -> Vec<u8> {
        // Encode all of the bits.
        let mut all_bits = noise.to_vec();
        let value_length = value.len().min(noise.len());
        for i in 0..value_length {
            all_bits[i] = (value[i] & coins[i]) | (all_bits[i] & !coins[i]);
        }
        // Select the only the ones matching bit_offset and bit_stride.
        let mut output = vec![0u8; all_bits.len() / bit_stride];
        let mut src_offset = bit_offset;
        let mut dst_offset = 0;
        while src_offset < all_bits.len() * 8 {
            let bit_value = u8::from(get_bit_of_test(&all_bits, src_offset));
            output[dst_offset / 8] |= bit_value << (dst_offset % 8);
            src_offset += bit_stride;
            dst_offset += 1;
        }
        output
    }

    #[test]
    fn correct_url_consent_flag() {
        // The C++ test compares this with unified_consent's pref name.
        assert_eq!(
            URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED,
            "url_keyed_anonymized_data_collection.enabled"
        );
    }

    /// The table of `RandomizedEncoderTest` (`kEncodeParams`).
    const ENCODE_PARAMS: [(AutofillRandomizedValue_EncodingType, usize, usize); 11] = [
        (AutofillRandomizedValue_EncodingType::BIT_0, 0, 8),
        (AutofillRandomizedValue_EncodingType::BIT_1, 1, 8),
        (AutofillRandomizedValue_EncodingType::BIT_2, 2, 8),
        (AutofillRandomizedValue_EncodingType::BIT_3, 3, 8),
        (AutofillRandomizedValue_EncodingType::BIT_4, 4, 8),
        (AutofillRandomizedValue_EncodingType::BIT_5, 5, 8),
        (AutofillRandomizedValue_EncodingType::BIT_6, 6, 8),
        (AutofillRandomizedValue_EncodingType::BIT_7, 7, 8),
        (AutofillRandomizedValue_EncodingType::EVEN_BITS, 0, 2),
        (AutofillRandomizedValue_EncodingType::ODD_BITS, 1, 2),
        (AutofillRandomizedValue_EncodingType::ALL_BITS, 0, 1),
    ];

    #[test]
    fn encode() {
        let value = b"This is some text for testing purposes.";
        for (encoding_type, bit_offset, bit_stride) in ENCODE_PARAMS {
            let encoder = enc("this is the seed", encoding_type);
            let data_type = FORM_CSS_CLASS;
            let chunk_count = encoder.get_chunk_count(value, data_type);
            let padded_input_length = chunk_count * ENCODED_CHUNK_LENGTH_IN_BYTES;
            assert!(value.len() <= padded_input_length);
            // Encode the output string.
            let actual_result =
                encoder.encode(PRIMITIVES, form_sig(), field_sig(), data_type, value);
            // Capture the coin and noise bits used for the form, field and
            // metadata type.
            let coins = encoder.get_coins(
                PRIMITIVES,
                form_sig(),
                field_sig(),
                data_type,
                padded_input_length,
            );
            let noise = encoder.get_noise(
                PRIMITIVES,
                form_sig(),
                field_sig(),
                data_type,
                padded_input_length,
            );
            // Use the reference encoder implementation to get the expected
            // output.
            let expected_result =
                reference_encode_impl(&coins, &noise, value, bit_offset, bit_stride);
            // The results should be the same.
            assert_eq!(padded_input_length / bit_stride, actual_result.len());
            assert_eq!(expected_result, actual_result);
        }
    }

    #[test]
    fn encode_large() {
        let value = b"This is some text for testing purposes. It exceeds the maximum \
encoding size. This serves to validate that truncation is performed. Lots and \
lots of text. Yay!";
        for (encoding_type, bit_offset, bit_stride) in ENCODE_PARAMS {
            for data_type in [FORM_NAME, FORM_URL] {
                let encoder = enc("this is the seed", encoding_type);
                let chunk_count = encoder.get_chunk_count(value, data_type);
                let padded_input_length = chunk_count * ENCODED_CHUNK_LENGTH_IN_BYTES;
                assert_eq!(data_type == FORM_URL, chunk_count > 1);
                // Encode the output string.
                let actual_result = encoder.encode(
                    PRIMITIVES,
                    FormSignature::new(0x8765_4321_8765_4321),
                    FieldSignature::new(0xDEAD_BEEF),
                    data_type,
                    value,
                );
                if data_type == FORM_URL {
                    assert!(value.len() <= actual_result.len() * bit_stride);
                } else {
                    assert!(value.len() > actual_result.len() * bit_stride);
                }
                // Capture the coin and noise bits used for the form, field and
                // metadata type.
                let coins = encoder.get_coins(
                    PRIMITIVES,
                    FormSignature::new(0x8765_4321_8765_4321),
                    FieldSignature::new(0xDEAD_BEEF),
                    data_type,
                    padded_input_length,
                );
                let noise = encoder.get_noise(
                    PRIMITIVES,
                    FormSignature::new(0x8765_4321_8765_4321),
                    FieldSignature::new(0xDEAD_BEEF),
                    data_type,
                    padded_input_length,
                );
                // Use the reference encoder implementation to get the expected
                // output.
                let expected_result =
                    reference_encode_impl(&coins, &noise, value, bit_offset, bit_stride);
                // The results should be the same.
                assert_eq!(padded_input_length / bit_stride, actual_result.len());
                assert_eq!(expected_result, actual_result);
            }
        }
    }

    #[test]
    fn get_chunk_count() {
        let encoder = enc("secret", AutofillRandomizedValue_EncodingType::ALL_BITS);
        let url_type = FORM_URL;
        assert_eq!(encoder.get_chunk_count(b"", url_type), 0);
        assert_eq!(encoder.get_chunk_count(b"1", url_type), 1);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 33], url_type), 1);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 64], url_type), 1);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 65], url_type), 2);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 512], url_type), 8);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 513], url_type), 8);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 1000], url_type), 8);
        let name_type = FORM_NAME;
        assert_eq!(encoder.get_chunk_count(b"", name_type), 1);
        assert_eq!(encoder.get_chunk_count(b"1", name_type), 1);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 33], name_type), 1);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 70], name_type), 1);
        assert_eq!(encoder.get_chunk_count(&[b'-'; 1000], name_type), 1);
    }
}
