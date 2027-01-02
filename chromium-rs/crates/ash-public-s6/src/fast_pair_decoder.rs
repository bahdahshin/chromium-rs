// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_pair/common/fast_pair/fast_pair_decoder.h` and `.cc`.
//!
//! The C++ code reads the global feature list for the advertising format. Here
//! each function that needs it takes the `FeatureList` as its last argument.
//!
//! Bytes past the end of the service data read as zero. The C++ code indexes
//! the vector directly.

use ash_constants_s1::ash_features::is_fast_pair_advertising_format2025_enabled;
use chromium_base::feature::FeatureList;
use chromium_base::strings::hex_encode;

const MIN_MODEL_ID_LENGTH: usize = 3;
const HEADER_INDEX: usize = 0;
const HEADER_LENGTH_BITMASK_2018: u8 = 0b0001_1110;
const HEADER_LENGTH_OFFSET_2018: u32 = 1;
const HEADER_VERSION_BITMASK_2018: u8 = 0b1110_0000;
const HEADER_VERSION_OFFSET_2018: u32 = 5;
const MAX_MODEL_ID_LENGTH: i32 = 14;
const K2018_HEADER_PREFIX: &str = "06";
const HEADER_VERSION_BITMASK_2022: u8 = 0b1111_0000;
const HEADER_VERSION_OFFSET_2022: u32 = 4;
const HEADER_FLAGS_BITMASK_2022: u8 = 0b0000_1111;
const HEADER_LENGTH: usize = 1;
const EXTRA_FIELD_HEADER_LENGTH: usize = 1;
const EXTRA_FIELD_LENGTH_BITMASK: u8 = 0b1111_0000;
const EXTRA_FIELD_LENGTH_OFFSET: u32 = 4;
const EXTRA_FIELD_TYPE_BITMASK: u8 = 0b0000_1111;
const EXTRA_FIELD_TYPE_OFFSET: u32 = 0;
const EXTRA_FIELD_TYPE_MODEL_ID: i32 = 7;

/// The byte at `index`, or zero past the end.
fn byte_at(service_data: &[u8], index: usize) -> u8 {
    service_data.get(index).copied().unwrap_or(0)
}

/// `GetVersion`: the version of the advertisement. Three-byte data is always
/// version 0. With the advertising format 2025 feature, the version is read
/// with the 2022 layout, otherwise with the 2018 layout.
pub fn get_version(service_data: &[u8], features: &FeatureList) -> i32 {
    if !is_fast_pair_advertising_format2025_enabled(features) {
        return if service_data.len() == MIN_MODEL_ID_LENGTH {
            0
        } else {
            get_version2018(service_data)
        };
    }
    // If the feature flag is enabled, only handle 2022 format advertisements.
    if service_data.len() == MIN_MODEL_ID_LENGTH {
        0
    } else {
        get_version2022(service_data)
    }
}

/// `GetVersion2018`: for format 2018, the version is in the first 3 bits
/// (`VVVLLLLR`).
pub fn get_version2018(service_data: &[u8]) -> i32 {
    i32::from(
        (byte_at(service_data, HEADER_INDEX) & HEADER_VERSION_BITMASK_2018)
            >> HEADER_VERSION_OFFSET_2018,
    )
}

/// `GetVersion2022`: for format 2022, the version is in the first 4 bits
/// (`VVVVFFFF`).
pub fn get_version2022(service_data: &[u8]) -> i32 {
    i32::from(
        (byte_at(service_data, HEADER_INDEX) & HEADER_VERSION_BITMASK_2022)
            >> HEADER_VERSION_OFFSET_2022,
    )
}

/// `GetFlags`: the flags of format 2022.
///
/// # Panics
///
/// Panics when the advertising format 2025 feature is disabled, as the C++
/// `CHECK` does.
pub fn get_flags(service_data: &[u8], features: &FeatureList) -> i32 {
    assert!(
        is_fast_pair_advertising_format2025_enabled(features),
        "GetFlags needs the advertising format 2025 feature"
    );
    i32::from(byte_at(service_data, HEADER_INDEX) & HEADER_FLAGS_BITMASK_2022)
}

/// `GetExtraFieldLength`: the length of the extra field whose header is at
/// `index`.
pub fn get_extra_field_length(service_data: &[u8], index: usize) -> i32 {
    i32::from(
        (byte_at(service_data, index) & EXTRA_FIELD_LENGTH_BITMASK) >> EXTRA_FIELD_LENGTH_OFFSET,
    )
}

/// `GetExtraFieldType`: the type of the extra field whose header is at `index`.
pub fn get_extra_field_type(service_data: &[u8], index: usize) -> i32 {
    i32::from((byte_at(service_data, index) & EXTRA_FIELD_TYPE_BITMASK) >> EXTRA_FIELD_TYPE_OFFSET)
}

/// `GetIdLength`: the length of the model id of format 2018. Three-byte data is
/// all model id.
pub fn get_id_length(service_data: &[u8]) -> i32 {
    if service_data.len() == MIN_MODEL_ID_LENGTH {
        MIN_MODEL_ID_LENGTH as i32
    } else {
        i32::from(
            (byte_at(service_data, HEADER_INDEX) & HEADER_LENGTH_BITMASK_2018)
                >> HEADER_LENGTH_OFFSET_2018,
        )
    }
}

/// `IsIdLengthValid`: whether the header's model id length fits the data.
///
/// # Panics
///
/// Panics when the advertising format 2025 feature is enabled, as the C++
/// `CHECK` does.
pub fn is_id_length_valid(service_data: &[u8], features: &FeatureList) -> bool {
    assert!(
        !is_fast_pair_advertising_format2025_enabled(features),
        "IsIdLengthValid is for the 2018 format"
    );
    let id_length = get_id_length(service_data);
    let min_length = MIN_MODEL_ID_LENGTH as i32;
    min_length <= id_length
        && id_length <= MAX_MODEL_ID_LENGTH
        && id_length + HEADER_LENGTH as i32 <= service_data.len() as i32
}

/// `HasModelId`. `None` is a null pointer.
///
/// # Panics
///
/// Panics when the advertising format 2025 feature is enabled, as the C++
/// `CHECK` does.
pub fn has_model_id(service_data: Option<&[u8]>, features: &FeatureList) -> bool {
    assert!(
        !is_fast_pair_advertising_format2025_enabled(features),
        "HasModelId is for the 2018 format"
    );
    match service_data {
        None => false,
        Some(data) => {
            // A header byte exists. Only format version 0 is supported: a different
            // version indicates a breaking change in the format.
            data.len() == MIN_MODEL_ID_LENGTH
                || (data.len() > MIN_MODEL_ID_LENGTH
                    && get_version(data, features) == 0
                    && is_id_length_valid(data, features))
        }
    }
}

/// `GetExtraField`: the hex text of the first extra field of `extra_field_type`.
///
/// The fields follow the header byte, each as a header (`LLLLTTTT`) and then
/// its bytes. A field of length 0, or one that runs past the end, stops the
/// search with `None`.
pub fn get_extra_field(service_data: &[u8], extra_field_type: i32) -> Option<String> {
    // Header (0bVVVVFFFF), then `LT V LT V` fields.
    let mut header_index = HEADER_LENGTH;
    while header_index < service_data.len() {
        let length = get_extra_field_length(service_data, header_index) as usize;
        let field_type = get_extra_field_type(service_data, header_index);
        let start = header_index + EXTRA_FIELD_HEADER_LENGTH;
        let end = start + length;
        if length < 1 || end > service_data.len() {
            // Improper length for extra fields: abort.
            return None;
        }
        if field_type == extra_field_type {
            return service_data.get(start..end).map(hex_encode);
        }
        header_index = end;
    }
    // Extra field type not found.
    None
}

/// `GetHexModelIdFromServiceData`: the hex text of the model id. `None` is a
/// null pointer.
///
/// # Panics
///
/// Does not panic. The feature state is read through `features`.
pub fn get_hex_model_id_from_service_data(
    service_data: Option<&[u8]>,
    features: &FeatureList,
) -> Option<String> {
    let data = service_data?;
    if data.len() < MIN_MODEL_ID_LENGTH {
        return None;
    }
    if data.len() == MIN_MODEL_ID_LENGTH {
        // If the size is 3, all the bytes are the ID.
        return Some(hex_encode(data));
    }
    // The following logic is used only to support the deprecated 2018 format.
    if !is_fast_pair_advertising_format2025_enabled(features) {
        // The first byte is a header which contains the length of the big-endian
        // model ID that follows. The model ID is trimmed if it has leading zeros.
        let mut id_index = 1usize;
        let end = id_index + get_id_length(data) as usize;
        // Ignore leading zeros.
        while byte_at(data, id_index) == 0 && end - id_index > MIN_MODEL_ID_LENGTH {
            id_index += 1;
        }
        let bytes: Vec<u8> = (id_index..end).map(|i| byte_at(data, i)).collect();
        return Some(hex_encode(&bytes));
    }
    let service_data_str = hex_encode(data);
    if service_data_str.starts_with(K2018_HEADER_PREFIX) {
        // Ignoring deprecated 2018 advertising format.
        return None;
    }
    // As per the LE audio sharing payload, the first byte is 00 for devices that
    // support LE audio sharing (introduced 2025).
    if get_version(data, features) == 0 && get_flags(data, features) == 0 {
        return get_extra_field(data, EXTRA_FIELD_TYPE_MODEL_ID);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use ash_constants_s1::ash_features::FAST_PAIR_ADVERTISING_FORMAT2025;
    use chromium_base::strings::hex_decode;
    use content_common_s1::quick_pair_fast_pair_service_data_creator::FastPairServiceDataCreatorBuilder;

    const MODEL_ID: &str = "AABBCC";
    const HEADER_LE_AUDIO_SHARING_2025: u8 = 0b0000_0000;
    const MODEL_ID_EXTRA_FIELD_HEADER: u8 = 0b0011_0111;
    const LONG_MODEL_ID: &str = "1122334455667788";
    const PADDED_MODEL_ID: &str = "00001111";
    const TRIMMED_MODEL_ID: &str = "001111";
    const LONG_MODEL_ID_HEADER: u8 = 0b0001_0000;
    const PADDED_LONG_MODEL_ID_HEADER: u8 = 0b0000_1000;

    /// `ScopedFeatureList`: the list with the advertising format feature set.
    fn features(enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&FAST_PAIR_ADVERTISING_FORMAT2025, enabled);
        features
    }

    fn has_model_id_string(model_id: &str) -> bool {
        let bytes = hex_decode(model_id).unwrap_or_default();
        has_model_id(Some(&bytes), &features(false))
    }

    fn service_data(header: u8, model_id: &str) -> Vec<u8> {
        FastPairServiceDataCreatorBuilder::new()
            .set_header(header)
            .set_model_id(model_id.to_owned())
            .build()
            .create_service_data()
    }

    #[test]
    fn has_model_id_three_byte_format() {
        assert!(has_model_id_string(MODEL_ID));
    }

    #[test]
    fn has_model_id_too_short() {
        assert!(!has_model_id_string("11"));
    }

    #[test]
    fn has_model_id_long_format() {
        let bytes = service_data(0b0000_1000, "11223344");
        assert!(has_model_id(Some(&bytes), &features(false)));
        let bytes = service_data(0b0000_1010, "1122334455");
        assert!(has_model_id(Some(&bytes), &features(false)));
    }

    #[test]
    fn has_model_id_long_invalid_version() {
        let bytes = service_data(0b0010_1000, "11223344");
        assert!(!has_model_id(Some(&bytes), &features(false)));
    }

    #[test]
    fn has_model_id_long_invalid_length() {
        let bytes = service_data(0b0000_1010, "11223344");
        assert!(!has_model_id(Some(&bytes), &features(false)));
        let bytes = service_data(0b0000_0010, "11223344");
        assert!(!has_model_id(Some(&bytes), &features(false)));
    }

    #[test]
    fn get_hex_model_id_handles_2018_format() {
        let data = service_data(0b0000_0110, MODEL_ID);
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(false)).as_deref(),
            Some(MODEL_ID)
        );
    }

    #[test]
    fn get_hex_model_id_long_model_id() {
        let data = service_data(LONG_MODEL_ID_HEADER, LONG_MODEL_ID);
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(false)).as_deref(),
            Some(LONG_MODEL_ID)
        );
    }

    #[test]
    fn get_hex_model_id_long_model_id_trimmed() {
        let data = service_data(PADDED_LONG_MODEL_ID_HEADER, PADDED_MODEL_ID);
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(false)).as_deref(),
            Some(TRIMMED_MODEL_ID)
        );
    }

    #[test]
    fn get_version_with_format_2025() {
        let bytes = service_data(0b0011_0001, "11223344");
        assert_eq!(
            get_version2022(&bytes),
            get_version(&bytes, &features(true))
        );
        assert_eq!(3, get_version(&bytes, &features(true)));
        assert_eq!(1, get_flags(&bytes, &features(true)));
    }

    #[test]
    fn get_hex_model_id_no_result_for_null_data() {
        assert_eq!(
            get_hex_model_id_from_service_data(None, &features(true)),
            None
        );
    }

    #[test]
    fn get_hex_model_id_no_result_for_empty_data() {
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&[]), &features(true)),
            None
        );
    }

    #[test]
    fn get_hex_model_id_no_result_for_unsupported_format() {
        let data = service_data(0b0110_0110, MODEL_ID);
        // The header matches neither the 2018 nor the LE audio sharing format, and
        // the data is more than 3 bytes, so the model ID is not parsed.
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(true)),
            None
        );
    }

    #[test]
    fn get_hex_model_id_three_byte_data() {
        let bytes = hex_decode(MODEL_ID).unwrap_or_default();
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&bytes), &features(true)).as_deref(),
            Some(MODEL_ID)
        );
    }

    #[test]
    fn get_hex_model_id_ignores_2018_format() {
        let data = service_data(0b0000_0110, MODEL_ID);
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(true)),
            None
        );
    }

    #[test]
    fn get_extra_fields_gets_all_fields() {
        let data = FastPairServiceDataCreatorBuilder::new()
            .set_header(HEADER_LE_AUDIO_SHARING_2025)
            .add_extra_field_header(0b0001_0001)
            .add_extra_field("AA".to_owned())
            .add_extra_field_header(0b0010_0010)
            .add_extra_field("BBBB".to_owned())
            .add_extra_field_header(0b0011_0011)
            .add_extra_field("CCCCCC".to_owned())
            .build()
            .create_service_data();
        assert_eq!(get_extra_field(&data, 1).as_deref(), Some("AA"));
        assert_eq!(get_extra_field(&data, 2).as_deref(), Some("BBBB"));
        assert_eq!(get_extra_field(&data, 3).as_deref(), Some("CCCCCC"));
    }

    #[test]
    fn get_extra_fields_handles_incorrect_field_lengths() {
        let data = FastPairServiceDataCreatorBuilder::new()
            .set_header(HEADER_LE_AUDIO_SHARING_2025)
            .add_extra_field_header(0b0000_0000)
            .add_extra_field(MODEL_ID.to_owned())
            .build()
            .create_service_data();
        // Illegal extra field length (0).
        assert_eq!(get_extra_field(&data, 0), None);
        let data = FastPairServiceDataCreatorBuilder::new()
            .set_header(HEADER_LE_AUDIO_SHARING_2025)
            .add_extra_field_header(0b0010_0000)
            .add_extra_field("A".to_owned())
            .build()
            .create_service_data();
        // Incorrect extra field length (2), when the length is 1.
        assert_eq!(get_extra_field(&data, 0), None);
    }

    #[test]
    fn get_hex_model_id_le_audio_sharing_2025_handles_standard_format() {
        let data = FastPairServiceDataCreatorBuilder::new()
            .set_header(HEADER_LE_AUDIO_SHARING_2025)
            .add_extra_field_header(MODEL_ID_EXTRA_FIELD_HEADER)
            .add_extra_field(MODEL_ID.to_owned())
            .build()
            .create_service_data();
        // The standard model is 3 bytes long, type 7.
        assert_eq!(get_extra_field(&data, 7).as_deref(), Some(MODEL_ID));
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(true)).as_deref(),
            Some(MODEL_ID)
        );
    }

    #[test]
    fn get_hex_model_id_le_audio_sharing_2025_handles_other_formats() {
        let data = FastPairServiceDataCreatorBuilder::new()
            .set_header(HEADER_LE_AUDIO_SHARING_2025)
            .add_extra_field_header(0b0001_0001)
            .add_extra_field("DC".to_owned())
            .add_extra_field_header(0b0100_0111)
            .add_extra_field("AABBCCDD".to_owned())
            .add_extra_field_header(0b0001_0011)
            .add_extra_field("DC".to_owned())
            .build()
            .create_service_data();
        // The model ID is between other fields and is 4 bytes long.
        assert_eq!(get_extra_field(&data, 7).as_deref(), Some("AABBCCDD"));
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(true)).as_deref(),
            Some("AABBCCDD")
        );
    }

    #[test]
    fn get_hex_model_id_le_audio_sharing_2025_model_id_not_found() {
        let data = FastPairServiceDataCreatorBuilder::new()
            .set_header(HEADER_LE_AUDIO_SHARING_2025)
            .add_extra_field_header(0b0001_0001)
            .add_extra_field("DC".to_owned())
            .add_extra_field_header(0b0001_0011)
            .add_extra_field("DC".to_owned())
            .build()
            .create_service_data();
        // There is no extra field with a model ID, so it is not found.
        assert_eq!(
            get_hex_model_id_from_service_data(Some(&data), &features(true)),
            None
        );
    }
}
