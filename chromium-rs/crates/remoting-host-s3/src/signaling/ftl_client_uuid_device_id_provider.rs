// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_client_uuid_device_id_provider.h` and `.cc`.
//! Its files are not in the slice list, and the port is here so that the
//! device ID tests of `ftl_device_id_provider_unittest.cc` can run.

use chromium_base::token::Random;
use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{DeviceId, DeviceIdType_Type};

use super::ftl_device_id_provider::FtlDeviceIdProvider;

/// Gives a device ID that is a random UUID, made once and then reused. The C++
/// uses `base::Uuid::GenerateRandomV4()`. Here the caller gives the source of
/// random bytes.
pub struct FtlClientUuidDeviceIdProvider {
    client_uuid: String,
}

impl FtlClientUuidDeviceIdProvider {
    /// Creates the provider with a new random version 4 UUID, in lower case.
    pub fn new(random: &dyn Random) -> Self {
        Self {
            client_uuid: random_v4_uuid(random),
        }
    }
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`: 16 random bytes, with
/// the version (4) and the variant (10) bits set, written as 8-4-4-4-12 hex.
fn random_v4_uuid(random: &dyn Random) -> String {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_be_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

impl FtlDeviceIdProvider for FtlClientUuidDeviceIdProvider {
    fn get_device_id(&mut self) -> DeviceId {
        DeviceId {
            r#type: DeviceIdType_Type::CLIENT_UUID,
            id: self.client_uuid.clone(),
            unknown_fields: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::{SystemRandom, TestRandom};

    /// Checks the form of a UUID: 8-4-4-4-12 lower case hex, version 4 and the
    /// variant 10xx. This is what `base::Uuid::ParseCaseInsensitive()` accepts.
    fn is_valid_v4_uuid(text: &str) -> bool {
        let groups: Vec<&str> = text.split('-').collect();
        let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
        if lengths != [8, 4, 4, 4, 12] {
            return false;
        }
        if !text
            .chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        {
            return false;
        }
        let version = text.as_bytes()[14];
        let variant = text.as_bytes()[19];
        version == b'4' && matches!(variant, b'8' | b'9' | b'a' | b'b')
    }

    #[test]
    fn client_uuid_device_id_provider() {
        let mut provider = FtlClientUuidDeviceIdProvider::new(&SystemRandom);
        let device_id = provider.get_device_id();
        assert_eq!(device_id.r#type, DeviceIdType_Type::CLIENT_UUID);
        assert!(is_valid_v4_uuid(&device_id.id), "{}", device_id.id);
    }

    #[test]
    fn client_uuid_is_kept_and_has_the_bits_set() {
        let random = TestRandom::default();
        let mut provider = FtlClientUuidDeviceIdProvider::new(&random);
        let first = provider.get_device_id().id;
        assert_eq!(first, provider.get_device_id().id);
        assert!(is_valid_v4_uuid(&first), "{first}");
    }

    #[test]
    fn random_v4_uuid_sets_version_and_variant() {
        struct FixedRandom(u64);
        impl Random for FixedRandom {
            fn next_u64(&self) -> u64 {
                self.0
            }
        }
        // Every bit set: the version nibble becomes 4 and the variant becomes 10.
        let text = random_v4_uuid(&FixedRandom(u64::MAX));
        assert_eq!(text, "ffffffff-ffff-4fff-bfff-ffffffffffff");
    }
}
