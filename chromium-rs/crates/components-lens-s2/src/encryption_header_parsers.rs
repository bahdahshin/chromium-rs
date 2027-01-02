// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/crypto/encryption_header_parsers.{h,cc}`.
//!
//! The header values are raw bytes, so the parsed keyid, salt, aesgcm128 and
//! dh values are `Vec<u8>`.

use chromium_base::strings::{base64url_decode, string_to_int, Base64UrlDecodePolicy};
use http_util::{NameValuePairsIterator, Quotes, Values, ValuesIterator};

/// The record size used when the header has no `rs` parameter.
const DEFAULT_RECORD_SIZE_BYTES: u64 = 4096;

/// Returns the bytes of the current value of `iterator` within `header`.
fn current_value<'a>(header: &'a [u8], iterator: &ValuesIterator<'a>) -> &'a [u8] {
    header
        .get(iterator.value_begin()..iterator.value_end())
        .unwrap_or(&[])
}

/// `ValueToDecodedString`: decodes a URL-safe base64 value without padding.
fn value_to_decoded_string(value: &[u8]) -> Option<Vec<u8>> {
    if value.is_empty() {
        return None;
    }
    let text = std::str::from_utf8(value).ok()?;
    base64url_decode(text, Base64UrlDecodePolicy::IgnorePadding)
}

/// `RecordSizeToInt`: a positive decimal integer greater than one, without a
/// leading plus.
fn record_size_to_int(value: &[u8]) -> Option<u64> {
    if value.is_empty() {
        return None;
    }
    // Reject a leading plus, as the fact that the value must be positive is
    // dictated by the specification.
    if value.first() == Some(&b'+') {
        return None;
    }
    let text = std::str::from_utf8(value).ok()?;
    let candidate_rs: u64 = string_to_int(text)?;
    // The record size MUST be greater than one byte.
    if candidate_rs <= 1 {
        return None;
    }
    Some(candidate_rs)
}

/// `gcm::EncryptionHeaderIterator`: iterates over the values of an
/// `Encryption` header.
#[derive(Debug)]
pub struct EncryptionHeaderIterator<'a> {
    header: &'a [u8],
    iterator: ValuesIterator<'a>,
    keyid: Vec<u8>,
    salt: Vec<u8>,
    rs: u64,
}

impl<'a> EncryptionHeaderIterator<'a> {
    /// Creates an iterator over the comma-separated values of `header`.
    pub fn new(header: &'a [u8]) -> Self {
        EncryptionHeaderIterator {
            header,
            iterator: ValuesIterator::new(header, b',', true),
            keyid: Vec::new(),
            salt: Vec::new(),
            rs: DEFAULT_RECORD_SIZE_BYTES,
        }
    }

    /// Advances the iterator to the next header value, if any. Returns true if
    /// there is a next value. Use [`Self::keyid`], [`Self::salt`] and
    /// [`Self::rs`] to access the key-value pairs included in the header value.
    pub fn get_next(&mut self) -> bool {
        self.keyid.clear();
        self.salt.clear();
        self.rs = DEFAULT_RECORD_SIZE_BYTES;

        if self.iterator.next().is_none() {
            return false;
        }

        let value = current_value(self.header, &self.iterator);
        let mut name_value_pairs =
            NameValuePairsIterator::with_options(value, b';', Values::Required, Quotes::NotStrict);

        let mut found_keyid = false;
        let mut found_salt = false;
        let mut found_rs = false;

        while name_value_pairs.get_next() {
            let name = name_value_pairs.name();
            let value = name_value_pairs.value();

            if name.eq_ignore_ascii_case(b"keyid") {
                if found_keyid {
                    return false;
                }
                self.keyid = value.to_vec();
                found_keyid = true;
            } else if name.eq_ignore_ascii_case(b"salt") {
                if found_salt {
                    return false;
                }
                match value_to_decoded_string(value) {
                    Some(salt) => self.salt = salt,
                    None => return false,
                }
                found_salt = true;
            } else if name.eq_ignore_ascii_case(b"rs") {
                if found_rs {
                    return false;
                }
                match record_size_to_int(value) {
                    Some(rs) => self.rs = rs,
                    None => return false,
                }
                found_rs = true;
            }
            // Unknown directives are ignored for forward compatibility.
        }

        name_value_pairs.valid()
    }

    /// The `keyid` parameter of the current value.
    pub fn keyid(&self) -> &[u8] {
        &self.keyid
    }

    /// The decoded `salt` parameter of the current value.
    pub fn salt(&self) -> &[u8] {
        &self.salt
    }

    /// The `rs` parameter of the current value.
    pub fn rs(&self) -> u64 {
        self.rs
    }
}

/// `gcm::CryptoKeyHeaderIterator`: iterates over the values of a `Crypto-Key`
/// header.
#[derive(Debug)]
pub struct CryptoKeyHeaderIterator<'a> {
    header: &'a [u8],
    iterator: ValuesIterator<'a>,
    keyid: Vec<u8>,
    aesgcm128: Vec<u8>,
    dh: Vec<u8>,
}

impl<'a> CryptoKeyHeaderIterator<'a> {
    /// Creates an iterator over the comma-separated values of `header`.
    pub fn new(header: &'a [u8]) -> Self {
        CryptoKeyHeaderIterator {
            header,
            iterator: ValuesIterator::new(header, b',', true),
            keyid: Vec::new(),
            aesgcm128: Vec::new(),
            dh: Vec::new(),
        }
    }

    /// Advances the iterator to the next header value, if any. Returns true if
    /// there is a next value. Use [`Self::keyid`], [`Self::aesgcm128`] and
    /// [`Self::dh`] to access the key-value pairs included in the header value.
    pub fn get_next(&mut self) -> bool {
        self.keyid.clear();
        self.aesgcm128.clear();
        self.dh.clear();

        if self.iterator.next().is_none() {
            return false;
        }

        let value = current_value(self.header, &self.iterator);
        let mut name_value_pairs =
            NameValuePairsIterator::with_options(value, b';', Values::Required, Quotes::NotStrict);

        let mut found_keyid = false;
        let mut found_aesgcm128 = false;
        let mut found_dh = false;

        while name_value_pairs.get_next() {
            let name = name_value_pairs.name();
            let value = name_value_pairs.value();

            if name.eq_ignore_ascii_case(b"keyid") {
                if found_keyid {
                    return false;
                }
                self.keyid = value.to_vec();
                found_keyid = true;
            } else if name.eq_ignore_ascii_case(b"aesgcm128") {
                if found_aesgcm128 {
                    return false;
                }
                match value_to_decoded_string(value) {
                    Some(decoded) => self.aesgcm128 = decoded,
                    None => return false,
                }
                found_aesgcm128 = true;
            } else if name.eq_ignore_ascii_case(b"dh") {
                if found_dh {
                    return false;
                }
                match value_to_decoded_string(value) {
                    Some(decoded) => self.dh = decoded,
                    None => return false,
                }
                found_dh = true;
            }
            // Unknown directives are ignored for forward compatibility.
        }

        name_value_pairs.valid()
    }

    /// The `keyid` parameter of the current value.
    pub fn keyid(&self) -> &[u8] {
        &self.keyid
    }

    /// The decoded `aesgcm128` parameter of the current value.
    pub fn aesgcm128(&self) -> &[u8] {
        &self.aesgcm128
    }

    /// The decoded `dh` parameter of the current value.
    pub fn dh(&self) -> &[u8] {
        &self.dh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_RECORD_SIZE: u64 = 4096;

    fn collect_encryption(header: &[u8]) -> Vec<(Vec<u8>, Vec<u8>, u64)> {
        let mut iterator = EncryptionHeaderIterator::new(header);
        let mut out = Vec::new();
        while iterator.get_next() {
            out.push((
                iterator.keyid().to_vec(),
                iterator.salt().to_vec(),
                iterator.rs(),
            ));
        }
        out
    }

    #[test]
    fn parse_valid_encryption_headers() {
        // (header, keyid, salt, rs)
        let cases: [(&str, &str, &str, u64); 10] = [
            (
                "keyid=foo;salt=c2l4dGVlbmNvb2xieXRlcw;rs=1024",
                "foo",
                "sixteencoolbytes",
                1024,
            ),
            (
                "keyid=foo; salt=c2l4dGVlbmNvb2xieXRlcw; rs=1024",
                "foo",
                "sixteencoolbytes",
                1024,
            ),
            (
                "KEYID=foo;SALT=c2l4dGVlbmNvb2xieXRlcw;RS=1024",
                "foo",
                "sixteencoolbytes",
                1024,
            ),
            (
                " keyid = foo ; salt = c2l4dGVlbmNvb2xieXRlcw ; rs = 1024 ",
                "foo",
                "sixteencoolbytes",
                1024,
            ),
            ("keyid=foo", "foo", "", DEFAULT_RECORD_SIZE),
            ("keyid=foo;", "foo", "", DEFAULT_RECORD_SIZE),
            ("keyid=\"foo\"", "foo", "", DEFAULT_RECORD_SIZE),
            (
                "salt=c2l4dGVlbmNvb2xieXRlcw",
                "",
                "sixteencoolbytes",
                DEFAULT_RECORD_SIZE,
            ),
            ("rs=2048", "", "", 2048),
            ("keyid=foo;someothervalue=1;rs=42", "foo", "", 42),
        ];

        for (header, keyid, salt, rs) in cases {
            let values = collect_encryption(header.as_bytes());
            assert_eq!(
                values,
                vec![(keyid.as_bytes().to_vec(), salt.as_bytes().to_vec(), rs)],
                "header: {header}"
            );
        }
    }

    #[test]
    fn parse_valid_multi_value_encryption_headers() {
        type Expected = [(&'static str, &'static str, u64); 2];
        let cases: [(&str, Expected); 4] = [
            (
                "keyid=foo;salt=c2l4dGVlbmNvb2xieXRlcw;rs=1024,keyid=foo;salt=c2l4dGVlbm\
                 Nvb2xieXRlcw;rs=1024",
                [
                    ("foo", "sixteencoolbytes", 1024),
                    ("foo", "sixteencoolbytes", 1024),
                ],
            ),
            (
                "keyid=foo,salt=c2l4dGVlbmNvb2xieXRlcw;rs=1024",
                [
                    ("foo", "", DEFAULT_RECORD_SIZE),
                    ("", "sixteencoolbytes", 1024),
                ],
            ),
            (
                "keyid=foo,keyid=bar;salt=c2l4dGVlbmNvb2xieXRlcw;rs=1024",
                [
                    ("foo", "", DEFAULT_RECORD_SIZE),
                    ("bar", "sixteencoolbytes", 1024),
                ],
            ),
            (
                "keyid=\"foo,keyid=bar\",salt=c2l4dGVlbmNvb2xieXRlcw",
                [
                    ("foo,keyid=bar", "", DEFAULT_RECORD_SIZE),
                    ("", "sixteencoolbytes", DEFAULT_RECORD_SIZE),
                ],
            ),
        ];

        for (header, expected) in cases {
            let values = collect_encryption(header.as_bytes());
            let expected: Vec<(Vec<u8>, Vec<u8>, u64)> = expected
                .iter()
                .map(|(k, s, r)| (k.as_bytes().to_vec(), s.as_bytes().to_vec(), *r))
                .collect();
            assert_eq!(values, expected, "header: {header}");
        }
    }

    #[test]
    fn parse_invalid_encryption_headers() {
        let failures: [&str; 24] = [
            // Values in the name-value pairs are not optional.
            "keyid",
            "keyid=",
            "keyid=foo;keyid",
            "salt",
            "salt=",
            "rs",
            "rs=",
            // Supplying the same name multiple times in the same value is invalid.
            "keyid=foo;keyid=bar",
            "keyid=foo;bar=baz;keyid=qux",
            // The salt must be a URL-safe base64 decodable string.
            "salt=YmV/2ZXJ-sMDA",
            "salt=dHdlbHZlY29vbGJ5dGVz=====",
            "salt=c2l4dGVlbmNvb2xieXRlcw;salt=123$xyz",
            "salt=123$xyz",
            // The record size must be a positive decimal integer greater than one
            // that does not start with a plus.
            "rs=0",
            "rs=0x13",
            "rs=1",
            "rs=-1",
            "rs=+5",
            "rs=99999999999999999999999999999999",
            "rs=foobar",
            "keyid=foo;salt=c2l4dGVlbmNvb2xieXRlcw;salt=c2l4dGVlbmNvb2xieXRlcw",
            "keyid=foo;rs=5;rs=6",
            "",
            "rs=1024;rs=",
        ];
        for header in failures {
            let mut iterator = EncryptionHeaderIterator::new(header.as_bytes());
            assert!(!iterator.get_next(), "header: {header}");
        }

        let second_iter_failures: [&str; 3] = [
            // Valid first field, missing value in the second field.
            "keyid=foo,novaluekey",
            // Valid first field, undecodable salt in the second field.
            "salt=c2l4dGVlbmNvb2xieXRlcw,salt=123$xyz",
            // Valid first field, invalid record size in the second field.
            "rs=2,rs=0",
        ];
        for header in second_iter_failures {
            let mut iterator = EncryptionHeaderIterator::new(header.as_bytes());
            assert!(iterator.get_next(), "header: {header}");
            assert!(!iterator.get_next(), "header: {header}");
        }
    }

    #[test]
    fn parse_valid_crypto_key_headers() {
        // (header, keyid, aesgcm128, dh)
        let cases: [(&str, &str, &str, &str); 9] = [
            (
                "keyid=foo;aesgcm128=c2l4dGVlbmNvb2xieXRlcw;dh=dHdlbHZlY29vbGJ5dGVz",
                "foo",
                "sixteencoolbytes",
                "twelvecoolbytes",
            ),
            (
                "keyid=foo; aesgcm128=c2l4dGVlbmNvb2xieXRlcw; dh=dHdlbHZlY29vbGJ5dGVz",
                "foo",
                "sixteencoolbytes",
                "twelvecoolbytes",
            ),
            (
                "keyid = foo ; aesgcm128 = c2l4dGVlbmNvb2xieXRlcw ; dh = dHdlbHZlY29vbGJ5dGVz ",
                "foo",
                "sixteencoolbytes",
                "twelvecoolbytes",
            ),
            (
                "KEYID=foo;AESGCM128=c2l4dGVlbmNvb2xieXRlcw;DH=dHdlbHZlY29vbGJ5dGVz",
                "foo",
                "sixteencoolbytes",
                "twelvecoolbytes",
            ),
            ("keyid=foo", "foo", "", ""),
            (
                "aesgcm128=c2l4dGVlbmNvb2xieXRlcw",
                "",
                "sixteencoolbytes",
                "",
            ),
            (
                "aesgcm128=\"c2l4dGVlbmNvb2xieXRlcw\"",
                "",
                "sixteencoolbytes",
                "",
            ),
            ("dh=dHdlbHZlY29vbGJ5dGVz", "", "", "twelvecoolbytes"),
            (
                "keyid=foo;someothervalue=bar;aesgcm128=dHdlbHZlY29vbGJ5dGVz",
                "foo",
                "twelvecoolbytes",
                "",
            ),
        ];

        for (header, keyid, aesgcm128, dh) in cases {
            let mut iterator = CryptoKeyHeaderIterator::new(header.as_bytes());
            assert!(iterator.get_next(), "header: {header}");
            assert_eq!(iterator.keyid(), keyid.as_bytes(), "header: {header}");
            assert_eq!(
                iterator.aesgcm128(),
                aesgcm128.as_bytes(),
                "header: {header}"
            );
            assert_eq!(iterator.dh(), dh.as_bytes(), "header: {header}");
            assert!(!iterator.get_next(), "header: {header}");
        }
    }

    #[test]
    fn parse_valid_multi_value_crypto_key_headers() {
        type Expected = [(&'static str, &'static str, &'static str); 2];
        let cases: [(&str, Expected); 4] = [
            (
                "keyid=foo;aesgcm128=c2l4dGVlbmNvb2xieXRlcw;dh=dHdlbHZlY29vbGJ5dGVz,\
                 keyid=bar;aesgcm128=dHdlbHZlY29vbGJ5dGVz;dh=c2l4dGVlbmNvb2xieXRlcw",
                [
                    ("foo", "sixteencoolbytes", "twelvecoolbytes"),
                    ("bar", "twelvecoolbytes", "sixteencoolbytes"),
                ],
            ),
            (
                "keyid=foo,aesgcm128=c2l4dGVlbmNvb2xieXRlcw",
                [("foo", "", ""), ("", "sixteencoolbytes", "")],
            ),
            (
                "keyid=foo,keyid=bar;dh=dHdlbHZlY29vbGJ5dGVz",
                [("foo", "", ""), ("bar", "", "twelvecoolbytes")],
            ),
            (
                "keyid=\"foo,keyid=bar\",aesgcm128=c2l4dGVlbmNvb2xieXRlcw",
                [("foo,keyid=bar", "", ""), ("", "sixteencoolbytes", "")],
            ),
        ];

        for (header, expected) in cases {
            let mut iterator = CryptoKeyHeaderIterator::new(header.as_bytes());
            for (keyid, aesgcm128, dh) in expected {
                assert!(iterator.get_next(), "header: {header}");
                assert_eq!(iterator.keyid(), keyid.as_bytes(), "header: {header}");
                assert_eq!(
                    iterator.aesgcm128(),
                    aesgcm128.as_bytes(),
                    "header: {header}"
                );
                assert_eq!(iterator.dh(), dh.as_bytes(), "header: {header}");
            }
            assert!(!iterator.get_next(), "header: {header}");
        }
    }

    #[test]
    fn parse_invalid_crypto_key_headers() {
        let failures: [&str; 16] = [
            // Values in the name-value pairs are not optional.
            "keyid",
            "keyid=",
            "keyid=foo;keyid",
            "aesgcm128",
            "aesgcm128=",
            "dh",
            "dh=",
            // Supplying the same name multiple times in the same value is invalid.
            "keyid=foo;keyid=bar",
            "keyid=foo;bar=baz;keyid=qux",
            // The "aesgcm128" parameter must be a URL-safe base64 decodable string.
            "aesgcm128=123$xyz",
            "aesgcm128=foobar;aesgcm128=123$xyz",
            // The "dh" parameter must be a URL-safe base64 decodable string.
            "dh=YmV/2ZXJ-sMDA",
            "dh=dHdlbHZlY29vbGJ5dGVz=====",
            "dh=123$xyz",
            "dh=dHdlbHZlY29vbGJ5dGVz;dh=dHdlbHZlY29vbGJ5dGVz",
            "",
        ];
        for header in failures {
            let mut iterator = CryptoKeyHeaderIterator::new(header.as_bytes());
            assert!(!iterator.get_next(), "header: {header}");
        }

        let second_iter_failures: [&str; 2] = [
            // Valid first field, missing value in the second field.
            "keyid=foo,novaluekey",
            // Valid first field, undecodable aesgcm128 value in the second field.
            "dh=dHdlbHZlY29vbGJ5dGVz,aesgcm128=123$xyz",
        ];
        for header in second_iter_failures {
            let mut iterator = CryptoKeyHeaderIterator::new(header.as_bytes());
            assert!(iterator.get_next(), "header: {header}");
            assert!(!iterator.get_next(), "header: {header}");
        }
    }

    #[test]
    fn six_value_header() {
        let header = b"keyid=0,keyid=1,keyid=2,keyid=3,keyid=4,keyid=5";
        let mut encryption_iterator = EncryptionHeaderIterator::new(header);
        let mut crypto_key_iterator = CryptoKeyHeaderIterator::new(header);

        for _ in 0..6 {
            assert!(encryption_iterator.get_next());
            assert!(crypto_key_iterator.get_next());
        }

        assert!(!encryption_iterator.get_next());
        assert!(!crypto_key_iterator.get_next());
    }

    #[test]
    fn invalid_headers_reset_output() {
        // Valid first field, invalid record size parameter in the second field.
        let encryption_header = b"keyid=foo;salt=c2l4dGVlbmNvb2xieXRlcw;rs=1024,rs=foobar";
        // Valid first field, undecodable aesgcm128 parameter in the second field.
        let crypto_key_header =
            b"keyid=foo;aesgcm128=c2l4dGVlbmNvb2xieXRlcw;dh=dHdlbHZlY29vbGJ5dGVz,aesgcm128=$$$";

        let mut encryption_iterator = EncryptionHeaderIterator::new(encryption_header);

        assert!(encryption_iterator.keyid().is_empty());
        assert!(encryption_iterator.salt().is_empty());
        assert_eq!(encryption_iterator.rs(), 4096);

        assert!(encryption_iterator.get_next());

        assert_eq!(encryption_iterator.keyid(), b"foo");
        assert_eq!(encryption_iterator.salt(), b"sixteencoolbytes");
        assert_eq!(encryption_iterator.rs(), 1024);

        assert!(!encryption_iterator.get_next());

        assert!(encryption_iterator.keyid().is_empty());
        assert!(encryption_iterator.salt().is_empty());
        assert_eq!(encryption_iterator.rs(), 4096);

        let mut crypto_key_iterator = CryptoKeyHeaderIterator::new(crypto_key_header);

        assert!(crypto_key_iterator.keyid().is_empty());
        assert!(crypto_key_iterator.aesgcm128().is_empty());
        assert!(crypto_key_iterator.dh().is_empty());

        assert!(crypto_key_iterator.get_next());

        assert_eq!(crypto_key_iterator.keyid(), b"foo");
        assert_eq!(crypto_key_iterator.aesgcm128(), b"sixteencoolbytes");
        assert_eq!(crypto_key_iterator.dh(), b"twelvecoolbytes");

        assert!(!crypto_key_iterator.get_next());

        assert!(crypto_key_iterator.keyid().is_empty());
        assert!(crypto_key_iterator.aesgcm128().is_empty());
        assert!(crypto_key_iterator.dh().is_empty());
    }
}
