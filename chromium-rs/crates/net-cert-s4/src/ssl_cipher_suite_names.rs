// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_cipher_suite_names.h` and
//! `net/ssl/ssl_cipher_suite_names.cc`: names of cipher suites, and whether a
//! connection uses settings that are obsolete.
//!
//! The cipher suite table is BoringSSL's (`SSL_get_cipher_by_value`). It is not
//! in any crate, so the caller supplies it through [`SslCipherTable`], with the
//! properties of each suite as plain values. The mapping from those properties
//! to names and to obsolescence is ported here.

use net_http_s4::ssl_connection_status_flags::{
    ssl_connection_status_to_cipher_suite, ssl_connection_status_to_version, SSLVersion,
};

/// The text for an unknown value, `"???"`.
pub const UNKNOWN_NAME: &str = "???";

/// `OBSOLETE_SSL_NONE`.
pub const OBSOLETE_SSL_NONE: i32 = 0;
/// `OBSOLETE_SSL_MASK_PROTOCOL`: the protocol is older than TLS 1.2.
pub const OBSOLETE_SSL_MASK_PROTOCOL: i32 = 1 << 0;
/// `OBSOLETE_SSL_MASK_KEY_EXCHANGE`: the key exchange is RSA.
pub const OBSOLETE_SSL_MASK_KEY_EXCHANGE: i32 = 1 << 1;
/// `OBSOLETE_SSL_MASK_CIPHER`: the cipher is not AEAD.
pub const OBSOLETE_SSL_MASK_CIPHER: i32 = 1 << 2;
/// `OBSOLETE_SSL_MASK_SIGNATURE`: the signature is MD5 or SHA-1.
pub const OBSOLETE_SSL_MASK_SIGNATURE: i32 = 1 << 3;

/// The TLS signature algorithms that are obsolete: `SSL_SIGN_ECDSA_SHA1`,
/// `SSL_SIGN_RSA_PKCS1_MD5_SHA1` and `SSL_SIGN_RSA_PKCS1_SHA1`. These are the
/// codepoints of the TLS SignatureScheme registry.
const SSL_SIGN_ECDSA_SHA1: u16 = 0x0203;
const SSL_SIGN_RSA_PKCS1_MD5_SHA1: u16 = 0xff01;
const SSL_SIGN_RSA_PKCS1_SHA1: u16 = 0x0201;

/// `NID_kx_*`: the key exchange of a cipher suite, as far as this file uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyExchangeNid {
    /// `NID_kx_any`: TLS 1.3 suites, which do not name a key exchange.
    Any,
    /// `NID_kx_rsa`.
    Rsa,
    /// `NID_kx_ecdhe`.
    Ecdhe,
    /// Any other key exchange.
    Other,
}

/// `NID_auth_*`: the authentication of a cipher suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthNid {
    /// `NID_auth_rsa`.
    Rsa,
    /// `NID_auth_ecdsa`.
    Ecdsa,
    /// Any other authentication, or none.
    Other,
}

/// `NID_*` of the bulk cipher of a cipher suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CipherNid {
    Aes128Gcm,
    Aes256Gcm,
    Chacha20Poly1305,
    Aes128Cbc,
    Aes256Cbc,
    Des3EdeCbc,
    /// Any other cipher.
    Other,
}

/// `NID_sha*` of the MAC of a cipher suite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestNid {
    Sha1,
    Sha256,
    Sha384,
    /// Any other digest, or none.
    Other,
}

/// The properties of one cipher suite, as `SSL_CIPHER` reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SslCipher {
    pub key_exchange: KeyExchangeNid,
    pub auth: AuthNid,
    pub cipher: CipherNid,
    pub is_aead: bool,
    pub digest: DigestNid,
    /// `SSL_CIPHER_standard_name`, such as `TLS_AES_128_GCM_SHA256`.
    pub standard_name: &'static str,
}

/// The cipher suite table, `SSL_get_cipher_by_value`. The caller supplies it.
pub trait SslCipherTable {
    /// Returns the suite with the given wire value, or `None` if it is unknown.
    fn get_cipher_by_value(&self, cipher_suite: u16) -> Option<SslCipher>;
}

/// The result of [`ssl_cipher_suite_to_strings`]. The C++ out-parameters that
/// are null are `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CipherSuiteStrings {
    /// `key_exchange_str`: `None` for TLS 1.3 suites.
    pub key_exchange: Option<&'static str>,
    pub cipher: &'static str,
    /// `mac_str`: `None` for AEAD suites.
    pub mac: Option<&'static str>,
    pub is_aead: bool,
    pub is_tls13: bool,
}

/// `ObsoleteSSLStatusForProtocol`: the protocol is obsolete if it is older
/// than TLS 1.2. `ssl_version` is an `SSL_CONNECTION_VERSION_*` value.
fn obsolete_ssl_status_for_protocol(ssl_version: i32) -> i32 {
    if ssl_version < SSLVersion::Tls12 as i32 {
        OBSOLETE_SSL_MASK_PROTOCOL
    } else {
        OBSOLETE_SSL_NONE
    }
}

/// `ObsoleteSSLStatusForCipherSuite`. An unknown suite is obsolete in both its
/// key exchange and its cipher, to err on the side of caution.
fn obsolete_ssl_status_for_cipher_suite<T: SslCipherTable + ?Sized>(
    table: &T,
    cipher_suite: u16,
) -> i32 {
    let Some(cipher) = table.get_cipher_by_value(cipher_suite) else {
        return OBSOLETE_SSL_MASK_KEY_EXCHANGE | OBSOLETE_SSL_MASK_CIPHER;
    };
    let mut obsolete_ssl = OBSOLETE_SSL_NONE;
    if cipher.key_exchange == KeyExchangeNid::Rsa {
        obsolete_ssl |= OBSOLETE_SSL_MASK_KEY_EXCHANGE;
    }
    if !cipher.is_aead {
        obsolete_ssl |= OBSOLETE_SSL_MASK_CIPHER;
    }
    obsolete_ssl
}

/// `ObsoleteSSLStatusForSignature`.
fn obsolete_ssl_status_for_signature(signature_algorithm: u16) -> i32 {
    match signature_algorithm {
        SSL_SIGN_ECDSA_SHA1 | SSL_SIGN_RSA_PKCS1_MD5_SHA1 | SSL_SIGN_RSA_PKCS1_SHA1 => {
            OBSOLETE_SSL_MASK_SIGNATURE
        }
        _ => OBSOLETE_SSL_NONE,
    }
}

/// `SSLCipherSuiteToStrings`: the names of the key exchange, cipher and MAC of
/// a cipher suite. An unknown suite gets `"???"` for each name.
pub fn ssl_cipher_suite_to_strings<T: SslCipherTable + ?Sized>(
    table: &T,
    cipher_suite: u16,
) -> CipherSuiteStrings {
    let mut strings = CipherSuiteStrings {
        key_exchange: Some(UNKNOWN_NAME),
        cipher: UNKNOWN_NAME,
        mac: Some(UNKNOWN_NAME),
        is_aead: false,
        is_tls13: false,
    };
    let Some(cipher) = table.get_cipher_by_value(cipher_suite) else {
        return strings;
    };

    match cipher.key_exchange {
        KeyExchangeNid::Any => {
            strings.key_exchange = None;
            strings.is_tls13 = true;
        }
        KeyExchangeNid::Rsa => strings.key_exchange = Some("RSA"),
        KeyExchangeNid::Ecdhe => match cipher.auth {
            AuthNid::Rsa => strings.key_exchange = Some("ECDHE_RSA"),
            AuthNid::Ecdsa => strings.key_exchange = Some("ECDHE_ECDSA"),
            AuthNid::Other => {}
        },
        KeyExchangeNid::Other => {}
    }

    match cipher.cipher {
        CipherNid::Aes128Gcm => strings.cipher = "AES_128_GCM",
        CipherNid::Aes256Gcm => strings.cipher = "AES_256_GCM",
        CipherNid::Chacha20Poly1305 => strings.cipher = "CHACHA20_POLY1305",
        CipherNid::Aes128Cbc => strings.cipher = "AES_128_CBC",
        CipherNid::Aes256Cbc => strings.cipher = "AES_256_CBC",
        CipherNid::Des3EdeCbc => strings.cipher = "3DES_EDE_CBC",
        CipherNid::Other => {}
    }

    if cipher.is_aead {
        strings.is_aead = true;
        strings.mac = None;
    } else {
        match cipher.digest {
            DigestNid::Sha1 => strings.mac = Some("HMAC-SHA1"),
            DigestNid::Sha256 => strings.mac = Some("HMAC-SHA256"),
            DigestNid::Sha384 => strings.mac = Some("HMAC-SHA384"),
            DigestNid::Other => {}
        }
    }
    strings
}

/// `SSLVersionToString`: the name of an `SSL_CONNECTION_VERSION_*` value.
/// Returns `None` for an unknown version. The C++ leaves its output unchanged
/// in that case, after a `NOTREACHED`.
pub fn ssl_version_to_string(ssl_version: i32) -> Option<&'static str> {
    match ssl_version {
        1 => Some("SSL 2.0"),
        2 => Some("SSL 3.0"),
        3 => Some("TLS 1.0"),
        4 => Some("TLS 1.1"),
        5 => Some("TLS 1.2"),
        6 => Some("TLS 1.3"),
        7 => Some("QUIC"),
        _ => None,
    }
}

/// `SSLCipherSuiteToStandardName`: the IANA name of a cipher suite, or `None`
/// if it is unknown.
pub fn ssl_cipher_suite_to_standard_name<T: SslCipherTable + ?Sized>(
    table: &T,
    cipher_suite: u16,
) -> Option<&'static str> {
    table
        .get_cipher_by_value(cipher_suite)
        .map(|cipher| cipher.standard_name)
}

/// `ParseSSLCipherString`: parses `0xAABB`, where `AABB` is four hex digits.
/// The `0x` prefix may be in either case. Any other form is rejected, including
/// a bare hex number. The input is bytes, since the C++ `std::string` may hold
/// any bytes.
pub fn parse_ssl_cipher_string(cipher_string: &[u8]) -> Option<u16> {
    if cipher_string.len() != 6 || !cipher_string[..2].eq_ignore_ascii_case(b"0x") {
        return None;
    }
    let mut value: u16 = 0;
    for &byte in &cipher_string[2..] {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            b'A'..=b'F' => byte - b'A' + 10,
            _ => return None,
        };
        value = (value << 4) | u16::from(digit);
    }
    Some(value)
}

/// `ObsoleteSSLStatus`: which settings of a connection are obsolete, as a
/// bit mask of `OBSOLETE_SSL_MASK_*`.
///
/// The protocol, the key exchange and the cipher come from `connection_status`.
/// The signature is only flagged if it is one of the obsolete codepoints, so
/// an absent signature (zero) is not flagged.
pub fn obsolete_ssl_status<T: SslCipherTable + ?Sized>(
    table: &T,
    connection_status: i32,
    signature_algorithm: u16,
) -> i32 {
    let ssl_version = ssl_connection_status_to_version(connection_status) as i32;
    let cipher_suite = ssl_connection_status_to_cipher_suite(connection_status);
    obsolete_ssl_status_for_protocol(ssl_version)
        | obsolete_ssl_status_for_cipher_suite(table, cipher_suite)
        | obsolete_ssl_status_for_signature(signature_algorithm)
}

/// `IsTLSCipherSuiteAllowedByHTTP2`: true if the suite has no obsolete
/// setting, as HTTP/2 requires. An unknown suite is not allowed.
pub fn is_tls_cipher_suite_allowed_by_http2<T: SslCipherTable + ?Sized>(
    table: &T,
    cipher_suite: u16,
) -> bool {
    obsolete_ssl_status_for_cipher_suite(table, cipher_suite) == OBSOLETE_SSL_NONE
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_http_s4::ssl_connection_status_flags::{
        ssl_connection_status_set_cipher_suite, ssl_connection_status_set_version,
    };

    const OBSOLETE_VERSION: i32 = SSLVersion::Tls1 as i32;
    const MODERN_VERSION: i32 = SSLVersion::Tls12 as i32;
    const MODERN_CIPHER_SUITE: u16 = 0xc02f;
    const OBSOLETE_CIPHER_OBSOLETE_KEY_EXCHANGE: u16 = 0x2f;
    const OBSOLETE_CIPHER_MODERN_KEY_EXCHANGE: u16 = 0xc014;
    const MODERN_CIPHER_OBSOLETE_KEY_EXCHANGE: u16 = 0x9c;
    const MODERN_CIPHER_MODERN_KEY_EXCHANGE: u16 = 0xc02f;
    const OBSOLETE_SIGNATURE: u16 = SSL_SIGN_RSA_PKCS1_SHA1;
    const MODERN_SIGNATURE: u16 = 0x0804; // SSL_SIGN_RSA_PSS_RSAE_SHA256

    /// The suites that the tests name, with the properties that BoringSSL's
    /// table gives them. The table is not in the tree, so these are written
    /// from the suites' names and the test comments.
    struct TestTable;

    const TEST_SUITES: &[(u16, SslCipher)] = &[
        (
            0x000a,
            SslCipher {
                key_exchange: KeyExchangeNid::Rsa,
                auth: AuthNid::Rsa,
                cipher: CipherNid::Des3EdeCbc,
                is_aead: false,
                digest: DigestNid::Sha1,
                standard_name: "TLS_RSA_WITH_3DES_EDE_CBC_SHA",
            },
        ),
        (
            0x002f,
            SslCipher {
                key_exchange: KeyExchangeNid::Rsa,
                auth: AuthNid::Rsa,
                cipher: CipherNid::Aes128Cbc,
                is_aead: false,
                digest: DigestNid::Sha1,
                standard_name: "TLS_RSA_WITH_AES_128_CBC_SHA",
            },
        ),
        (
            0x9c,
            SslCipher {
                key_exchange: KeyExchangeNid::Rsa,
                auth: AuthNid::Rsa,
                cipher: CipherNid::Aes128Gcm,
                is_aead: true,
                digest: DigestNid::Sha256,
                standard_name: "TLS_RSA_WITH_AES_128_GCM_SHA256",
            },
        ),
        (
            0xc014,
            SslCipher {
                key_exchange: KeyExchangeNid::Ecdhe,
                auth: AuthNid::Rsa,
                cipher: CipherNid::Aes256Cbc,
                is_aead: false,
                digest: DigestNid::Sha1,
                standard_name: "TLS_ECDHE_RSA_WITH_AES_256_CBC_SHA",
            },
        ),
        (
            0xc02f,
            SslCipher {
                key_exchange: KeyExchangeNid::Ecdhe,
                auth: AuthNid::Rsa,
                cipher: CipherNid::Aes128Gcm,
                is_aead: true,
                digest: DigestNid::Sha256,
                standard_name: "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
            },
        ),
        (
            0xc030,
            SslCipher {
                key_exchange: KeyExchangeNid::Ecdhe,
                auth: AuthNid::Rsa,
                cipher: CipherNid::Aes256Gcm,
                is_aead: true,
                digest: DigestNid::Sha384,
                standard_name: "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
            },
        ),
        (
            0xcca8,
            SslCipher {
                key_exchange: KeyExchangeNid::Ecdhe,
                auth: AuthNid::Rsa,
                cipher: CipherNid::Chacha20Poly1305,
                is_aead: true,
                digest: DigestNid::Sha256,
                standard_name: "TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256",
            },
        ),
        (
            0xcca9,
            SslCipher {
                key_exchange: KeyExchangeNid::Ecdhe,
                auth: AuthNid::Ecdsa,
                cipher: CipherNid::Chacha20Poly1305,
                is_aead: true,
                digest: DigestNid::Sha256,
                standard_name: "TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256",
            },
        ),
        (
            0x1301,
            SslCipher {
                key_exchange: KeyExchangeNid::Any,
                auth: AuthNid::Other,
                cipher: CipherNid::Aes128Gcm,
                is_aead: true,
                digest: DigestNid::Sha256,
                standard_name: "TLS_AES_128_GCM_SHA256",
            },
        ),
        (
            0x1302,
            SslCipher {
                key_exchange: KeyExchangeNid::Any,
                auth: AuthNid::Other,
                cipher: CipherNid::Aes256Gcm,
                is_aead: true,
                digest: DigestNid::Sha384,
                standard_name: "TLS_AES_256_GCM_SHA384",
            },
        ),
        (
            0x1303,
            SslCipher {
                key_exchange: KeyExchangeNid::Any,
                auth: AuthNid::Other,
                cipher: CipherNid::Chacha20Poly1305,
                is_aead: true,
                digest: DigestNid::Sha256,
                standard_name: "TLS_CHACHA20_POLY1305_SHA256",
            },
        ),
    ];

    impl SslCipherTable for TestTable {
        fn get_cipher_by_value(&self, cipher_suite: u16) -> Option<SslCipher> {
            TEST_SUITES
                .iter()
                .find(|(suite, _)| *suite == cipher_suite)
                .map(|(_, cipher)| *cipher)
        }
    }

    fn make_connection_status(version: i32, cipher_suite: u16) -> i32 {
        let mut connection_status = 0;
        ssl_connection_status_set_version(version, &mut connection_status);
        ssl_connection_status_set_cipher_suite(cipher_suite, &mut connection_status);
        connection_status
    }

    #[test]
    fn basic() {
        let table = TestTable;
        let strings = ssl_cipher_suite_to_strings(&table, 0x000a);
        assert_eq!(Some("RSA"), strings.key_exchange);
        assert_eq!("3DES_EDE_CBC", strings.cipher);
        assert_eq!(Some("HMAC-SHA1"), strings.mac);
        assert!(!strings.is_aead);
        assert!(!strings.is_tls13);

        let strings = ssl_cipher_suite_to_strings(&table, 0x002f);
        assert_eq!(Some("RSA"), strings.key_exchange);
        assert_eq!("AES_128_CBC", strings.cipher);
        assert_eq!(Some("HMAC-SHA1"), strings.mac);
        assert!(!strings.is_aead);
        assert!(!strings.is_tls13);

        let strings = ssl_cipher_suite_to_strings(&table, 0xc030);
        assert_eq!(Some("ECDHE_RSA"), strings.key_exchange);
        assert_eq!("AES_256_GCM", strings.cipher);
        assert!(strings.is_aead);
        assert!(!strings.is_tls13);
        assert_eq!(None, strings.mac);

        let strings = ssl_cipher_suite_to_strings(&table, 0xcca9);
        assert_eq!(Some("ECDHE_ECDSA"), strings.key_exchange);
        assert_eq!("CHACHA20_POLY1305", strings.cipher);
        assert!(strings.is_aead);
        assert!(!strings.is_tls13);
        assert_eq!(None, strings.mac);

        let strings = ssl_cipher_suite_to_strings(&table, 0xff31);
        assert_eq!(Some("???"), strings.key_exchange);
        assert_eq!("???", strings.cipher);
        assert_eq!(Some("???"), strings.mac);
        assert!(!strings.is_aead);
        assert!(!strings.is_tls13);

        let strings = ssl_cipher_suite_to_strings(&table, 0x1301);
        assert_eq!("AES_128_GCM", strings.cipher);
        assert!(strings.is_aead);
        assert!(strings.is_tls13);
        assert_eq!(None, strings.mac);
        assert_eq!(None, strings.key_exchange);

        let strings = ssl_cipher_suite_to_strings(&table, 0x1302);
        assert_eq!("AES_256_GCM", strings.cipher);
        assert!(strings.is_aead);
        assert!(strings.is_tls13);
        assert_eq!(None, strings.mac);
        assert_eq!(None, strings.key_exchange);

        let strings = ssl_cipher_suite_to_strings(&table, 0x1303);
        assert_eq!("CHACHA20_POLY1305", strings.cipher);
        assert!(strings.is_aead);
        assert!(strings.is_tls13);
        assert_eq!(None, strings.mac);
        assert_eq!(None, strings.key_exchange);

        assert_eq!(
            Some("TLS_AES_128_GCM_SHA256"),
            ssl_cipher_suite_to_standard_name(&table, 0x1301)
        );
        assert_eq!(
            Some("TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256"),
            ssl_cipher_suite_to_standard_name(&table, 0xc02f)
        );
        assert_eq!(None, ssl_cipher_suite_to_standard_name(&table, 0xff31));
    }

    #[test]
    fn version_names() {
        assert_eq!(Some("SSL 2.0"), ssl_version_to_string(1));
        assert_eq!(Some("TLS 1.3"), ssl_version_to_string(6));
        assert_eq!(Some("QUIC"), ssl_version_to_string(7));
        assert_eq!(None, ssl_version_to_string(0));
    }

    #[test]
    fn parse_ssl_cipher_string_accepts_hex() {
        assert_eq!(Some(0x0004), parse_ssl_cipher_string(b"0x0004"));
        assert_eq!(Some(0xBEEF), parse_ssl_cipher_string(b"0xBEEF"));
        assert_eq!(Some(0xBEEF), parse_ssl_cipher_string(b"0XbeEF"));
    }

    #[test]
    fn parse_ssl_cipher_string_rejects_other_forms() {
        for cipher_string in [
            &b"0004"[..],
            b"0x004",
            b"0xBEEFY",
            b"0x+123",
            b"0x 123",
            b"0x\xff\xff\xff\xff",
        ] {
            assert_eq!(None, parse_ssl_cipher_string(cipher_string));
        }
    }

    #[test]
    fn obsolete_protocol() {
        let table = TestTable;
        // Obsolete: TLS 1.2 is necessary for the modern suite, so these
        // combinations are impossible in practice.
        for version in [
            SslVersionNum::Ssl2,
            SslVersionNum::Ssl3,
            SslVersionNum::Tls1,
            SslVersionNum::Tls11,
        ] {
            assert_eq!(
                OBSOLETE_SSL_MASK_PROTOCOL,
                obsolete_ssl_status(
                    &table,
                    make_connection_status(version as i32, MODERN_CIPHER_SUITE),
                    MODERN_SIGNATURE
                )
            );
        }
        // Modern.
        assert_eq!(
            OBSOLETE_SSL_NONE,
            obsolete_ssl_status(
                &table,
                make_connection_status(MODERN_VERSION, MODERN_CIPHER_SUITE),
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_NONE,
            obsolete_ssl_status(
                &table,
                make_connection_status(SslVersionNum::Quic as i32, MODERN_CIPHER_SUITE),
                MODERN_SIGNATURE
            )
        );
    }

    #[test]
    fn obsolete_protocol_and_cipher_suite() {
        let table = TestTable;
        let status = |version: i32, cipher: u16, signature: u16| {
            obsolete_ssl_status(&table, make_connection_status(version, cipher), signature)
        };
        assert_eq!(
            OBSOLETE_SSL_MASK_PROTOCOL
                | OBSOLETE_SSL_MASK_KEY_EXCHANGE
                | OBSOLETE_SSL_MASK_CIPHER
                | OBSOLETE_SSL_MASK_SIGNATURE,
            status(
                OBSOLETE_VERSION,
                OBSOLETE_CIPHER_OBSOLETE_KEY_EXCHANGE,
                OBSOLETE_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_PROTOCOL | OBSOLETE_SSL_MASK_KEY_EXCHANGE | OBSOLETE_SSL_MASK_CIPHER,
            status(
                OBSOLETE_VERSION,
                OBSOLETE_CIPHER_OBSOLETE_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_PROTOCOL | OBSOLETE_SSL_MASK_KEY_EXCHANGE,
            status(
                OBSOLETE_VERSION,
                MODERN_CIPHER_OBSOLETE_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_PROTOCOL | OBSOLETE_SSL_MASK_CIPHER,
            status(
                OBSOLETE_VERSION,
                OBSOLETE_CIPHER_MODERN_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_PROTOCOL,
            status(
                OBSOLETE_VERSION,
                MODERN_CIPHER_MODERN_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_KEY_EXCHANGE | OBSOLETE_SSL_MASK_CIPHER,
            status(
                MODERN_VERSION,
                OBSOLETE_CIPHER_OBSOLETE_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_KEY_EXCHANGE,
            status(
                MODERN_VERSION,
                MODERN_CIPHER_OBSOLETE_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_CIPHER,
            status(
                MODERN_VERSION,
                OBSOLETE_CIPHER_MODERN_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_NONE,
            status(
                MODERN_VERSION,
                MODERN_CIPHER_MODERN_KEY_EXCHANGE,
                MODERN_SIGNATURE
            )
        );
        assert_eq!(
            OBSOLETE_SSL_NONE,
            status(SSLVersion::Tls13 as i32, 0x1301, MODERN_SIGNATURE)
        );
        // An absent signature is not flagged.
        assert_eq!(
            OBSOLETE_SSL_NONE,
            status(MODERN_VERSION, MODERN_CIPHER_MODERN_KEY_EXCHANGE, 0)
        );
        assert_eq!(
            OBSOLETE_SSL_MASK_KEY_EXCHANGE,
            status(MODERN_VERSION, MODERN_CIPHER_OBSOLETE_KEY_EXCHANGE, 0)
        );
        // Obsolete signatures are flagged.
        assert_eq!(
            OBSOLETE_SSL_MASK_SIGNATURE,
            status(
                MODERN_VERSION,
                MODERN_CIPHER_MODERN_KEY_EXCHANGE,
                OBSOLETE_SIGNATURE
            )
        );
    }

    #[test]
    fn http2_cipher_suites() {
        let table = TestTable;
        assert!(!is_tls_cipher_suite_allowed_by_http2(&table, 0x0));
        assert!(!is_tls_cipher_suite_allowed_by_http2(&table, 0xc014));
        assert!(!is_tls_cipher_suite_allowed_by_http2(&table, 0x9c));
        // Non-existent cipher suite.
        assert!(!is_tls_cipher_suite_allowed_by_http2(&table, 0xffff));
        // HTTP/2-compatible ones.
        assert!(is_tls_cipher_suite_allowed_by_http2(&table, 0xc02f));
        assert!(is_tls_cipher_suite_allowed_by_http2(&table, 0xcca8));
        assert!(is_tls_cipher_suite_allowed_by_http2(&table, 0xcca9));
        assert!(is_tls_cipher_suite_allowed_by_http2(&table, 0x1301));
        assert!(is_tls_cipher_suite_allowed_by_http2(&table, 0x1302));
        assert!(is_tls_cipher_suite_allowed_by_http2(&table, 0x1303));
    }

    /// The `SSL_CONNECTION_VERSION_*` values that the tests use.
    #[derive(Clone, Copy)]
    enum SslVersionNum {
        Ssl2 = 1,
        Ssl3 = 2,
        Tls1 = 3,
        Tls11 = 4,
        Quic = 7,
    }
}
