// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/oobe_quick_start/connectivity/account_transfer_client_data.{h,cc}`.
//!
//! The Rust `Value` holds text, so the challenge must be UTF-8 for the JSON to
//! be written. Base64url text always is. A challenge that is not UTF-8 makes
//! `create_json` return an empty string, as `WriteJson(...).value_or("")` does
//! when the writer fails.

use chromeos_ash_s32::quick_start_types::Base64UrlString;
use chromium_base::value::{Dict, Value};
use crypto_s1::hash::{sha256, SHA256_SIZE};
use crypto_s1::primitives::Primitives;
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

/// `kClientDataTypeKey`.
pub const CLIENT_DATA_TYPE_KEY: &str = "type";
/// `kClientDataChallengeKey`.
pub const CLIENT_DATA_CHALLENGE_KEY: &str = "challenge";
/// `kClientDataOriginKey`.
pub const CLIENT_DATA_ORIGIN_KEY: &str = "origin";
/// `kClientDataCrossOriginKey`.
pub const CLIENT_DATA_CROSS_ORIGIN_KEY: &str = "crossOrigin";
/// `kCtapRequestType`.
pub const CTAP_REQUEST_TYPE: &str = "webauthn.get";
/// `kOrigin`.
pub const ORIGIN: &str = "https://accounts.google.com";

/// `AccountTransferClientData`: the `client_data` payload of the FIDO
/// assertion flow, as JSON and as its SHA-256 hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountTransferClientData {
    challenge_b64url: Base64UrlString,
}

impl AccountTransferClientData {
    /// `AccountTransferClientData(Base64UrlString challenge_b64url)`.
    pub fn new(challenge_b64url: Base64UrlString) -> Self {
        Self { challenge_b64url }
    }

    /// `GetChallengeBase64URLString()`.
    pub fn get_challenge_base64url_string(&self) -> Base64UrlString {
        self.challenge_b64url.clone()
    }

    /// `CreateJson()`: the compact JSON with sorted keys.
    pub fn create_json(&self) -> String {
        let origin = Origin::create(&Url::default(), &gurl(ORIGIN));
        // The serialized origin of an https URL is ASCII.
        let origin_text = String::from_utf8(origin.serialize()).unwrap_or_default();
        let Ok(challenge) = String::from_utf8(self.challenge_b64url.0.clone()) else {
            return String::new();
        };
        let mut dict = Dict::new();
        dict.insert(CLIENT_DATA_ORIGIN_KEY.to_string(), Value::from(origin_text));
        dict.insert(
            CLIENT_DATA_TYPE_KEY.to_string(),
            Value::from(CTAP_REQUEST_TYPE),
        );
        dict.insert(
            CLIENT_DATA_CHALLENGE_KEY.to_string(),
            Value::from(challenge),
        );
        dict.insert(CLIENT_DATA_CROSS_ORIGIN_KEY.to_string(), Value::from(false));
        Value::Dict(dict).to_json()
    }

    /// `CreateHash()`: SHA-256 of `create_json()`. The hash comes from
    /// `primitives`, the cryptography of the caller.
    pub fn create_hash(&self, primitives: &dyn Primitives) -> [u8; SHA256_SIZE] {
        sha256(primitives, self.create_json().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;
    use crypto_s1::reference::ReferencePrimitives;

    const CHALLENGE_BASE64URL: &str = "my string";

    fn challenge() -> Base64UrlString {
        Base64UrlString(CHALLENGE_BASE64URL.as_bytes().to_vec())
    }

    fn origin_serialized() -> String {
        let origin = Origin::create(&Url::default(), &gurl(ORIGIN));
        String::from_utf8(origin.serialize()).unwrap_or_default()
    }

    #[test]
    fn create_fido_account_transfer_client_data_json() {
        let data = AccountTransferClientData::new(challenge());
        let json = data.create_json();
        let parsed = Value::from_json_with(&json, JsonOptions::CHROMIUM_EXTENSIONS);
        let Some(Value::Dict(dict)) = parsed else {
            panic!("the JSON is not a dictionary: {json}");
        };
        assert_eq!(
            dict.get(CLIENT_DATA_TYPE_KEY).and_then(Value::as_str),
            Some(CTAP_REQUEST_TYPE)
        );
        assert_eq!(
            dict.get(CLIENT_DATA_CHALLENGE_KEY).and_then(Value::as_str),
            Some(CHALLENGE_BASE64URL)
        );
        assert_eq!(
            dict.get(CLIENT_DATA_ORIGIN_KEY).and_then(Value::as_str),
            Some(origin_serialized().as_str())
        );
        assert_eq!(
            dict.get(CLIENT_DATA_CROSS_ORIGIN_KEY),
            Some(&Value::Bool(false))
        );
    }

    #[test]
    fn create_hash() {
        let primitives = ReferencePrimitives;
        let data = AccountTransferClientData::new(challenge());
        let expected = sha256(&primitives, data.create_json().as_bytes());
        assert_eq!(expected, data.create_hash(&primitives));
    }
}
