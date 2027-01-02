// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The messages of `components/site_token_provider/proto/site_token_data.proto`,
//! package `site_token_provider.proto`.
//!
//! The generated code is not in `chromium-proto`, so the messages are written
//! here. They are proto3: a string field that is not set is the empty string.

use std::sync::LazyLock;

use chromium_proto::wire::{self, Message};

/// `site_token_provider::proto::SiteToken`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteToken {
    pub domain: String,
    pub token: String,
    unknown_fields: Vec<u8>,
}

impl Message for SiteToken {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => {
                wire::get_plain::<wire::Str>(&mut self.domain, 1, wire, r, &mut self.unknown_fields)
            }
            2 => {
                wire::get_plain::<wire::Str>(&mut self.token, 2, wire, r, &mut self.unknown_fields)
            }
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_plain::<wire::Str>(w, 1, &self.domain);
        wire::put_plain::<wire::Str>(w, 2, &self.token);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<SiteToken> = LazyLock::new(<SiteToken as Default>::default);
        &DEFAULT
    }
}

/// `site_token_provider::proto::GeneratePlatformSiteTokensRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GeneratePlatformSiteTokensRequest {
    pub name: String,
    unknown_fields: Vec<u8>,
}

impl Message for GeneratePlatformSiteTokensRequest {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_plain::<wire::Str>(&mut self.name, 1, wire, r, &mut self.unknown_fields),
            _ => Ok(false),
        }
    }
    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }
    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_plain::<wire::Str>(w, 1, &self.name);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<GeneratePlatformSiteTokensRequest> =
            LazyLock::new(<GeneratePlatformSiteTokensRequest as Default>::default);
        &DEFAULT
    }
}

/// `site_token_provider::proto::GeneratePlatformSiteTokensResponse`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GeneratePlatformSiteTokensResponse {
    pub site_tokens: Vec<SiteToken>,
    unknown_fields: Vec<u8>,
}

impl Message for GeneratePlatformSiteTokensResponse {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_rep::<wire::Msg<SiteToken>>(
                &mut self.site_tokens,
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
        wire::put_rep::<wire::Msg<SiteToken>>(w, 1, &self.site_tokens);
        w.extend_from_slice(&self.unknown_fields);
    }
    fn is_initialized(&self) -> bool {
        self.site_tokens.iter().all(Message::is_initialized)
    }
    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<GeneratePlatformSiteTokensResponse> =
            LazyLock::new(<GeneratePlatformSiteTokensResponse as Default>::default);
        &DEFAULT
    }
}
