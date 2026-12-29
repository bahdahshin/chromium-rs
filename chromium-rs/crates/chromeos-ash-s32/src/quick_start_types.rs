// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/quick_start/types.{h,cc}`.
//!
//! The base64 strings hold bytes, as the C++ `std::string` does: a value that is
//! not valid UTF-8 is never valid base64, so it transcodes to `None`.

use chromium_base::strings::{base64_decode, base64url_encode};

/// `quick_start::Base64String`: standard base64 text, as bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Base64String(pub Vec<u8>);

/// `quick_start::Base64UrlString`: URL-safe base64 text without padding, as
/// bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Base64UrlString(pub Vec<u8>);

/// `quick_start::PEMCertChain`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PemCertChain(pub String);

/// `quick_start::PinString`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinString(pub String);

/// `quick_start::EmailString`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmailString(pub String);

/// `Base64UrlEncode(const std::vector<uint8_t>&)`: URL-safe base64 without
/// padding.
pub fn base64_url_encode(data: &[u8]) -> Base64UrlString {
    Base64UrlString(base64url_encode(data, false).into_bytes())
}

/// `Base64UrlEncode(const std::string&)`. The bytes are encoded as they are, as
/// in C++.
pub fn base64_url_encode_str(data: &[u8]) -> Base64UrlString {
    base64_url_encode(data)
}

/// `Base64UrlTranscode`: decodes standard base64 and encodes the bytes as URL-safe
/// base64. `None` if the input is not valid base64.
pub fn base64_url_transcode(data: &Base64String) -> Option<Base64UrlString> {
    let text = std::str::from_utf8(&data.0).ok()?;
    let decoded_bytes = base64_decode(text)?;
    Some(base64_url_encode(&decoded_bytes))
}

#[cfg(test)]
mod tests {
    use chromium_base::strings::{base64url_decode, Base64UrlDecodePolicy};

    use super::*;

    const INVALID_BASE64_STRING: &[u8] = b"$$$";
    const BASE64_STRING_WITH_SLASH: &[u8] = b"abc/";
    const BASE64_STRING_WITH_PLUS: &[u8] = b"abc+";
    const BASE64_STRING_WITH_PADDING: &[u8] = b"aQ==";

    fn transcode(input: &[u8]) -> Option<Base64UrlString> {
        base64_url_transcode(&Base64String(input.to_vec()))
    }

    #[test]
    fn base64_url_transcode_returns_an_empty_optional_for_invalid_input() {
        assert_eq!(transcode(INVALID_BASE64_STRING), None);
    }

    #[test]
    fn base64_url_transcode_returns_an_empty_optional_for_non_utf8_input() {
        assert_eq!(transcode(&[0xff, 0xfe, b'=', b'=']), None);
    }

    #[test]
    fn base64_url_transcode_substitutes_slash() {
        let result = transcode(BASE64_STRING_WITH_SLASH).expect("valid base64");
        assert!(!result.0.contains(&b'/'));
    }

    #[test]
    fn base64_url_transcode_substitutes_plus() {
        let result = transcode(BASE64_STRING_WITH_PLUS).expect("valid base64");
        assert!(!result.0.contains(&b'+'));
    }

    #[test]
    fn base64_url_transcode_omits_padding() {
        let result = transcode(BASE64_STRING_WITH_PADDING).expect("valid base64");
        assert!(!result.0.contains(&b'='));
    }

    #[test]
    fn base64_url_transcode_works_with_padded_input() {
        let b64url_result = transcode(BASE64_STRING_WITH_PADDING).expect("valid base64");
        let b64url_text = std::str::from_utf8(&b64url_result.0).expect("ASCII output");
        // The underlying decoded data must be the same.
        assert_eq!(
            base64url_decode(b64url_text, Base64UrlDecodePolicy::DisallowPadding),
            base64_decode("aQ==")
        );
    }
}
