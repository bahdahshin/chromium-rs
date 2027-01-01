// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/client_certificates/core/private_key_types.{h,cc}`.

/// `client_certificates::PrivateKeySource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivateKeySource {
    /// Key created via a `crypto::UnexportableKeyProvider`.
    UnexportableKey = 0,
    /// Key created from inside the browser, which is not protected by any
    /// hardware mechanism.
    SoftwareKey = 1,
    /// Key created by the operating system that is not hardware-backed.
    OsSoftwareKey = 2,
    /// Key created by the Android StrongBox service.
    AndroidKey = 3,
    /// Hardware-backed (TPM) key managed by Kcer on ChromeOS.
    ChromeOsHwKey = 4,
    /// Software key managed by Kcer on ChromeOS.
    ChromeOsSwKey = 5,
}

/// `PrivateKeySource::kMaxValue`.
pub const PRIVATE_KEY_SOURCE_MAX_VALUE: PrivateKeySource = PrivateKeySource::ChromeOsSwKey;

/// `client_certificates_pb::PrivateKey::PrivateKeySource`, from
/// `components/enterprise/client_certificates/proto/client_certificates_database.proto`.
///
/// The generated proto is not in `chromium-proto`, so the enum is written here
/// with the numbers of the `.proto`. As in the protobuf wire type, it is a
/// plain number, and a value that is not listed is kept as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProtoPrivateKeySource(pub i32);

impl ProtoPrivateKeySource {
    pub const PRIVATE_KEY_SOURCE_UNSPECIFIED: Self = Self(0);
    pub const PRIVATE_UNEXPORTABLE_KEY: Self = Self(1);
    pub const PRIVATE_SOFTWARE_KEY: Self = Self(2);
    pub const PRIVATE_OS_SOFTWARE_KEY: Self = Self(3);
    pub const PRIVATE_ANDROID_KEY: Self = Self(4);
    pub const PRIVATE_CHROME_OS_HW_KEY: Self = Self(5);
    pub const PRIVATE_CHROME_OS_SW_KEY: Self = Self(6);
}

/// `ToPrivateKeySource(client_certificates_pb::PrivateKey::PrivateKeySource)`.
/// `None` for the unspecified value and for values the proto does not know.
pub fn private_key_source_from_proto(
    proto_key_source: ProtoPrivateKeySource,
) -> Option<PrivateKeySource> {
    match proto_key_source {
        ProtoPrivateKeySource::PRIVATE_UNEXPORTABLE_KEY => Some(PrivateKeySource::UnexportableKey),
        ProtoPrivateKeySource::PRIVATE_SOFTWARE_KEY => Some(PrivateKeySource::SoftwareKey),
        ProtoPrivateKeySource::PRIVATE_OS_SOFTWARE_KEY => Some(PrivateKeySource::OsSoftwareKey),
        ProtoPrivateKeySource::PRIVATE_ANDROID_KEY => Some(PrivateKeySource::AndroidKey),
        ProtoPrivateKeySource::PRIVATE_CHROME_OS_HW_KEY => Some(PrivateKeySource::ChromeOsHwKey),
        ProtoPrivateKeySource::PRIVATE_CHROME_OS_SW_KEY => Some(PrivateKeySource::ChromeOsSwKey),
        _ => None,
    }
}

/// `ToProtoKeySource(PrivateKeySource)`.
pub fn proto_key_source_from_private(
    private_key_source: PrivateKeySource,
) -> ProtoPrivateKeySource {
    match private_key_source {
        PrivateKeySource::UnexportableKey => ProtoPrivateKeySource::PRIVATE_UNEXPORTABLE_KEY,
        PrivateKeySource::SoftwareKey => ProtoPrivateKeySource::PRIVATE_SOFTWARE_KEY,
        PrivateKeySource::OsSoftwareKey => ProtoPrivateKeySource::PRIVATE_OS_SOFTWARE_KEY,
        PrivateKeySource::AndroidKey => ProtoPrivateKeySource::PRIVATE_ANDROID_KEY,
        PrivateKeySource::ChromeOsHwKey => ProtoPrivateKeySource::PRIVATE_CHROME_OS_HW_KEY,
        PrivateKeySource::ChromeOsSwKey => ProtoPrivateKeySource::PRIVATE_CHROME_OS_SW_KEY,
    }
}

/// `ToPrivateKeySource(int pref_key_source)`: the value stored in a pref.
pub fn private_key_source_from_pref(pref_key_source: i32) -> Option<PrivateKeySource> {
    match pref_key_source {
        0 => Some(PrivateKeySource::UnexportableKey),
        1 => Some(PrivateKeySource::SoftwareKey),
        2 => Some(PrivateKeySource::OsSoftwareKey),
        3 => Some(PrivateKeySource::AndroidKey),
        4 => Some(PrivateKeySource::ChromeOsHwKey),
        5 => Some(PrivateKeySource::ChromeOsSwKey),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proto_round_trip_for_every_source() {
        for source in [
            PrivateKeySource::UnexportableKey,
            PrivateKeySource::SoftwareKey,
            PrivateKeySource::OsSoftwareKey,
            PrivateKeySource::AndroidKey,
            PrivateKeySource::ChromeOsHwKey,
            PrivateKeySource::ChromeOsSwKey,
        ] {
            let proto = proto_key_source_from_private(source);
            assert_eq!(private_key_source_from_proto(proto), Some(source));
        }
    }

    #[test]
    fn unspecified_and_unknown_proto_values_are_none() {
        assert_eq!(
            private_key_source_from_proto(ProtoPrivateKeySource::PRIVATE_KEY_SOURCE_UNSPECIFIED),
            None
        );
        assert_eq!(
            private_key_source_from_proto(ProtoPrivateKeySource(99)),
            None
        );
    }

    #[test]
    fn proto_numbers_match_the_proto_file() {
        assert_eq!(
            proto_key_source_from_private(PrivateKeySource::ChromeOsSwKey),
            ProtoPrivateKeySource(6)
        );
        assert_eq!(
            proto_key_source_from_private(PrivateKeySource::UnexportableKey),
            ProtoPrivateKeySource(1)
        );
    }

    #[test]
    fn pref_values_zero_to_five_and_max() {
        assert_eq!(
            private_key_source_from_pref(0),
            Some(PrivateKeySource::UnexportableKey)
        );
        assert_eq!(
            private_key_source_from_pref(5),
            Some(PrivateKeySource::ChromeOsSwKey)
        );
        assert_eq!(private_key_source_from_pref(6), None);
        assert_eq!(private_key_source_from_pref(-1), None);
        assert_eq!(
            PRIVATE_KEY_SOURCE_MAX_VALUE,
            PrivateKeySource::ChromeOsSwKey
        );
    }
}
