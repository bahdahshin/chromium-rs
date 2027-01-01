// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Nearby Share messages that the C++ code reads, as plain structs.
//!
//! The protos `third_party/nearby/sharing/proto/*.proto` are not in
//! chromium-proto. These structs have the fields that the conversions and the
//! contacts manager use, with the same presence rules as C++: a `bytes` field is
//! `Vec<u8>`, and an unset field has its default value. Field names are the
//! proto names.

/// `nearby::sharing::proto::Timestamp`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timestamp {
    pub seconds: i64,
    pub nanos: i32,
}

/// `nearby::sharing::proto::PublicCertificate`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicCertificate {
    pub secret_id: Vec<u8>,
    pub secret_key: Vec<u8>,
    pub public_key: Vec<u8>,
    pub start_time: Timestamp,
    pub end_time: Timestamp,
    pub for_selected_contacts: bool,
    pub metadata_encryption_key: Vec<u8>,
    pub encrypted_metadata_bytes: Vec<u8>,
    pub metadata_encryption_key_tag: Vec<u8>,
    pub for_self_share: bool,
}

/// `nearby::sharing::proto::ListPublicCertificatesRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListPublicCertificatesRequest {
    pub parent: String,
    pub page_size: i32,
    pub page_token: String,
    pub secret_ids: Vec<Vec<u8>>,
}

/// `nearby::sharing::proto::ListPublicCertificatesResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListPublicCertificatesResponse {
    pub public_certificates: Vec<PublicCertificate>,
    pub next_page_token: String,
}

/// `nearby::sharing::proto::Contact::Identifier`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactIdentifier {
    pub obfuscated_gaia: String,
    pub phone_number: String,
    pub account_name: String,
}

/// `nearby::sharing::proto::ContactRecord`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactRecord {
    pub id: String,
    pub person_name: String,
    pub image_url: String,
    pub identifiers: Vec<ContactIdentifier>,
}

/// `nearby::sharing::proto::ListContactPeopleRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListContactPeopleRequest {
    pub page_size: i32,
    pub page_token: String,
}

/// `nearby::sharing::proto::ListContactPeopleResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListContactPeopleResponse {
    pub contact_records: Vec<ContactRecord>,
    pub next_page_token: String,
}

/// `nearby::sharing::proto::Contact`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contact {
    pub identifier: ContactIdentifier,
    pub is_selected: bool,
}

/// `nearby::sharing::proto::Device`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub display_name: String,
    pub contacts: Vec<Contact>,
    pub public_certificates: Vec<PublicCertificate>,
}

/// `nearby::sharing::proto::FieldMask`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldMask {
    pub paths: Vec<String>,
}

/// `nearby::sharing::proto::UpdateDeviceRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateDeviceRequest {
    pub device: Device,
    pub update_mask: FieldMask,
}

/// `nearby::sharing::proto::UpdateDeviceResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateDeviceResponse {
    pub device: Device,
    pub person_name: String,
    pub image_url: String,
    pub image_token: String,
}

/// `nearby::sharing::proto::EncryptedMetadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncryptedMetadata {
    pub device_name: String,
    pub full_name: String,
    pub icon_url: String,
    pub bluetooth_mac_address: Vec<u8>,
    pub obfuscated_gaia_id: String,
    pub account_name: String,
}
