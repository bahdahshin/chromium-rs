// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/decoder/advertisement_decoder.{h,cc}`.

use chrome_services_s5::advertisement::{
    Advertisement, METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE, SALT_SIZE,
};
use chromium_base::strings::is_string_utf8;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_share_target_types::ShareTargetType;

const MAX_SUPPORTED_ADVERTISEMENT_PARSED_VERSION_NUMBER: i32 = 1;
const VERSION_BITMASK: u8 = 0b111;
const VISIBILITY_BITMASK: u8 = 0b1;
const DEVICE_TYPE_BITMASK: u8 = 0b111;

/// Version(3 bits)|Visibility(1 bit)|Device Type(3 bits)|Reserved(1 bits),
/// then the salt and the encrypted metadata key.
const MINIMUM_SIZE: usize = 1 + SALT_SIZE + METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE;

fn parse_version(byte: u8) -> i32 {
    i32::from((byte >> 5) & VERSION_BITMASK)
}

/// Returns the device type, or `kUnknown` if the number is not a known value.
fn parse_device_type(byte: u8) -> ShareTargetType {
    let intermediate = i32::from((byte >> 1) & DEVICE_TYPE_BITMASK);
    ShareTargetType::from_i32(intermediate).unwrap_or(ShareTargetType::kUnknown)
}

fn parse_has_device_name(byte: u8) -> bool {
    ((byte >> 4) & VISIBILITY_BITMASK) == 0
}

/// Parses the endpoint info of a Nearby Share advertisement.
///
/// Returns `None` when the data is too short, has an unsupported version,
/// names a device that has no name, or has a device name that is not valid
/// UTF-8.
pub fn from_endpoint_info(endpoint_info: &[u8]) -> Option<Advertisement> {
    // Too short to be an advertisement.
    if endpoint_info.len() < MINIMUM_SIZE {
        return None;
    }

    // The length is at least MINIMUM_SIZE, so the first byte is present.
    let (&first_byte, rest) = endpoint_info.split_first()?;
    // The version field is 3 bits, so it cannot be negative.
    let version = parse_version(first_byte);
    if version > MAX_SUPPORTED_ADVERTISEMENT_PARSED_VERSION_NUMBER {
        return None;
    }

    let has_device_name = parse_has_device_name(first_byte);
    let device_type = parse_device_type(first_byte);

    let (salt, rest) = rest.split_first_chunk::<SALT_SIZE>()?;
    let (encrypted_metadata_key, rest) =
        rest.split_first_chunk::<METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE>()?;

    // The device name length is absent when nothing follows the key.
    let (device_name_length, rest) = match rest.split_first() {
        Some((&length, tail)) => (usize::from(length), tail),
        None => (0, rest),
    };

    if (has_device_name && device_name_length == 0) || rest.len() < device_name_length {
        return None;
    }

    let device_name = if device_name_length != 0 {
        let name_bytes = rest.get(..device_name_length)?;
        // The name must be valid UTF-8 without noncharacters, as in
        // base::IsStringUTF8.
        let name = std::str::from_utf8(name_bytes)
            .ok()
            .filter(|text| is_string_utf8(text))?;
        Some(name.to_owned())
    } else {
        None
    };

    Advertisement::new_instance(*salt, *encrypted_metadata_key, device_type, device_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE_NAME: &str = "deviceName";
    const SALT: [u8; SALT_SIZE] = [0; SALT_SIZE];
    const ENCRYPTED_METADATA_KEY: [u8; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE] =
        [0; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE];
    const DEVICE_TYPE: ShareTargetType = ShareTargetType::kPhone;

    fn expect_equals(this: &Advertisement, other: &Advertisement) {
        assert_eq!(this.version(), other.version());
        assert_eq!(this.has_device_name(), other.has_device_name());
        assert_eq!(this.device_name(), other.device_name());
        assert_eq!(this.salt(), other.salt());
        assert_eq!(
            this.encrypted_metadata_key(),
            other.encrypted_metadata_key()
        );
        assert_eq!(this.device_type(), other.device_type());
    }

    fn new_instance(device_type: ShareTargetType, device_name: Option<String>) -> Advertisement {
        Advertisement::new_instance(SALT, ENCRYPTED_METADATA_KEY, device_type, device_name)
            .expect("the device name is short enough")
    }

    #[test]
    fn create_new_instance_from_endpoint_info() {
        for device_type in [
            ShareTargetType::kUnknown,
            ShareTargetType::kPhone,
            ShareTargetType::kLaptop,
            ShareTargetType::kTablet,
        ] {
            let original = new_instance(device_type, Some(DEVICE_NAME.to_owned()));
            let advertisement =
                from_endpoint_info(&original.to_endpoint_info()).expect("the endpoint info parses");
            expect_equals(&original, &advertisement);
        }
    }

    #[test]
    fn create_new_instance_from_string_with_extra_length() {
        let original = new_instance(DEVICE_TYPE, Some(format!("{DEVICE_NAME}123456")));
        let advertisement =
            from_endpoint_info(&original.to_endpoint_info()).expect("the endpoint info parses");
        expect_equals(&original, &advertisement);
    }

    #[test]
    fn serialize_contacts_only_advertisement_without_device_name() {
        let advertisement = new_instance(DEVICE_TYPE, None);
        let parsed = from_endpoint_info(&advertisement.to_endpoint_info())
            .expect("the endpoint info parses");
        expect_equals(&advertisement, &parsed);
    }

    #[test]
    fn serialize_visible_to_everyone_advertisement_without_device_name() {
        let advertisement = new_instance(DEVICE_TYPE, Some(String::new()));
        assert!(from_endpoint_info(&advertisement.to_endpoint_info()).is_none());
    }

    #[test]
    fn v1_contacts_only_advertisement_decoding() {
        let advertisement = new_instance(DEVICE_TYPE, Some(DEVICE_NAME.to_owned()));
        let v1_endpoint_info: Vec<u8> = [
            18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 100, 101, 118, 105, 99, 101,
            78, 97, 109, 101,
        ]
        .to_vec();
        let parsed = from_endpoint_info(&v1_endpoint_info).expect("the endpoint info parses");
        expect_equals(&advertisement, &parsed);
    }

    #[test]
    fn v1_visible_to_everyone_advertisement_decoding() {
        let advertisement = new_instance(DEVICE_TYPE, Some(DEVICE_NAME.to_owned()));
        let v1_endpoint_info: Vec<u8> = [
            2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 100, 101, 118, 105, 99, 101, 78,
            97, 109, 101,
        ]
        .to_vec();
        let parsed = from_endpoint_info(&v1_endpoint_info).expect("the endpoint info parses");
        expect_equals(&advertisement, &parsed);
    }

    #[test]
    fn v1_contacts_only_advertisement_encoding() {
        let advertisement = new_instance(DEVICE_TYPE, None);
        let v1_endpoint_info: Vec<u8> = vec![18, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let parsed = from_endpoint_info(&v1_endpoint_info).expect("the endpoint info parses");
        expect_equals(&advertisement, &parsed);
    }

    #[test]
    fn v1_visible_to_everyone_advertisement_encoding() {
        let advertisement = new_instance(DEVICE_TYPE, Some(DEVICE_NAME.to_owned()));
        let v1_endpoint_info: Vec<u8> = [
            2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 100, 101, 118, 105, 99, 101, 78,
            97, 109, 101,
        ]
        .to_vec();
        let parsed = from_endpoint_info(&v1_endpoint_info).expect("the endpoint info parses");
        expect_equals(&advertisement, &parsed);
    }

    #[test]
    fn invalid_device_name_encoding() {
        let v1_endpoint_info: Vec<u8> = [
            2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 226, 40, 161, 105, 99, 101, 78,
            97, 109, 101,
        ]
        .to_vec();
        assert!(from_endpoint_info(&v1_endpoint_info).is_none());
    }

    #[test]
    fn too_short_is_rejected() {
        assert!(from_endpoint_info(&[2; MINIMUM_SIZE - 1]).is_none());
    }

    #[test]
    fn unsupported_version_is_rejected() {
        // Version 2 is in the top three bits: 2 << 5 = 0x40.
        let mut data = vec![0x40];
        data.resize(MINIMUM_SIZE, 0);
        assert!(from_endpoint_info(&data).is_none());
    }

    #[test]
    fn unknown_device_type_becomes_unknown() {
        // Device type 7 is not a known value: 7 << 1 = 0x0E, visibility bit set.
        let mut data = vec![0x0E | 0x10];
        data.resize(MINIMUM_SIZE, 0);
        let parsed = from_endpoint_info(&data).expect("the endpoint info parses");
        assert_eq!(parsed.device_type(), ShareTargetType::kUnknown);
    }
}
