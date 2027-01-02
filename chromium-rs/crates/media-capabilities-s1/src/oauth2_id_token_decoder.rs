// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_id_token_decoder.h` and `.cc`.
//!
//! The functions decode the ID token from the OAuth2 token endpoint and read its
//! service flags and its subject (`sub`) Gaia ID. The signature is not checked:
//! the token comes straight from the token service. The `VLOG(1)` messages are
//! not ported.

use chromium_base::strings::{base64url_decode, Base64UrlDecodePolicy};
use chromium_base::value::{Dict, JsonOptions, Value};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// The name of the service flag that defines the account is Unicorn.
const CHILD_ACCOUNT_SERVICE_FLAG: &str = "uca";
/// The name of the service flag that defines the account is in advanced
/// protection program.
const ADVANCED_PROTECTION_ACCOUNT_SERVICE_FLAG: &str = "tia";
/// Keys in the ID token JSON payload.
const SERVICES_KEY: &str = "services";
const SUBJECT_KEY: &str = "sub";

/// Service flags extracted from ID token. The C++ `gaia::TokenServiceFlags`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TokenServiceFlags {
    pub is_child_account: bool,
    pub is_under_advanced_protection: bool,
}

/// Claims extracted from an OAuth2 JWT ID token. The C++ `gaia::IdTokenClaims`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct IdTokenClaims {
    pub service_flags: TokenServiceFlags,
    pub gaia_id: Option<GaiaId>,
}

/// Decodes the JWT ID token to its payload dictionary. Returns `None` if the
/// token is not in JWT format, the payload is not Base64Url, or the payload is
/// not a JSON dictionary.
fn decode_id_token(id_token: &[u8]) -> Option<Dict> {
    let pieces: Vec<&[u8]> = id_token.split(|&byte| byte == b'.').collect();
    // Only the payload is used. The header is ignored.
    let [_header, payload_piece, _signature] = pieces.as_slice() else {
        // Invalid id_token: not in JWT format.
        return None;
    };
    // Base64Url text is ASCII, so other bytes cannot decode.
    let payload_text = std::str::from_utf8(payload_piece).ok()?;
    let payload = base64url_decode(payload_text, Base64UrlDecodePolicy::IgnorePadding)?;
    // The JSON reader takes UTF-8 only.
    let text = std::str::from_utf8(&payload).ok()?;
    match Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// Reads the service flags of a decoded payload.
fn parse_service_flags_from_payload(decoded_payload: &Dict) -> TokenServiceFlags {
    let mut token_service_flags = TokenServiceFlags::default();
    // Missing service flags in the id_token.
    let Some(services) = decoded_payload.get(SERVICES_KEY).and_then(Value::as_list) else {
        return token_service_flags;
    };
    for flag_value in services {
        // Values that are not strings are skipped.
        let Some(flag) = flag_value.as_str() else {
            continue;
        };
        if flag == CHILD_ACCOUNT_SERVICE_FLAG {
            token_service_flags.is_child_account = true;
        } else if flag == ADVANCED_PROTECTION_ACCOUNT_SERVICE_FLAG {
            token_service_flags.is_under_advanced_protection = true;
        }
    }
    token_service_flags
}

/// `gaia::ParseServiceFlags()`.
pub fn parse_service_flags(id_token: &[u8]) -> TokenServiceFlags {
    parse_id_token_claims(id_token).service_flags
}

/// `gaia::ParseIdTokenClaims()`: the service flags and the non-empty `sub` of
/// the payload. Returns empty claims if the token does not decode.
pub fn parse_id_token_claims(id_token: &[u8]) -> IdTokenClaims {
    let mut claims = IdTokenClaims::default();
    let Some(decoded_payload) = decode_id_token(id_token) else {
        // Failed to decode the id_token.
        return claims;
    };
    claims.service_flags = parse_service_flags_from_payload(&decoded_payload);
    if let Some(sub) = decoded_payload
        .get(SUBJECT_KEY)
        .and_then(Value::as_str)
        .filter(|sub| !sub.is_empty())
    {
        claims.gaia_id = Some(GaiaId::new(sub.to_string()));
    }
    claims
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID_TOKEN_INVALID_JWT: &[u8] = b"dummy-header.\x2e\x2e\x2e.dummy-signature";
    const ID_TOKEN_INVALID_JSON: &[u8] = b"dummy-header.YWJj.dummy-signature";
    const ID_TOKEN_EMPTY_SERVICES: &[u8] = b"dummy-header.eyAic2VydmljZXMiOiBbXSB9.dummy-signature";
    const ID_TOKEN_EMPTY_SERVICES_HEADER_SIGNATURE: &[u8] = b".eyAic2VydmljZXMiOiBbXSB9.";
    const ID_TOKEN_MISSING_SERVICES: &[u8] = b"dummy-header.eyAiYWJjIjogIiJ9.dummy-signature";
    const ID_TOKEN_NOT_CHILD_ACCOUNT: &[u8] =
        b"dummy-header.eyAic2VydmljZXMiOiBbImFiYyJdIH0=.dummy-signature";
    const ID_TOKEN_CHILD_ACCOUNT: &[u8] =
        b"dummy-header.eyAic2VydmljZXMiOiBbInVjYSJdIH0=.dummy-signature";
    const ID_TOKEN_ADVANCED_PROTECTION_ACCOUNT: &[u8] =
        b"dummy-header.eyAic2VydmljZXMiOiBbInRpYSJdIH0=.dummy-signature";
    const ID_TOKEN_CHILD_AND_ADVANCED_PROTECTION_ACCOUNT: &[u8] =
        b"dummy-header.eyAic2VydmljZXMiOiBbInRpYSIsICJ1Y2EiXSB9.dummy-signature";

    fn make_jwt_with_payload(json_payload: &str) -> Vec<u8> {
        let encoded = chromium_base::strings::base64url_encode(json_payload.as_bytes(), false);
        format!("dummy-header.{encoded}.dummy-signature").into_bytes()
    }

    #[test]
    fn invalid() {
        assert!(!parse_service_flags(ID_TOKEN_INVALID_JWT).is_child_account);
        assert!(!parse_service_flags(ID_TOKEN_INVALID_JSON).is_child_account);
        assert!(!parse_service_flags(ID_TOKEN_MISSING_SERVICES).is_child_account);
    }

    #[test]
    fn not_child() {
        assert!(!parse_service_flags(ID_TOKEN_EMPTY_SERVICES).is_child_account);
        assert!(!parse_service_flags(ID_TOKEN_EMPTY_SERVICES_HEADER_SIGNATURE).is_child_account);
        assert!(!parse_service_flags(ID_TOKEN_NOT_CHILD_ACCOUNT).is_child_account);
    }

    #[test]
    fn child() {
        assert!(parse_service_flags(ID_TOKEN_CHILD_ACCOUNT).is_child_account);
    }

    #[test]
    fn not_advanced_protection() {
        assert!(!parse_service_flags(ID_TOKEN_EMPTY_SERVICES).is_under_advanced_protection);
        assert!(
            !parse_service_flags(ID_TOKEN_EMPTY_SERVICES_HEADER_SIGNATURE)
                .is_under_advanced_protection
        );
        assert!(!parse_service_flags(ID_TOKEN_CHILD_ACCOUNT).is_under_advanced_protection);
    }

    #[test]
    fn advanced_protection() {
        assert!(
            parse_service_flags(ID_TOKEN_ADVANCED_PROTECTION_ACCOUNT).is_under_advanced_protection
        );
        let service_flags = parse_service_flags(ID_TOKEN_CHILD_AND_ADVANCED_PROTECTION_ACCOUNT);
        assert!(service_flags.is_child_account);
        assert!(service_flags.is_under_advanced_protection);
    }

    #[test]
    fn parse_id_token_claims_valid() {
        let token = make_jwt_with_payload(r#"{"sub":"1234567890","services":["tia","uca"]}"#);
        let claims = parse_id_token_claims(&token);
        assert_eq!(claims.gaia_id, Some(GaiaId::new("1234567890".to_string())));
        assert!(claims.service_flags.is_child_account);
        assert!(claims.service_flags.is_under_advanced_protection);
    }

    #[test]
    fn parse_id_token_claims_missing_or_invalid() {
        assert!(parse_id_token_claims(ID_TOKEN_INVALID_JWT)
            .gaia_id
            .is_none());
        assert!(parse_id_token_claims(ID_TOKEN_INVALID_JSON)
            .gaia_id
            .is_none());
        assert!(
            parse_id_token_claims(&make_jwt_with_payload(r#"{"sub":""}"#))
                .gaia_id
                .is_none()
        );
        assert!(
            parse_id_token_claims(&make_jwt_with_payload(r#"{"sub":12345}"#))
                .gaia_id
                .is_none()
        );
    }

    #[test]
    fn parse_id_token_claims_partial_and_mixed_payloads() {
        {
            let claims = parse_id_token_claims(&make_jwt_with_payload(r#"{"services":["tia"]}"#));
            assert!(claims.gaia_id.is_none());
            assert!(!claims.service_flags.is_child_account);
            assert!(claims.service_flags.is_under_advanced_protection);
        }
        {
            let claims = parse_id_token_claims(&make_jwt_with_payload(r#"{"sub":"1234567890"}"#));
            assert_eq!(claims.gaia_id, Some(GaiaId::new("1234567890".to_string())));
            assert!(!claims.service_flags.is_child_account);
            assert!(!claims.service_flags.is_under_advanced_protection);
        }
        {
            let claims = parse_id_token_claims(&make_jwt_with_payload(
                r#"{"sub":"1234567890","services":[123,"tia"]}"#,
            ));
            assert_eq!(claims.gaia_id, Some(GaiaId::new("1234567890".to_string())));
            assert!(!claims.service_flags.is_child_account);
            assert!(claims.service_flags.is_under_advanced_protection);
        }
    }
}
