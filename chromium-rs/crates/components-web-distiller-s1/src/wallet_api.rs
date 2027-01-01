// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/wallet/core/browser/proto/client_info.proto`
//! and `api_v1.proto` that the wallet requests use: `wallet::ClientInfo`,
//! `api::GetDetailsForUpsertPassRequest` and `api::GetDetailsForUpsertPassResponse`.
//!
//! chromium-proto does not generate these two files, so the messages are
//! written here by hand, with the field numbers and enum numbers of the .proto
//! files. They implement the same `chromium_proto::wire::Message` trait as the
//! generated code. Only the fields that the wallet requests use are present.
//! The other oneof variant of `ClientInfo` and the reserved field 2 of the
//! response are read as unknown fields.

use chromium_proto::components::wallet::core::browser::proto::common::LegalMessage;
use chromium_proto::wire::{self, EnumType, Message};

/// `wallet::ClientInfo::ChromeClientInfo::Platform`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChromeClientInfoPlatform {
    #[default]
    Unspecified,
    Windows,
    MacOs,
    Linux,
    ChromeOs,
    Android,
    Ios,
    /// A number that the .proto file does not list.
    Unknown(i32),
}

impl EnumType for ChromeClientInfoPlatform {
    const CLOSED: bool = true;

    fn number(self) -> i32 {
        match self {
            Self::Unspecified => 0,
            Self::Windows => 1,
            Self::MacOs => 2,
            Self::Linux => 3,
            Self::ChromeOs => 4,
            Self::Android => 5,
            Self::Ios => 6,
            Self::Unknown(number) => number,
        }
    }

    fn from_number(number: i32) -> Self {
        match number {
            0 => Self::Unspecified,
            1 => Self::Windows,
            2 => Self::MacOs,
            3 => Self::Linux,
            4 => Self::ChromeOs,
            5 => Self::Android,
            6 => Self::Ios,
            other => Self::Unknown(other),
        }
    }

    fn is_valid(self) -> bool {
        !matches!(self, Self::Unknown(_))
    }
}

/// `wallet::ClientInfo::ChromeClientInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChromeClientInfo {
    pub version: Option<String>,
    pub platform: Option<ChromeClientInfoPlatform>,
    pub unknown_fields: Vec<u8>,
}

impl Message for ChromeClientInfo {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Str>(&mut self.version, 1, wire, r, &mut self.unknown_fields)
            }
            2 => wire::get_opt::<wire::Enum<ChromeClientInfoPlatform>>(
                &mut self.platform,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 1, &self.version);
        wire::put_opt::<wire::Enum<ChromeClientInfoPlatform>>(w, 2, &self.platform);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<ChromeClientInfo> =
            std::sync::LazyLock::new(<ChromeClientInfo as Default>::default);
        &DEFAULT
    }
}

/// `wallet::ClientInfo`. The `info` oneof is only set to `chrome_client_info`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientInfo {
    pub chrome_client_info: Option<ChromeClientInfo>,
    pub unknown_fields: Vec<u8>,
}

impl Message for ClientInfo {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<ChromeClientInfo>>(
                &mut self.chrome_client_info,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Msg<ChromeClientInfo>>(w, 1, &self.chrome_client_info);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<ClientInfo> =
            std::sync::LazyLock::new(<ClientInfo as Default>::default);
        &DEFAULT
    }
}

/// `api::GetDetailsForUpsertPassRequest::PassType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestPassType {
    #[default]
    Unspecified,
    VehicleRegistration,
    LoyaltyCard,
    /// A number that the .proto file does not list.
    Unknown(i32),
}

impl EnumType for RequestPassType {
    const CLOSED: bool = true;

    fn number(self) -> i32 {
        match self {
            Self::Unspecified => 0,
            Self::VehicleRegistration => 1,
            Self::LoyaltyCard => 2,
            Self::Unknown(number) => number,
        }
    }

    fn from_number(number: i32) -> Self {
        match number {
            0 => Self::Unspecified,
            1 => Self::VehicleRegistration,
            2 => Self::LoyaltyCard,
            other => Self::Unknown(other),
        }
    }

    fn is_valid(self) -> bool {
        !matches!(self, Self::Unknown(_))
    }
}

/// `api::GetDetailsForUpsertPassRequest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDetailsForUpsertPassRequest {
    pub client_info: Option<ClientInfo>,
    pub pass_type: Option<RequestPassType>,
    pub unknown_fields: Vec<u8>,
}

impl Message for GetDetailsForUpsertPassRequest {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<ClientInfo>>(
                &mut self.client_info,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Enum<RequestPassType>>(
                &mut self.pass_type,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Msg<ClientInfo>>(w, 1, &self.client_info);
        wire::put_opt::<wire::Enum<RequestPassType>>(w, 2, &self.pass_type);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<GetDetailsForUpsertPassRequest> =
            std::sync::LazyLock::new(<GetDetailsForUpsertPassRequest as Default>::default);
        &DEFAULT
    }
}

/// `api::GetDetailsForUpsertPassResponse::UserEligibility`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResponseUserEligibility {
    #[default]
    Unspecified,
    Eligible,
    Ineligible,
    /// A number that the .proto file does not list.
    Unknown(i32),
}

impl EnumType for ResponseUserEligibility {
    const CLOSED: bool = true;

    fn number(self) -> i32 {
        match self {
            Self::Unspecified => 0,
            Self::Eligible => 1,
            Self::Ineligible => 2,
            Self::Unknown(number) => number,
        }
    }

    fn from_number(number: i32) -> Self {
        match number {
            0 => Self::Unspecified,
            1 => Self::Eligible,
            2 => Self::Ineligible,
            other => Self::Unknown(other),
        }
    }

    fn is_valid(self) -> bool {
        !matches!(self, Self::Unknown(_))
    }
}

/// `api::GetDetailsForUpsertPassResponse`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetDetailsForUpsertPassResponse {
    pub legal_message: Option<LegalMessage>,
    pub user_eligibility: Option<ResponseUserEligibility>,
    pub unknown_fields: Vec<u8>,
}

impl Message for GetDetailsForUpsertPassResponse {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<LegalMessage>>(
                &mut self.legal_message,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_opt::<wire::Enum<ResponseUserEligibility>>(
                &mut self.user_eligibility,
                3,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Msg<LegalMessage>>(w, 1, &self.legal_message);
        wire::put_opt::<wire::Enum<ResponseUserEligibility>>(w, 3, &self.user_eligibility);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<GetDetailsForUpsertPassResponse> =
            std::sync::LazyLock::new(<GetDetailsForUpsertPassResponse as Default>::default);
        &DEFAULT
    }
}
