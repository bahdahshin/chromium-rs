// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/fetch/fetch_api_request_proto.{h,cc}`.
//!
//! `content/common/fetch/fetch_api_request.proto` is not generated in
//! `chromium-proto`, so its two messages are written here with the wire helpers
//! of `chromium-proto`, with the field numbers of the `.proto` file.

use chromium_mojom::services::network::public::mojom::fetch_api::{
    CredentialsMode, RedirectMode, RequestMode,
};
use chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::{
    FetchAPIRequest, FetchAPIRequestHeaders, FetchCacheMode,
};
use chromium_mojom::third_party::blink::public::mojom::loader::referrer::Referrer;
use chromium_mojom::third_party::blink::public::mojom::loader::request_context_frame_type::RequestContextFrameType;
use chromium_mojom::url::mojom::url::Url;
use chromium_proto::wire::{self, Message};
use content_public_s2::referrer::Referrer as ReferrerHelper;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// `FetchAPIRequest.Referrer` of the proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReferrerMessage {
    url: Option<String>,
    /// `blink::WebReferrerPolicy`.
    policy: Option<i32>,
    unknown_fields: Vec<u8>,
}

impl Message for ReferrerMessage {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Str>(&mut self.url, 1, wire, r, &mut self.unknown_fields),
            2 => {
                wire::get_opt::<wire::Int32>(&mut self.policy, 2, wire, r, &mut self.unknown_fields)
            }
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 1, &self.url);
        wire::put_opt::<wire::Int32>(w, 2, &self.policy);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<ReferrerMessage> =
            LazyLock::new(<ReferrerMessage as Default>::default);
        &DEFAULT
    }
}

/// `content.proto.internal.FetchAPIRequest` of the proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FetchApiRequestMessage {
    /// Constructor params.
    url: Option<String>,
    method: Option<String>,
    headers: BTreeMap<String, String>,
    referrer: Option<ReferrerMessage>,
    is_reload: Option<bool>,
    // Other params.
    mode: Option<i32>,
    is_main_resource_load: Option<bool>,
    credentials_mode: Option<i32>,
    cache_mode: Option<i32>,
    redirect_mode: Option<i32>,
    integrity: Option<String>,
    keepalive: Option<bool>,
    is_reload_navigation: Option<bool>,
    is_history_navigation: Option<bool>,
    target_address_space: Option<i32>,
    unknown_fields: Vec<u8>,
}

impl Message for FetchApiRequestMessage {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        let unknown = &mut self.unknown_fields;
        match number {
            1 => wire::get_opt::<wire::Str>(&mut self.url, 1, wire, r, unknown),
            2 => wire::get_opt::<wire::Str>(&mut self.method, 2, wire, r, unknown),
            3 => wire::get_map::<wire::Str, wire::Str>(&mut self.headers, 3, wire, r, unknown),
            4 => {
                wire::get_opt::<wire::Msg<ReferrerMessage>>(&mut self.referrer, 4, wire, r, unknown)
            }
            5 => wire::get_opt::<wire::Bool>(&mut self.is_reload, 5, wire, r, unknown),
            6 => wire::get_opt::<wire::Int32>(&mut self.mode, 6, wire, r, unknown),
            7 => wire::get_opt::<wire::Bool>(&mut self.is_main_resource_load, 7, wire, r, unknown),
            9 => wire::get_opt::<wire::Int32>(&mut self.credentials_mode, 9, wire, r, unknown),
            10 => wire::get_opt::<wire::Int32>(&mut self.cache_mode, 10, wire, r, unknown),
            11 => wire::get_opt::<wire::Int32>(&mut self.redirect_mode, 11, wire, r, unknown),
            12 => wire::get_opt::<wire::Str>(&mut self.integrity, 12, wire, r, unknown),
            13 => wire::get_opt::<wire::Bool>(&mut self.keepalive, 13, wire, r, unknown),
            15 => wire::get_opt::<wire::Bool>(&mut self.is_reload_navigation, 15, wire, r, unknown),
            16 => {
                wire::get_opt::<wire::Bool>(&mut self.is_history_navigation, 16, wire, r, unknown)
            }
            17 => {
                wire::get_opt::<wire::Int32>(&mut self.target_address_space, 17, wire, r, unknown)
            }
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Str>(w, 1, &self.url);
        wire::put_opt::<wire::Str>(w, 2, &self.method);
        wire::put_map::<wire::Str, wire::Str>(w, 3, &self.headers);
        wire::put_opt::<wire::Msg<ReferrerMessage>>(w, 4, &self.referrer);
        wire::put_opt::<wire::Bool>(w, 5, &self.is_reload);
        wire::put_opt::<wire::Int32>(w, 6, &self.mode);
        wire::put_opt::<wire::Bool>(w, 7, &self.is_main_resource_load);
        wire::put_opt::<wire::Int32>(w, 9, &self.credentials_mode);
        wire::put_opt::<wire::Int32>(w, 10, &self.cache_mode);
        wire::put_opt::<wire::Int32>(w, 11, &self.redirect_mode);
        wire::put_opt::<wire::Str>(w, 12, &self.integrity);
        wire::put_opt::<wire::Bool>(w, 13, &self.keepalive);
        wire::put_opt::<wire::Bool>(w, 15, &self.is_reload_navigation);
        wire::put_opt::<wire::Bool>(w, 16, &self.is_history_navigation);
        wire::put_opt::<wire::Int32>(w, 17, &self.target_address_space);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: LazyLock<FetchApiRequestMessage> =
            LazyLock::new(<FetchApiRequestMessage as Default>::default);
        &DEFAULT
    }
}

/// Converts a number that the proto holds to an enum. A number that the enum
/// does not list gives the default, and the getters of unset fields give zero.
fn enum_from_number<E: Default>(number: Option<i32>, from: impl Fn(i32) -> Option<E>) -> E {
    from(number.unwrap_or(0)).unwrap_or_default()
}

/// `GURL(url).spec()`: the canonical form of `url`, or an empty string if it
/// does not parse. The spec of a `GURL` is ASCII.
fn canonical_spec(url: &str) -> String {
    String::from_utf8_lossy(url_parse_s1::gurl(url).spec()).into_owned()
}

/// Serializes `request` to the bytes of the proto.
pub fn serialize_fetch_request_to_string(request: &FetchAPIRequest) -> Vec<u8> {
    let referrer = request.referrer.as_ref().map(|referrer| ReferrerMessage {
        url: Some(canonical_spec(&referrer.url.url)),
        policy: Some(referrer.policy as i32),
        unknown_fields: Vec::new(),
    });
    let request_proto = FetchApiRequestMessage {
        url: Some(canonical_spec(&request.url.url)),
        method: Some(request.method.clone()),
        headers: request.headers.headers.clone(),
        referrer,
        is_reload: Some(request.is_reload),
        mode: Some(request.mode as i32),
        is_main_resource_load: Some(request.is_main_resource_load),
        credentials_mode: Some(request.credentials_mode as i32),
        cache_mode: Some(request.cache_mode as i32),
        redirect_mode: Some(request.redirect_mode as i32),
        integrity: request.integrity.clone(),
        keepalive: Some(request.keepalive),
        is_reload_navigation: Some(request.is_reload),
        is_history_navigation: Some(request.is_history_navigation),
        target_address_space: Some(request.target_address_space as i32),
        unknown_fields: Vec::new(),
    };
    request_proto.encode()
}

/// Parses the bytes of the proto into a request. Bytes that do not parse give
/// an empty request.
pub fn deserialize_fetch_request_from_string(serialized: &[u8]) -> FetchAPIRequest {
    let Ok(request_proto) = FetchApiRequestMessage::decode(serialized) else {
        return FetchAPIRequest::default();
    };

    let referrer_proto = request_proto
        .referrer
        .clone()
        .unwrap_or_else(|| ReferrerMessage::default_instance().clone());
    let referrer = Referrer {
        url: Url {
            url: canonical_spec(&referrer_proto.url.unwrap_or_default()),
        },
        policy: ReferrerHelper::convert_to_policy(referrer_proto.policy.unwrap_or(0)),
    };

    FetchAPIRequest {
        mode: enum_from_number(request_proto.mode, RequestMode::from_i32),
        is_main_resource_load: request_proto.is_main_resource_load.unwrap_or(false),
        frame_type: RequestContextFrameType::kNone,
        url: Url {
            url: canonical_spec(&request_proto.url.unwrap_or_default()),
        },
        method: request_proto.method.unwrap_or_default(),
        headers: FetchAPIRequestHeaders {
            headers: request_proto.headers.clone(),
        },
        referrer: Some(referrer),
        // The C++ copies `is_reload_navigation` into `is_reload`.
        is_reload: request_proto.is_reload_navigation.unwrap_or(false),
        credentials_mode: enum_from_number(
            request_proto.credentials_mode,
            CredentialsMode::from_i32,
        ),
        cache_mode: enum_from_number(request_proto.cache_mode, FetchCacheMode::from_i32),
        redirect_mode: enum_from_number(request_proto.redirect_mode, RedirectMode::from_i32),
        integrity: request_proto.integrity.clone(),
        keepalive: request_proto.keepalive.unwrap_or(false),
        is_history_navigation: request_proto.is_history_navigation.unwrap_or(false),
        target_address_space: enum_from_number(
            request_proto.target_address_space,
            IPAddressSpace::from_i32,
        ),
        ..FetchAPIRequest::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;

    #[test]
    fn serialize_deserialize_round_trip() {
        let request = FetchAPIRequest {
            mode: RequestMode::kSameOrigin,
            is_main_resource_load: true,
            url: Url {
                url: "foo.com".to_string(),
            },
            method: "GET".to_string(),
            headers: FetchAPIRequestHeaders {
                headers: BTreeMap::from([("User-Agent".to_string(), "Chrome".to_string())]),
            },
            referrer: Some(Referrer {
                url: Url {
                    url: "bar.com".to_string(),
                },
                policy: ReferrerPolicy::kNoReferrerWhenDowngrade,
            }),
            credentials_mode: CredentialsMode::kSameOrigin,
            cache_mode: FetchCacheMode::kForceCache,
            redirect_mode: RedirectMode::kManual,
            integrity: Some("integrity".to_string()),
            keepalive: true,
            is_reload: true,
            ..FetchAPIRequest::default()
        };

        let serialized = serialize_fetch_request_to_string(&request);
        let round_trip = deserialize_fetch_request_from_string(&serialized);
        assert_eq!(serialize_fetch_request_to_string(&round_trip), serialized);
    }

    #[test]
    fn urls_are_canonical_like_gurl() {
        // The serialized form of a GURL is its canonical spec. A URL without a
        // scheme is not valid, so its spec is empty.
        let request = FetchAPIRequest {
            url: Url {
                url: "HTTPS://Foo.com".to_string(),
            },
            ..FetchAPIRequest::default()
        };
        let serialized = serialize_fetch_request_to_string(&request);
        let round_trip = deserialize_fetch_request_from_string(&serialized);
        assert_eq!(round_trip.url.url, "https://foo.com/");
        assert_eq!(canonical_spec("foo.com"), "");
    }

    #[test]
    fn bytes_that_do_not_parse_give_an_empty_request() {
        // A field with the wire type 7, which does not exist.
        let request = deserialize_fetch_request_from_string(&[0x0f]);
        assert_eq!(request.url.url, "");
        assert_eq!(request.method, "");
    }
}
