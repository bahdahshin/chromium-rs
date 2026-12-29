// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/instance_identity_token.{h,cc}`: a decoded JWT that
//! the Compute Engine metadata server returns.
//!
//! `base::DictValue` is `chromium_base::value::Dict`. `operator<<` prints
//! `DebugString()` in C++, which is not ported; here it is the compact JSON of
//! [`chromium_base::value::Value::to_json`], with the same contents.

use std::fmt::{self, Display};

use chromium_base::strings::base64_decode_forgiving;
use chromium_base::value::{Dict, JsonOptions, Value};

/// `InstanceIdentityToken`: the header and the payload of a JWT. The signature
/// is checked for its presence only, and is not kept.
#[derive(Clone, Debug, PartialEq)]
pub struct InstanceIdentityToken {
    header: Dict,
    payload: Dict,
}

/// `JSONReader::ReadDict` with `JSON_PARSE_CHROMIUM_EXTENSIONS`. Returns `None`
/// if the text is not a JSON dictionary.
fn read_dict(text: &[u8]) -> Option<Dict> {
    let text = std::str::from_utf8(text).ok()?;
    Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)?
        .as_dict()
        .cloned()
}

/// `base::Base64Decode` with `Base64DecodePolicy::kForgiving`, on bytes.
fn decode_forgiving(part: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(part).ok()?;
    base64_decode_forgiving(text)
}

impl InstanceIdentityToken {
    /// `InstanceIdentityToken::Create`: returns a new instance if `jwt` is
    /// well-formed, otherwise `None`. The token could be expired, and this
    /// still succeeds as long as all of the required fields are present.
    pub fn create(jwt: &[u8]) -> Option<Self> {
        // ID Tokens are comprised of three parts separated by periods:
        //   1) Base64 encoded JSON header
        //   2) Base64 encoded JSON payload
        //   3) Signature bytes
        // `SPLIT_WANT_NONEMPTY` drops the empty parts.
        let parts: Vec<&[u8]> = jwt
            .split(|&byte| byte == b'.')
            .filter(|part| !part.is_empty())
            .collect();
        // Return early if the token is malformed or missing the signature.
        let (encoded_header, encoded_payload) = match parts.as_slice() {
            [header, payload, _signature] => (*header, *payload),
            _ => return None,
        };

        // Parse and validate the header.
        let decoded_header = decode_forgiving(encoded_header)?;
        let header = read_dict(&decoded_header)?;
        if !header.contains_key("kid") || !header.contains_key("alg") || !header.contains_key("typ")
        {
            return None;
        }

        // Parse and validate the payload.
        let decoded_payload = decode_forgiving(encoded_payload)?;
        let payload = read_dict(&decoded_payload)?;
        for key in ["iss", "aud", "iat", "exp", "azp", "google"] {
            if !payload.contains_key(key) {
                return None;
            }
        }
        let compute_engine = payload
            .get("google")
            .and_then(Value::as_dict)
            .and_then(|google| google.get("compute_engine"))
            .and_then(Value::as_dict)?;
        for key in [
            "instance_id",
            "instance_name",
            "project_id",
            "project_number",
            "zone",
        ] {
            if !compute_engine.contains_key(key) {
                return None;
            }
        }

        Some(Self { header, payload })
    }

    /// The decoded header of the token.
    pub fn header(&self) -> &Dict {
        &self.header
    }

    /// The decoded payload of the token.
    pub fn payload(&self) -> &Dict {
        &self.payload
    }
}

impl Display for InstanceIdentityToken {
    /// `operator<<`: writes the header, then the payload.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", Value::Dict(self.header.clone()).to_json())?;
        write!(f, "{}", Value::Dict(self.payload.clone()).to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = r#"{"alg":"RS256","kid":"key","typ":"JWT"}"#;
    const PAYLOAD: &str = r#"{"iss":"https://accounts.google.com","aud":"a","iat":1,"exp":2,"azp":"z","google":{"compute_engine":{"instance_id":"1","instance_name":"n","project_id":"p","project_number":"2","zone":"us"}}}"#;

    fn encode(text: &str) -> String {
        chromium_base::strings::base64_encode(text.as_bytes())
    }

    fn token(header: &str, payload: &str) -> String {
        format!("{}.{}.sig", encode(header), encode(payload))
    }

    #[test]
    fn create_accepts_well_formed_token() {
        let jwt = token(HEADER, PAYLOAD);
        let parsed = InstanceIdentityToken::create(jwt.as_bytes());
        let parsed = parsed.expect("well-formed token");
        assert_eq!(
            parsed.header().get("alg").and_then(Value::as_str),
            Some("RS256")
        );
        assert_eq!(
            parsed.payload().get("aud").and_then(Value::as_str),
            Some("a")
        );
    }

    #[test]
    fn create_rejects_wrong_number_of_parts() {
        assert!(InstanceIdentityToken::create(b"a.b").is_none());
        assert!(InstanceIdentityToken::create(b"a.b.c.d").is_none());
        assert!(InstanceIdentityToken::create(b"").is_none());
    }

    #[test]
    fn create_skips_empty_parts() {
        // Empty parts are dropped, so these two parts make an invalid token.
        let jwt = format!("..{}.{}", encode(HEADER), encode(PAYLOAD));
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
        let jwt = format!("{}..{}", encode(HEADER), encode(PAYLOAD));
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
    }

    #[test]
    fn create_rejects_header_without_required_keys() {
        let header = r#"{"alg":"RS256","typ":"JWT"}"#;
        let jwt = token(header, PAYLOAD);
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
    }

    #[test]
    fn create_rejects_non_dictionary_header() {
        let jwt = token("[1,2]", PAYLOAD);
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
    }

    #[test]
    fn create_rejects_payload_without_compute_engine() {
        let payload = r#"{"iss":"i","aud":"a","iat":1,"exp":2,"azp":"z","google":{}}"#;
        let jwt = token(HEADER, payload);
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
    }

    #[test]
    fn create_rejects_compute_engine_without_zone() {
        let payload = r#"{"iss":"i","aud":"a","iat":1,"exp":2,"azp":"z","google":{"compute_engine":{"instance_id":"1","instance_name":"n","project_id":"p","project_number":"2"}}}"#;
        let jwt = token(HEADER, payload);
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
    }

    #[test]
    fn create_rejects_invalid_base64() {
        let jwt = format!("!!!.{}.sig", encode(PAYLOAD));
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
    }

    #[test]
    fn create_rejects_invalid_json() {
        let jwt = token("{not json", PAYLOAD);
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_none());
    }

    #[test]
    fn create_accepts_json_extensions() {
        // Comments are accepted by `JSON_PARSE_CHROMIUM_EXTENSIONS`.
        let header = "{ /* comment */ \"alg\":\"RS256\",\"kid\":\"k\",\"typ\":\"JWT\"}";
        let jwt = token(header, PAYLOAD);
        assert!(InstanceIdentityToken::create(jwt.as_bytes()).is_some());
    }

    #[test]
    fn display_writes_header_then_payload() {
        let jwt = token(HEADER, PAYLOAD);
        let parsed = InstanceIdentityToken::create(jwt.as_bytes());
        let text = parsed.map(|token| token.to_string()).unwrap_or_default();
        assert!(text.starts_with(r#"{"alg":"RS256""#));
        assert!(text.contains(r#"{"aud":"a""#));
    }
}
