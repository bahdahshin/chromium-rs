// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/wallet/core/browser/proto/api_v1.proto` and
//! `pass.proto` that the pass requests use: `api::GetPrivatePassesRequest`,
//! `api::GetPrivatePassResult`, `api::GetPrivatePassesResponse`,
//! `api::UpsertPrivatePassRequest`, `api::UpsertPrivatePassResponse`,
//! `api::Pass`, `api::UpsertPassRequest` and `api::UpsertPassResponse`.
//!
//! chromium-proto does not generate `api_v1.proto`, so the messages are written
//! here by hand, with the field numbers of the .proto file. They implement the
//! same `chromium_proto::wire::Message` trait as the generated code. The
//! `PrivatePass`, `RpcStatus` and `ClientInfo` types are the generated or
//! hand-written ones of the other crates.

use chromium_proto::components::wallet::core::browser::proto::common::RpcStatus;
use chromium_proto::components::wallet::core::browser::proto::private_pass::PrivatePass;
use chromium_proto::wire::{self, Error, Message, Reader};
use components_web_distiller_s1::wallet_api::ClientInfo;

/// `api::GetPrivatePassesRequest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetPrivatePassesRequest {
    pub pass_ids: Vec<String>,
    pub client_info: Option<ClientInfo>,
    pub unknown_fields: Vec<u8>,
}

impl Message for GetPrivatePassesRequest {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => {
                wire::get_rep::<wire::Str>(&mut self.pass_ids, 1, wire, r, &mut self.unknown_fields)
            }
            2 => wire::get_opt::<wire::Msg<ClientInfo>>(
                &mut self.client_info,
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
        wire::put_rep::<wire::Str>(w, 1, &self.pass_ids);
        wire::put_opt::<wire::Msg<ClientInfo>>(w, 2, &self.client_info);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<GetPrivatePassesRequest> =
            std::sync::LazyLock::new(<GetPrivatePassesRequest as Default>::default);
        &DEFAULT
    }
}

/// The `result` oneof of `api::GetPrivatePassResult`.
#[derive(Clone, Debug, PartialEq)]
pub enum GetPrivatePassResultOneof {
    PrivatePass(Box<PrivatePass>),
    Error(RpcStatus),
}

/// `api::GetPrivatePassResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetPrivatePassResult {
    pub pass_id: Option<String>,
    pub result: Option<GetPrivatePassResultOneof>,
    pub unknown_fields: Vec<u8>,
}

impl Message for GetPrivatePassResult {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Str>(&mut self.pass_id, 1, wire, r, &mut self.unknown_fields)
            }
            2 if wire == <wire::Msg<PrivatePass> as wire::Kind>::WIRE => {
                let current = match self.result.take() {
                    Some(GetPrivatePassResultOneof::PrivatePass(pass)) => Some(*pass),
                    _ => None,
                };
                if let Some(pass) = wire::get_one::<wire::Msg<PrivatePass>>(
                    current,
                    2,
                    r,
                    &mut self.unknown_fields,
                )? {
                    self.result = Some(GetPrivatePassResultOneof::PrivatePass(Box::new(pass)));
                }
                Ok(true)
            }
            3 if wire == <wire::Msg<RpcStatus> as wire::Kind>::WIRE => {
                let current = match self.result.take() {
                    Some(GetPrivatePassResultOneof::Error(status)) => Some(status),
                    _ => None,
                };
                if let Some(status) =
                    wire::get_one::<wire::Msg<RpcStatus>>(current, 3, r, &mut self.unknown_fields)?
                {
                    self.result = Some(GetPrivatePassResultOneof::Error(status));
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 1, &self.pass_id);
        match &self.result {
            Some(GetPrivatePassResultOneof::PrivatePass(pass)) => {
                wire::put_one::<wire::Msg<PrivatePass>>(w, 2, pass)
            }
            Some(GetPrivatePassResultOneof::Error(status)) => {
                wire::put_one::<wire::Msg<RpcStatus>>(w, 3, status)
            }
            None => {}
        }
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<GetPrivatePassResult> =
            std::sync::LazyLock::new(<GetPrivatePassResult as Default>::default);
        &DEFAULT
    }
}

/// `api::GetPrivatePassesResponse`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GetPrivatePassesResponse {
    pub results: Vec<GetPrivatePassResult>,
    pub unknown_fields: Vec<u8>,
}

impl Message for GetPrivatePassesResponse {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => wire::get_rep::<wire::Msg<GetPrivatePassResult>>(
                &mut self.results,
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
        wire::put_rep::<wire::Msg<GetPrivatePassResult>>(w, 1, &self.results);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<GetPrivatePassesResponse> =
            std::sync::LazyLock::new(<GetPrivatePassesResponse as Default>::default);
        &DEFAULT
    }
}

/// `api::UpsertPrivatePassRequest::SessionId::UUID`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionIdUuid {
    pub most_significant_uuid_bits: Option<u64>,
    pub least_significant_uuid_bits: Option<u64>,
    pub unknown_fields: Vec<u8>,
}

impl Message for SessionIdUuid {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => wire::get_opt::<wire::Uint64>(
                &mut self.most_significant_uuid_bits,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Uint64>(
                &mut self.least_significant_uuid_bits,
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
        wire::put_opt::<wire::Uint64>(w, 1, &self.most_significant_uuid_bits);
        wire::put_opt::<wire::Uint64>(w, 2, &self.least_significant_uuid_bits);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<SessionIdUuid> =
            std::sync::LazyLock::new(<SessionIdUuid as Default>::default);
        &DEFAULT
    }
}

/// `api::UpsertPrivatePassRequest::SessionId`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionId {
    pub uuid: Option<SessionIdUuid>,
    pub unknown_fields: Vec<u8>,
}

impl Message for SessionId {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<SessionIdUuid>>(
                &mut self.uuid,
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
        wire::put_opt::<wire::Msg<SessionIdUuid>>(w, 1, &self.uuid);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<SessionId> =
            std::sync::LazyLock::new(<SessionId as Default>::default);
        &DEFAULT
    }
}

/// `api::UpsertPrivatePassRequest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpsertPrivatePassRequest {
    pub private_pass: Option<PrivatePass>,
    pub client_info: Option<ClientInfo>,
    pub session_id: Option<SessionId>,
    pub unknown_fields: Vec<u8>,
}

impl Message for UpsertPrivatePassRequest {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<PrivatePass>>(
                &mut self.private_pass,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Msg<ClientInfo>>(
                &mut self.client_info,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_opt::<wire::Msg<SessionId>>(
                &mut self.session_id,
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
        wire::put_opt::<wire::Msg<PrivatePass>>(w, 1, &self.private_pass);
        wire::put_opt::<wire::Msg<ClientInfo>>(w, 2, &self.client_info);
        wire::put_opt::<wire::Msg<SessionId>>(w, 3, &self.session_id);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<UpsertPrivatePassRequest> =
            std::sync::LazyLock::new(<UpsertPrivatePassRequest as Default>::default);
        &DEFAULT
    }
}

/// `api::UpsertPrivatePassResponse`. Fields 1 and 2 are reserved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpsertPrivatePassResponse {
    pub private_pass: Option<PrivatePass>,
    pub unknown_fields: Vec<u8>,
}

impl Message for UpsertPrivatePassResponse {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            3 => wire::get_opt::<wire::Msg<PrivatePass>>(
                &mut self.private_pass,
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
        wire::put_opt::<wire::Msg<PrivatePass>>(w, 3, &self.private_pass);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<UpsertPrivatePassResponse> =
            std::sync::LazyLock::new(<UpsertPrivatePassResponse as Default>::default);
        &DEFAULT
    }
}

/// `api::Pass` of `pass.proto`: the pass that a public pass request upserts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pass {
    pub pass_id: Option<String>,
    pub data: Option<PassDataOneof>,
    pub unknown_fields: Vec<u8>,
}

/// The `data` oneof of `api::Pass`.
#[derive(Clone, Debug, PartialEq)]
pub enum PassDataOneof {
    LoyaltyCard(PassLoyaltyCard),
}

/// `api::Pass::LoyaltyCard`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PassLoyaltyCard {
    pub merchant_name: Option<String>,
    pub loyalty_number: Option<String>,
    pub program_name: Option<String>,
    pub unknown_fields: Vec<u8>,
}

impl Message for PassLoyaltyCard {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => wire::get_opt::<wire::Str>(
                &mut self.merchant_name,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Str>(
                &mut self.loyalty_number,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            3 => wire::get_opt::<wire::Str>(
                &mut self.program_name,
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
        wire::put_opt::<wire::Str>(w, 1, &self.merchant_name);
        wire::put_opt::<wire::Str>(w, 2, &self.loyalty_number);
        wire::put_opt::<wire::Str>(w, 3, &self.program_name);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<PassLoyaltyCard> =
            std::sync::LazyLock::new(<PassLoyaltyCard as Default>::default);
        &DEFAULT
    }
}

impl Message for Pass {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Str>(&mut self.pass_id, 1, wire, r, &mut self.unknown_fields)
            }
            3 if wire == <wire::Msg<PassLoyaltyCard> as wire::Kind>::WIRE => {
                let current = self
                    .data
                    .take()
                    .map(|PassDataOneof::LoyaltyCard(card)| card);
                if let Some(card) = wire::get_one::<wire::Msg<PassLoyaltyCard>>(
                    current,
                    3,
                    r,
                    &mut self.unknown_fields,
                )? {
                    self.data = Some(PassDataOneof::LoyaltyCard(card));
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 1, &self.pass_id);
        match &self.data {
            Some(PassDataOneof::LoyaltyCard(card)) => {
                wire::put_one::<wire::Msg<PassLoyaltyCard>>(w, 3, card)
            }
            None => {}
        }
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<Pass> =
            std::sync::LazyLock::new(<Pass as Default>::default);
        &DEFAULT
    }
}

/// `api::UpsertPassRequest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpsertPassRequest {
    pub pass: Option<Pass>,
    pub client_info: Option<ClientInfo>,
    pub unknown_fields: Vec<u8>,
}

impl Message for UpsertPassRequest {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<Pass>>(
                &mut self.pass,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Msg<ClientInfo>>(
                &mut self.client_info,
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
        wire::put_opt::<wire::Msg<Pass>>(w, 1, &self.pass);
        wire::put_opt::<wire::Msg<ClientInfo>>(w, 2, &self.client_info);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<UpsertPassRequest> =
            std::sync::LazyLock::new(<UpsertPassRequest as Default>::default);
        &DEFAULT
    }
}

/// `api::UpsertPassResponse`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpsertPassResponse {
    pub pass_id: Option<String>,
    pub unknown_fields: Vec<u8>,
}

impl Message for UpsertPassResponse {
    fn merge_field(&mut self, number: u32, wire: u8, r: &mut Reader<'_>) -> Result<bool, Error> {
        match number {
            1 => {
                wire::get_opt::<wire::Str>(&mut self.pass_id, 1, wire, r, &mut self.unknown_fields)
            }
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 1, &self.pass_id);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<UpsertPassResponse> =
            std::sync::LazyLock::new(<UpsertPassResponse as Default>::default);
        &DEFAULT
    }
}
