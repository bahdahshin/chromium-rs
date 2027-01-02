// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/client_data_json.{h,cc}`: the
//! `CollectedClientData` JSON of WebAuthn requests.
//!
//! The C++ code draws the optional extra key from `base::RandDouble()`.
//! [`build_client_data_json`] draws it from a [`SystemRandom`], and
//! [`build_client_data_json_with_random`] takes the source as a parameter.

use chromium_base::strings::base64url_encode;
use chromium_base::token::{Random, SystemRandom};
use url_s3::origin::Origin;

/// `webauthn::ClientDataRequestType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientDataRequestType {
    WebAuthnCreate,
    WebAuthnGet,
    PaymentGet,
}

/// `webauthn::ClientDataJsonParams`: the parameters of
/// [`build_client_data_json`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientDataJsonParams {
    pub r#type: ClientDataRequestType,
    pub origin: Origin,
    pub top_origin: Origin,
    pub challenge: Option<Vec<u8>>,
    pub is_cross_origin_iframe: bool,
}

impl ClientDataJsonParams {
    /// The C++ constructor. `is_cross_origin_iframe` is `false` by default.
    pub fn new(
        r#type: ClientDataRequestType,
        origin: Origin,
        top_origin: Origin,
        challenge: Option<Vec<u8>>,
        is_cross_origin_iframe: bool,
    ) -> Self {
        Self {
            r#type,
            origin,
            top_origin,
            challenge,
            is_cross_origin_iframe,
        }
    }
}

/// `webauthn::ToJSONString`: encodes `input` as a JSON string, with the
/// escaping rules of <https://github.com/w3c/webauthn/pull/1375>. Only `"`,
/// `\` and the control characters below 0x20 are escaped. Other characters
/// are copied as they are.
///
/// # Panics
///
/// Panics if `input` is not valid UTF-8. The C++ code CHECKs this.
pub fn to_json_string(input: &[u8]) -> Vec<u8> {
    let text = match std::str::from_utf8(input) {
        Ok(text) => text,
        Err(_) => panic!("ToJSONString: input is not valid UTF-8"),
    };
    let mut ret = Vec::with_capacity(input.len() + 2);
    ret.push(b'"');
    for codepoint in text.chars() {
        match codepoint {
            '"' => ret.extend_from_slice(b"\\\""),
            '\\' => ret.extend_from_slice(b"\\\\"),
            c if (c as u32) < 0x20 => {
                ret.extend_from_slice(b"\\u00");
                let byte = c as u8;
                ret.push(hex_digit(byte >> 4));
                ret.push(hex_digit(byte & 0x0f));
            }
            c => {
                let mut buffer = [0u8; 4];
                ret.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
            }
        }
    }
    ret.push(b'"');
    ret
}

/// Lowercase hexadecimal digit of a value below 16, as `AppendHexEncodedByte`
/// writes it with `use_upper_case` false.
fn hex_digit(value: u8) -> u8 {
    match value {
        0..=9 => b'0' + value,
        _ => b'a' + (value - 10),
    }
}

/// `webauthn::BuildClientDataJson`, with the extra key drawn from a
/// [`SystemRandom`]. See [`build_client_data_json_with_random`].
///
/// # Panics
///
/// Panics if `params.challenge` is `None`. The C++ code CHECKs this.
pub fn build_client_data_json(
    params: ClientDataJsonParams,
    payment_json: Option<&[u8]>,
) -> Vec<u8> {
    build_client_data_json_with_random(params, payment_json, &SystemRandom)
}

/// `webauthn::BuildClientDataJson`: builds the `CollectedClientData`
/// dictionary, serializes it to JSON and returns the bytes. The optional
/// payments JSON section is appended to the output as it is. With a chance of
/// 0.2, `random` decides an extra key that is added so that relying parties do
/// not compare the JSON against a template.
///
/// # Panics
///
/// Panics if `params.challenge` is `None`. The C++ code CHECKs this.
pub fn build_client_data_json_with_random(
    params: ClientDataJsonParams,
    payment_json: Option<&[u8]>,
    random: &dyn Random,
) -> Vec<u8> {
    let challenge = match params.challenge.as_deref() {
        Some(challenge) => challenge,
        None => panic!("BuildClientDataJson: the challenge is not set"),
    };
    let mut ret: Vec<u8> = Vec::with_capacity(128);
    match params.r#type {
        ClientDataRequestType::WebAuthnCreate => {
            ret.extend_from_slice(br#"{"type":"webauthn.create""#);
        }
        ClientDataRequestType::WebAuthnGet => {
            ret.extend_from_slice(br#"{"type":"webauthn.get""#);
        }
        ClientDataRequestType::PaymentGet => {
            ret.extend_from_slice(br#"{"type":"payment.get""#);
        }
    }
    ret.extend_from_slice(br#","challenge":"#);
    let encoded_challenge = base64url_encode(challenge, false);
    ret.extend_from_slice(&to_json_string(encoded_challenge.as_bytes()));
    ret.extend_from_slice(br#","origin":"#);
    ret.extend_from_slice(&to_json_string(&params.origin.serialize()));
    if params.is_cross_origin_iframe {
        ret.extend_from_slice(br#","crossOrigin":true"#);
        ret.extend_from_slice(br#","topOrigin":"#);
        ret.extend_from_slice(&to_json_string(&params.top_origin.serialize()));
    } else {
        ret.extend_from_slice(br#","crossOrigin":false"#);
    }
    if let Some(payment_json) = payment_json {
        ret.extend_from_slice(payment_json);
    }
    if random.double() < 0.2 {
        // An extra key is sometimes added to ensure that RPs do not make
        // unreasonably specific assumptions about the clientData JSON. This is
        // done in the fashion of
        // https://tools.ietf.org/html/draft-ietf-tls-grease
        ret.extend_from_slice(br#","other_keys_can_be_added_here":""#);
        ret.extend_from_slice(
            b"do not compare clientDataJSON against a template. See \
              https://goo.gl/yabPex\"",
        );
    }
    ret.push(b'}');
    ret
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use std::cell::Cell;

    /// Returns the same 64-bit number each time: 0 gives a [`Random::double`]
    /// of 0, and `u64::MAX` gives one just below 1.
    struct FixedRandom(u64);

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            self.0
        }
    }

    fn origin(scheme: &str, host: &str, port: u16) -> Origin {
        Origin::create_from_normalized_tuple(
            scheme.as_bytes().to_vec(),
            host.as_bytes().to_vec(),
            port,
        )
    }

    #[test]
    fn to_json_string_escapes_quote_and_backslash() {
        assert_eq!(b"\"\\\"\\\\\"".to_vec(), to_json_string(br#""\"#));
        assert_eq!(b"\"a\\\"b\"".to_vec(), to_json_string(b"a\"b"));
    }

    #[test]
    fn to_json_string_escapes_control_characters() {
        assert_eq!(b"\"\\u0000\"".to_vec(), to_json_string(b"\x00"));
        assert_eq!(b"\"\\u001f\"".to_vec(), to_json_string(b"\x1f"));
        assert_eq!(b"\"\\u000a\\u0009\"".to_vec(), to_json_string(b"\n\t"));
        assert_eq!(b"\" \"".to_vec(), to_json_string(b" "));
        assert_eq!(b"\"\x7f\"".to_vec(), to_json_string(b"\x7f"));
    }

    #[test]
    fn to_json_string_keeps_multibyte_characters() {
        let input = "h\u{e9}llo \u{20ac} \u{1f600}";
        let expected = format!("\"{input}\"");
        assert_eq!(expected.as_bytes(), to_json_string(input.as_bytes()));
        // U+FFFE is a noncharacter, which is valid UTF-8 for the C++ check.
        assert_eq!(
            "\"\u{fffe}\"".as_bytes(),
            to_json_string("\u{fffe}".as_bytes())
        );
    }

    #[test]
    fn to_json_string_empty() {
        assert_eq!(b"\"\"".to_vec(), to_json_string(b""));
    }

    #[test]
    #[should_panic]
    fn to_json_string_rejects_invalid_utf8() {
        let _ = to_json_string(b"\xff");
    }

    #[test]
    fn build_create_with_cross_origin_iframe() {
        let params = ClientDataJsonParams::new(
            ClientDataRequestType::WebAuthnCreate,
            origin("https", "example.com", 443),
            origin("https", "top.example", 443),
            Some(vec![0x01, 0x02, 0x03]),
            true,
        );
        // Base64url of 01 02 03 without padding is "AQID".
        let expected = concat!(
            r#"{"type":"webauthn.create""#,
            r#","challenge":"AQID""#,
            r#","origin":"https://example.com""#,
            r#","crossOrigin":true"#,
            r#","topOrigin":"https://top.example""#,
            "}"
        );
        let json = build_client_data_json_with_random(params, None, &FixedRandom(u64::MAX));
        assert_eq!(expected.as_bytes(), json.as_slice());
    }

    #[test]
    fn build_get_same_origin_with_payment_json() {
        let params = ClientDataJsonParams::new(
            ClientDataRequestType::WebAuthnGet,
            origin("https", "example.com", 8443),
            origin("https", "example.com", 8443),
            Some(b"\xff\xfe".to_vec()),
            false,
        );
        let payment = br#","payment":{"total":1}"#;
        let json =
            build_client_data_json_with_random(params, Some(payment), &FixedRandom(u64::MAX));
        let expected = concat!(
            r#"{"type":"webauthn.get""#,
            r#","challenge":"__4""#,
            r#","origin":"https://example.com:8443""#,
            r#","crossOrigin":false"#,
            r#","payment":{"total":1}"#,
            "}"
        );
        assert_eq!(expected.as_bytes(), json.as_slice());
    }

    #[test]
    fn build_payment_get_type() {
        let params = ClientDataJsonParams::new(
            ClientDataRequestType::PaymentGet,
            origin("https", "pay.example", 443),
            origin("https", "pay.example", 443),
            Some(Vec::new()),
            false,
        );
        let json = build_client_data_json_with_random(params, None, &FixedRandom(u64::MAX));
        let expected = concat!(
            r#"{"type":"payment.get""#,
            r#","challenge":"""#,
            r#","origin":"https://pay.example""#,
            r#","crossOrigin":false"#,
            "}"
        );
        assert_eq!(expected.as_bytes(), json.as_slice());
    }

    #[test]
    fn build_adds_extra_key_when_random_is_below_point_two() {
        let params = ClientDataJsonParams::new(
            ClientDataRequestType::WebAuthnCreate,
            origin("https", "example.com", 443),
            origin("https", "example.com", 443),
            Some(vec![0x00]),
            false,
        );
        let json = build_client_data_json_with_random(params, None, &FixedRandom(0));
        let expected = concat!(
            r#"{"type":"webauthn.create""#,
            r#","challenge":"AA""#,
            r#","origin":"https://example.com""#,
            r#","crossOrigin":false"#,
            r#","other_keys_can_be_added_here":"do not compare clientDataJSON against a template. See https://goo.gl/yabPex""#,
            "}"
        );
        assert_eq!(expected.as_bytes(), json.as_slice());
    }

    #[test]
    fn build_uses_the_random_source_for_the_extra_key() {
        let mut seen = Vec::new();
        let random = TestRandom(Cell::new(7));
        for _ in 0..50 {
            let params = ClientDataJsonParams::new(
                ClientDataRequestType::WebAuthnGet,
                origin("https", "example.com", 443),
                origin("https", "example.com", 443),
                Some(vec![1]),
                false,
            );
            let json = build_client_data_json_with_random(params, None, &random);
            seen.push(json.windows(8).any(|w| w == b"other_ke"));
        }
        assert!(seen.iter().any(|&extra| extra));
        assert!(seen.iter().any(|&extra| !extra));
    }

    #[test]
    #[should_panic]
    fn build_panics_without_challenge() {
        let params = ClientDataJsonParams::new(
            ClientDataRequestType::WebAuthnGet,
            origin("https", "example.com", 443),
            origin("https", "example.com", 443),
            None,
            false,
        );
        let _ = build_client_data_json_with_random(params, None, &FixedRandom(u64::MAX));
    }
}
