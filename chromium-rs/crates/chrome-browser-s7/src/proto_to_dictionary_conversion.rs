// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/logging/proto_to_dictionary_conversion.{h,cc}`.
//!
//! Converts Nearby Share messages to readable, JSON-style dictionaries for the
//! logs. Byte fields are shown as base64url text, cut to the first and last
//! five characters.

use chromium_base::strings::base64url_encode;
use chromium_base::value::{Dict, List, Value};

use crate::nearby_share_protos::{
    Contact, ContactIdentifier, ContactRecord, Device, EncryptedMetadata, FieldMask,
    ListContactPeopleRequest, ListContactPeopleResponse, ListPublicCertificatesRequest,
    ListPublicCertificatesResponse, PublicCertificate, Timestamp, UpdateDeviceRequest,
    UpdateDeviceResponse,
};

/// Builds a dictionary with the `Set()` calls of `base::DictValue`, in order.
#[derive(Default)]
struct DictBuilder(Dict);

impl DictBuilder {
    fn set(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }

    fn build(self) -> Dict {
        self.0
    }
}

/// `Encode()`: the base64url text of `bytes`, with padding.
fn encode(bytes: &[u8]) -> String {
    base64url_encode(bytes, true)
}

/// `TruncateString()`: a text of more than 10 characters becomes its first
/// five characters, `...`, and its last five. Encoded text is ASCII, so the
/// cuts are at character boundaries.
fn truncate_string(text: &str) -> String {
    if text.len() <= 10 {
        return text.to_owned();
    }
    match (text.get(..5), text.get(text.len() - 5..)) {
        (Some(head), Some(tail)) => format!("{head}...{tail}"),
        _ => text.to_owned(),
    }
}

/// `Encode()` then `TruncateString()`, for byte fields.
fn truncated_encoding(bytes: &[u8]) -> String {
    truncate_string(&encode(bytes))
}

pub fn list_public_certificates_request_to_readable_dictionary(
    request: &ListPublicCertificatesRequest,
) -> Dict {
    let secret_ids_list: List = request
        .secret_ids
        .iter()
        .map(|secret_id| Value::from(truncated_encoding(secret_id)))
        .collect();
    DictBuilder::default()
        .set("parent", request.parent.as_str())
        .set("page_size", request.page_size)
        .set("page_token", request.page_token.as_str())
        .set("secret_ids", secret_ids_list)
        .build()
}

pub fn list_public_certificates_response_to_readable_dictionary(
    response: &ListPublicCertificatesResponse,
) -> Dict {
    let public_certificates_list: List = response
        .public_certificates
        .iter()
        .map(|certificate| Value::from(public_certificate_to_readable_dictionary(certificate)))
        .collect();
    DictBuilder::default()
        .set("next_page_token", response.next_page_token.as_str())
        .set("public_certificates", public_certificates_list)
        .build()
}

pub fn public_certificate_to_readable_dictionary(certificate: &PublicCertificate) -> Dict {
    DictBuilder::default()
        .set("secret_id", truncated_encoding(&certificate.secret_id))
        .set("secret_key", truncated_encoding(&certificate.secret_key))
        .set("public_key", truncated_encoding(&certificate.public_key))
        .set(
            "start_time",
            timestamp_to_readable_dictionary(&certificate.start_time),
        )
        .set(
            "end_time",
            timestamp_to_readable_dictionary(&certificate.end_time),
        )
        .set("for_selected_contacts", certificate.for_selected_contacts)
        .set(
            "metadata_encryption_key",
            truncated_encoding(&certificate.metadata_encryption_key),
        )
        .set(
            "encrypted_metadata_bytes",
            truncated_encoding(&certificate.encrypted_metadata_bytes),
        )
        .set(
            "metadata_encryption_key_tag",
            truncated_encoding(&certificate.metadata_encryption_key_tag),
        )
        .set("for_self_share", certificate.for_self_share)
        .build()
}

pub fn timestamp_to_readable_dictionary(timestamp: &Timestamp) -> Dict {
    DictBuilder::default()
        .set("seconds", timestamp.seconds.to_string())
        .set("nanos", timestamp.nanos.to_string())
        .build()
}

pub fn list_contact_people_request_to_readable_dictionary(
    request: &ListContactPeopleRequest,
) -> Dict {
    DictBuilder::default()
        .set("page_size", request.page_size)
        .set("page_token", request.page_token.as_str())
        .build()
}

pub fn list_contact_people_response_to_readable_dictionary(
    response: &ListContactPeopleResponse,
) -> Dict {
    let contact_records_list: List = response
        .contact_records
        .iter()
        .map(|contact_record| Value::from(contact_record_to_readable_dictionary(contact_record)))
        .collect();
    DictBuilder::default()
        .set("contact_records", contact_records_list)
        .set("next_page_token", response.next_page_token.as_str())
        .build()
}

pub fn contact_record_to_readable_dictionary(contact_record: &ContactRecord) -> Dict {
    let identifiers_list: List = contact_record
        .identifiers
        .iter()
        .map(|identifier| Value::from(identifier_to_readable_dictionary(identifier)))
        .collect();
    DictBuilder::default()
        .set("id", contact_record.id.as_str())
        .set("person_name", contact_record.person_name.as_str())
        .set("image_url", contact_record.image_url.as_str())
        .set("identifiers", identifiers_list)
        .build()
}

/// `IdentifierToReadableDictionary()`. The key "identifier" is set from the
/// obfuscated GAIA ID and then set again from the phone number, so the phone
/// number is the value when both are set.
pub fn identifier_to_readable_dictionary(identifier: &ContactIdentifier) -> Dict {
    let mut dict = Dict::new();
    if !identifier.obfuscated_gaia.is_empty() {
        dict.insert(
            "identifier".to_owned(),
            Value::from(identifier.obfuscated_gaia.as_str()),
        );
        dict.insert(
            "identifier".to_owned(),
            Value::from(identifier.phone_number.as_str()),
        );
    } else if !identifier.account_name.is_empty() {
        dict.insert(
            "identifier".to_owned(),
            Value::from(identifier.account_name.as_str()),
        );
    }
    dict
}

pub fn update_device_request_to_readable_dictionary(request: &UpdateDeviceRequest) -> Dict {
    DictBuilder::default()
        .set("device", device_to_readable_dictionary(&request.device))
        .set(
            "update_mask",
            field_mask_to_readable_dictionary(&request.update_mask),
        )
        .build()
}

pub fn device_to_readable_dictionary(device: &Device) -> Dict {
    let contacts_list: List = device
        .contacts
        .iter()
        .map(|contact| Value::from(contact_to_readable_dictionary(contact)))
        .collect();
    let public_certificates_list: List = device
        .public_certificates
        .iter()
        .map(|certificate| Value::from(public_certificate_to_readable_dictionary(certificate)))
        .collect();
    DictBuilder::default()
        .set("name", device.name.as_str())
        .set("display_name", device.display_name.as_str())
        .set("contacts", contacts_list)
        .set("public_certificates", public_certificates_list)
        .build()
}

pub fn contact_to_readable_dictionary(contact: &Contact) -> Dict {
    DictBuilder::default()
        .set(
            "identifier",
            identifier_to_readable_dictionary(&contact.identifier),
        )
        .set("is_selected", contact.is_selected)
        .build()
}

pub fn field_mask_to_readable_dictionary(mask: &FieldMask) -> Dict {
    let paths_list: List = mask
        .paths
        .iter()
        .map(|path| Value::from(path.as_str()))
        .collect();
    DictBuilder::default().set("paths", paths_list).build()
}

pub fn update_device_response_to_readable_dictionary(response: &UpdateDeviceResponse) -> Dict {
    DictBuilder::default()
        .set("device", device_to_readable_dictionary(&response.device))
        .set("person_name", response.person_name.as_str())
        .set("image_url", response.image_url.as_str())
        .set("image_token", response.image_token.as_str())
        .build()
}

pub fn encrypted_metadata_to_readable_dictionary(data: &EncryptedMetadata) -> Dict {
    DictBuilder::default()
        .set("device_name", data.device_name.as_str())
        .set("full_name", data.full_name.as_str())
        .set("icon_url", data.icon_url.as_str())
        .set(
            "bluetooth_mac_address",
            truncated_encoding(&data.bluetooth_mac_address),
        )
        .set("obfuscated_gaia_id", data.obfuscated_gaia_id.as_str())
        .set("account_name", data.account_name.as_str())
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_keeps_short_text() {
        assert_eq!(truncate_string("0123456789"), "0123456789");
        assert_eq!(truncate_string("01234567890"), "01234...67890");
    }

    #[test]
    fn encodes_with_padding_and_truncates() {
        // "abc" is "YWJj" in base64url; a longer input is cut.
        assert_eq!(encode(b"abc"), "YWJj");
        assert_eq!(encode(b"a"), "YQ==");
        // "abcdefgh" encodes to 12 characters, which are cut.
        assert_eq!(truncated_encoding(b"abcdefgh"), "YWJjZ...mZ2g=");
        // 20 zero bytes encode to 27 "A" and one "=", so the tail ends with "=".
        assert_eq!(truncated_encoding(&[0u8; 20]), "AAAAA...AAAA=");
    }

    #[test]
    fn timestamp_is_text() {
        let dict = timestamp_to_readable_dictionary(&Timestamp {
            seconds: -5,
            nanos: 7,
        });
        assert_eq!(dict.get("seconds"), Some(&Value::from("-5")));
        assert_eq!(dict.get("nanos"), Some(&Value::from("7")));
    }

    #[test]
    fn identifier_prefers_phone_number_over_gaia_as_in_cpp() {
        let dict = identifier_to_readable_dictionary(&ContactIdentifier {
            obfuscated_gaia: "gaia".to_owned(),
            phone_number: "555".to_owned(),
            account_name: "name".to_owned(),
        });
        assert_eq!(dict.len(), 1);
        assert_eq!(dict.get("identifier"), Some(&Value::from("555")));

        let dict = identifier_to_readable_dictionary(&ContactIdentifier {
            account_name: "name".to_owned(),
            ..Default::default()
        });
        assert_eq!(dict.get("identifier"), Some(&Value::from("name")));

        assert!(identifier_to_readable_dictionary(&ContactIdentifier::default()).is_empty());
    }

    #[test]
    fn device_dictionary_has_fields_in_order_of_keys() {
        let device = Device {
            name: "devices/1".to_owned(),
            display_name: "Phone".to_owned(),
            ..Default::default()
        };
        let dict = device_to_readable_dictionary(&device);
        assert_eq!(dict.get("name"), Some(&Value::from("devices/1")));
        assert_eq!(dict.get("display_name"), Some(&Value::from("Phone")));
        assert_eq!(dict.get("contacts"), Some(&Value::List(Vec::new())));
        assert_eq!(
            dict.get("public_certificates"),
            Some(&Value::List(Vec::new()))
        );
    }
}
