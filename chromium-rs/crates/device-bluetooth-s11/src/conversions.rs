// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/public/cpp/conversions.{h,cc}`.

use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_decoder_types as mojom;
use chromium_proto::chrome::services::sharing::public::proto::wire_format as nearby;

/// `sharing::ConvertFileMetadataType`.
pub fn convert_file_metadata_type(r#type: mojom::FileMetadata_Type) -> nearby::FileMetadata_Type {
    match r#type {
        mojom::FileMetadata_Type::kImage => nearby::FileMetadata_Type::IMAGE,
        mojom::FileMetadata_Type::kVideo => nearby::FileMetadata_Type::VIDEO,
        mojom::FileMetadata_Type::kApp => nearby::FileMetadata_Type::APP,
        mojom::FileMetadata_Type::kAudio => nearby::FileMetadata_Type::AUDIO,
        mojom::FileMetadata_Type::kUnknown => nearby::FileMetadata_Type::UNKNOWN,
    }
}

/// `sharing::ConvertTextMetadataType`.
pub fn convert_text_metadata_type(r#type: mojom::TextMetadata_Type) -> nearby::TextMetadata_Type {
    match r#type {
        mojom::TextMetadata_Type::kText => nearby::TextMetadata_Type::TEXT,
        mojom::TextMetadata_Type::kUrl => nearby::TextMetadata_Type::URL,
        mojom::TextMetadata_Type::kAddress => nearby::TextMetadata_Type::ADDRESS,
        mojom::TextMetadata_Type::kPhoneNumber => nearby::TextMetadata_Type::PHONE_NUMBER,
        mojom::TextMetadata_Type::kUnknown => nearby::TextMetadata_Type::UNKNOWN,
    }
}

/// `sharing::ConvertWifiCredentialsMetadataType`.
pub fn convert_wifi_credentials_metadata_type(
    r#type: mojom::WifiCredentialsMetadata_SecurityType,
) -> nearby::WifiCredentialsMetadata_SecurityType {
    match r#type {
        mojom::WifiCredentialsMetadata_SecurityType::kOpen => {
            nearby::WifiCredentialsMetadata_SecurityType::OPEN
        }
        mojom::WifiCredentialsMetadata_SecurityType::kWpaPsk => {
            nearby::WifiCredentialsMetadata_SecurityType::WPA_PSK
        }
        mojom::WifiCredentialsMetadata_SecurityType::kWep => {
            nearby::WifiCredentialsMetadata_SecurityType::WEP
        }
        mojom::WifiCredentialsMetadata_SecurityType::kUnknownSecurityType => {
            nearby::WifiCredentialsMetadata_SecurityType::UNKNOWN_SECURITY_TYPE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_metadata_type_maps_each_value() {
        assert_eq!(
            convert_file_metadata_type(mojom::FileMetadata_Type::kImage),
            nearby::FileMetadata_Type::IMAGE
        );
        assert_eq!(
            convert_file_metadata_type(mojom::FileMetadata_Type::kVideo),
            nearby::FileMetadata_Type::VIDEO
        );
        assert_eq!(
            convert_file_metadata_type(mojom::FileMetadata_Type::kApp),
            nearby::FileMetadata_Type::APP
        );
        assert_eq!(
            convert_file_metadata_type(mojom::FileMetadata_Type::kAudio),
            nearby::FileMetadata_Type::AUDIO
        );
        assert_eq!(
            convert_file_metadata_type(mojom::FileMetadata_Type::kUnknown),
            nearby::FileMetadata_Type::UNKNOWN
        );
    }

    #[test]
    fn text_metadata_type_maps_each_value() {
        assert_eq!(
            convert_text_metadata_type(mojom::TextMetadata_Type::kText),
            nearby::TextMetadata_Type::TEXT
        );
        assert_eq!(
            convert_text_metadata_type(mojom::TextMetadata_Type::kUrl),
            nearby::TextMetadata_Type::URL
        );
        assert_eq!(
            convert_text_metadata_type(mojom::TextMetadata_Type::kAddress),
            nearby::TextMetadata_Type::ADDRESS
        );
        assert_eq!(
            convert_text_metadata_type(mojom::TextMetadata_Type::kPhoneNumber),
            nearby::TextMetadata_Type::PHONE_NUMBER
        );
        assert_eq!(
            convert_text_metadata_type(mojom::TextMetadata_Type::kUnknown),
            nearby::TextMetadata_Type::UNKNOWN
        );
    }

    #[test]
    fn wifi_security_type_maps_each_value() {
        assert_eq!(
            convert_wifi_credentials_metadata_type(
                mojom::WifiCredentialsMetadata_SecurityType::kOpen
            ),
            nearby::WifiCredentialsMetadata_SecurityType::OPEN
        );
        assert_eq!(
            convert_wifi_credentials_metadata_type(
                mojom::WifiCredentialsMetadata_SecurityType::kWpaPsk
            ),
            nearby::WifiCredentialsMetadata_SecurityType::WPA_PSK
        );
        assert_eq!(
            convert_wifi_credentials_metadata_type(
                mojom::WifiCredentialsMetadata_SecurityType::kWep
            ),
            nearby::WifiCredentialsMetadata_SecurityType::WEP
        );
        assert_eq!(
            convert_wifi_credentials_metadata_type(
                mojom::WifiCredentialsMetadata_SecurityType::kUnknownSecurityType
            ),
            nearby::WifiCredentialsMetadata_SecurityType::UNKNOWN_SECURITY_TYPE
        );
    }
}
