// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `chrome/browser/nearby_sharing/instantmessaging/proto/instantmessaging.proto`
//! that the request builder sets and reads.
//!
//! The generated classes are not in `chromium-proto`, so this module stands in for
//! them. It keeps the fields of the `.proto` file that this crate uses, with their
//! proto3 defaults. Enum values keep their numbers. A message field that proto3
//! tracks for presence is an `Option`.

/// `LocationStandard::Format`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LocationStandardFormat {
    #[default]
    Unknown = 0,
    E164Calling = 1,
    Iso31661Alpha2 = 2,
}

/// `LocationHint`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocationHint {
    pub location: String,
    pub format: LocationStandardFormat,
}

/// `IdType::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IdType {
    #[default]
    Unset = 0,
    NearbyId = 27,
}

/// `Id`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Id {
    pub r#type: IdType,
    pub id: String,
    pub app: String,
    pub location_hint: Option<LocationHint>,
}

/// `ApiVersion::Value`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApiVersion {
    #[default]
    Unknown = 0,
    V4 = 4,
}

/// `Platform::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Platform {
    #[default]
    Unknown = 0,
    Desktop = 6,
}

/// `ClientInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientInfo {
    pub version_major: i32,
    pub version_minor: i32,
    pub version_point: i32,
    pub api_version: ApiVersion,
    pub platform_type: Platform,
}

/// `RequestHeader`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestHeader {
    pub request_id: String,
    pub app: String,
    pub client_info: Option<ClientInfo>,
    pub requester_id: Option<Id>,
}

/// `SendMessageExpressRequest`. The message field is not set by the builder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SendMessageExpressRequest {
    pub header: Option<RequestHeader>,
    pub dest_id: Option<Id>,
}

/// `ReceiveMessagesExpressRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReceiveMessagesExpressRequest {
    pub header: Option<RequestHeader>,
}
