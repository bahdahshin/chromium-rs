// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/public/cpp/advertisement.h` and `.cc`.
//!
//! The C++ class has a private constructor and a static `NewInstance` that
//! wraps it in a `unique_ptr`. Here `new_instance` returns the value directly.
//! The class is move-only in C++, and in Rust it is not `Clone`.
//!
//! `ToEndpointInfo` takes `&self` here. The C++ method is not `const`, but it
//! does not change the object.

use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_share_target_types::ShareTargetType;

/// `Advertisement::kSaltSize`.
pub const SALT_SIZE: usize = 2;

/// `Advertisement::kMetadataEncryptionKeyHashByteSize`.
pub const METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE: usize = 14;

/// `kVersionBitmask` in the C++ anonymous namespace.
const VERSION_BITMASK: u8 = 0b111;
/// `kDeviceTypeBitmask` in the C++ anonymous namespace.
const DEVICE_TYPE_BITMASK: u8 = 0b111;

/// `kMinimumSize`: Version(3 bits)|Visibility(1 bit)|Device Type(3 bits)|
/// Reserved(1 bits), then the salt and the encrypted key.
const MINIMUM_SIZE: usize = 1 + SALT_SIZE + METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE;

/// `ConvertVersion`. The masked value is shifted in `int` and then cast to
/// `uint8_t`, which keeps the low eight bits.
fn convert_version(version: i32) -> u8 {
    (((version & i32::from(VERSION_BITMASK)) << 5) & 0xff) as u8
}

/// `ConvertDeviceType`.
fn convert_device_type(device_type: ShareTargetType) -> u8 {
    (((device_type as i32) & i32::from(DEVICE_TYPE_BITMASK)) << 1) as u8
}

/// `ConvertHasDeviceName`.
fn convert_has_device_name(has_device_name: bool) -> u8 {
    (u8::from(!has_device_name)) << 4
}

/// `sharing::Advertisement`.
#[derive(Debug, PartialEq, Eq)]
pub struct Advertisement {
    /// The version of the advertisement. Different versions can have different
    /// ways of parsing the endpoint id.
    version: i32,
    /// Random bytes that were used as salt during encryption of public
    /// certificate metadata.
    salt: [u8; SALT_SIZE],
    /// An encrypted symmetric key that was used to encrypt public certificate
    /// metadata, including an account identifier signifying the remote device.
    encrypted_metadata_key: [u8; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE],
    /// The type of device that the advertisement identifies.
    device_type: ShareTargetType,
    /// The human readable name of the remote device.
    device_name: Option<String>,
}

impl Advertisement {
    /// `Advertisement::NewInstance`. Returns `None` when the device name is
    /// longer than `UINT8_MAX` bytes, which the C++ logs as an error.
    pub fn new_instance(
        salt: [u8; SALT_SIZE],
        encrypted_metadata_key: [u8; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE],
        device_type: ShareTargetType,
        device_name: Option<String>,
    ) -> Option<Self> {
        if device_name
            .as_ref()
            .is_some_and(|name| name.len() > usize::from(u8::MAX))
        {
            return None;
        }
        Some(Self::new(
            0,
            salt,
            encrypted_metadata_key,
            device_type,
            device_name,
        ))
    }

    /// The private `Advertisement` constructor.
    fn new(
        version: i32,
        salt: [u8; SALT_SIZE],
        encrypted_metadata_key: [u8; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE],
        device_type: ShareTargetType,
        device_name: Option<String>,
    ) -> Self {
        Self {
            version,
            salt,
            encrypted_metadata_key,
            device_type,
            device_name,
        }
    }

    /// `Advertisement::ToEndpointInfo`. The first byte packs the version, the
    /// device name flag and the device type. A device name is written as a
    /// length byte, which is the low eight bits of the size, then the bytes.
    pub fn to_endpoint_info(&self) -> Vec<u8> {
        let name_len = self.device_name.as_ref().map_or(0, String::len);
        let size = MINIMUM_SIZE + usize::from(self.device_name.is_some()) + name_len;
        let mut endpoint_info = Vec::with_capacity(size);
        endpoint_info.push(
            convert_version(self.version)
                | convert_has_device_name(self.device_name.is_some())
                | convert_device_type(self.device_type),
        );
        endpoint_info.extend_from_slice(&self.salt);
        endpoint_info.extend_from_slice(&self.encrypted_metadata_key);
        if let Some(name) = &self.device_name {
            endpoint_info.push((name.len() & 0xff) as u8);
            endpoint_info.extend_from_slice(name.as_bytes());
        }
        endpoint_info
    }

    /// `Advertisement::version`.
    pub fn version(&self) -> i32 {
        self.version
    }

    /// `Advertisement::salt`.
    pub fn salt(&self) -> &[u8; SALT_SIZE] {
        &self.salt
    }

    /// `Advertisement::encrypted_metadata_key`.
    pub fn encrypted_metadata_key(&self) -> &[u8; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE] {
        &self.encrypted_metadata_key
    }

    /// `Advertisement::device_type`.
    pub fn device_type(&self) -> ShareTargetType {
        self.device_type
    }

    /// `Advertisement::device_name`.
    pub fn device_name(&self) -> Option<&String> {
        self.device_name.as_ref()
    }

    /// `Advertisement::HasDeviceName`.
    pub fn has_device_name(&self) -> bool {
        self.device_name.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE_NAME: &str = "deviceName";
    const SALT: [u8; SALT_SIZE] = [0; SALT_SIZE];
    const ENCRYPTED_METADATA_KEY: [u8; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE] =
        [0; METADATA_ENCRYPTION_KEY_HASH_BYTE_SIZE];
    const DEVICE_TYPE: ShareTargetType = ShareTargetType::kPhone;

    #[test]
    fn create_new_instance_with_null_name() {
        let advertisement =
            Advertisement::new_instance(SALT, ENCRYPTED_METADATA_KEY, DEVICE_TYPE, None);
        let Some(advertisement) = advertisement else {
            panic!("the advertisement without a name must be created");
        };
        assert_eq!(advertisement.device_name(), None);
        assert_eq!(
            *advertisement.encrypted_metadata_key(),
            ENCRYPTED_METADATA_KEY
        );
        assert_eq!(advertisement.device_type(), DEVICE_TYPE);
        assert!(!advertisement.has_device_name());
        assert_eq!(*advertisement.salt(), SALT);
    }

    #[test]
    fn create_new_instance() {
        let advertisement = Advertisement::new_instance(
            SALT,
            ENCRYPTED_METADATA_KEY,
            DEVICE_TYPE,
            Some(DEVICE_NAME.to_string()),
        );
        let Some(advertisement) = advertisement else {
            panic!("the advertisement with a name must be created");
        };
        assert_eq!(
            advertisement.device_name().map(String::as_str),
            Some(DEVICE_NAME)
        );
        assert_eq!(
            *advertisement.encrypted_metadata_key(),
            ENCRYPTED_METADATA_KEY
        );
        assert_eq!(advertisement.device_type(), DEVICE_TYPE);
        assert!(advertisement.has_device_name());
        assert_eq!(*advertisement.salt(), SALT);
    }

    #[test]
    fn name_longer_than_a_byte_length_is_refused() {
        let too_long = "a".repeat(256);
        assert!(Advertisement::new_instance(
            SALT,
            ENCRYPTED_METADATA_KEY,
            DEVICE_TYPE,
            Some(too_long),
        )
        .is_none());
        let longest = "a".repeat(255);
        assert!(Advertisement::new_instance(
            SALT,
            ENCRYPTED_METADATA_KEY,
            DEVICE_TYPE,
            Some(longest),
        )
        .is_some());
    }

    #[test]
    fn endpoint_info_without_name() {
        // Version 0, no device name (bit 4 set), device type kPhone = 1 at bit 1.
        let advertisement =
            Advertisement::new_instance(SALT, ENCRYPTED_METADATA_KEY, DEVICE_TYPE, None);
        let Some(advertisement) = advertisement else {
            panic!("the advertisement without a name must be created");
        };
        let info = advertisement.to_endpoint_info();
        assert_eq!(info.len(), MINIMUM_SIZE);
        assert_eq!(info[0], 0x12);
    }

    #[test]
    fn endpoint_info_with_name() {
        // Version 0, a device name (bit 4 clear), device type kPhone.
        let advertisement = Advertisement::new_instance(
            SALT,
            ENCRYPTED_METADATA_KEY,
            DEVICE_TYPE,
            Some(DEVICE_NAME.to_string()),
        );
        let Some(advertisement) = advertisement else {
            panic!("the advertisement with a name must be created");
        };
        let info = advertisement.to_endpoint_info();
        assert_eq!(info.len(), MINIMUM_SIZE + 1 + DEVICE_NAME.len());
        assert_eq!(info[0], 0x02);
        assert_eq!(info[MINIMUM_SIZE], DEVICE_NAME.len() as u8);
        assert_eq!(&info[MINIMUM_SIZE + 1..], DEVICE_NAME.as_bytes());
    }
}
