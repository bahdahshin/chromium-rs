// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_connection_status_flags.h`.
//!
//! The connection status is a 32-bit integer. Bits 0 to 15 hold the cipher
//! suite. Bits 16 and 17 hold the compression. Bits 20 to 22 hold the SSL
//! version.

/// `SSL_CONNECTION_CIPHERSUITE_MASK`.
pub const SSL_CONNECTION_CIPHERSUITE_MASK: i32 = 0xffff;
/// `SSL_CONNECTION_COMPRESSION_SHIFT`.
pub const SSL_CONNECTION_COMPRESSION_SHIFT: i32 = 16;
/// `SSL_CONNECTION_COMPRESSION_MASK`.
pub const SSL_CONNECTION_COMPRESSION_MASK: i32 = 3;
/// `SSL_CONNECTION_VERSION_SHIFT`.
pub const SSL_CONNECTION_VERSION_SHIFT: i32 = 20;
/// `SSL_CONNECTION_VERSION_MASK`.
pub const SSL_CONNECTION_VERSION_MASK: i32 = 7;

/// `net::SSLVersion`. Each value fits in the 3-bit version field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SSLVersion {
    /// Unknown SSL version.
    #[default]
    Unknown = 0,
    Ssl2 = 1,
    Ssl3 = 2,
    Tls1 = 3,
    Tls11 = 4,
    Tls12 = 5,
    Tls13 = 6,
    Quic = 7,
}

/// `SSL_CONNECTION_VERSION_MAX`: one more than the largest version.
pub const SSL_CONNECTION_VERSION_MAX: i32 = 8;

/// `SSLConnectionStatusToCipherSuite`.
pub fn ssl_connection_status_to_cipher_suite(connection_status: i32) -> u16 {
    // The cast keeps the low 16 bits, as in C++.
    connection_status as u16
}

/// `SSLConnectionStatusToVersion`. Every value of the 3-bit field is a
/// version, so this cannot fail.
pub fn ssl_connection_status_to_version(connection_status: i32) -> SSLVersion {
    match (connection_status >> SSL_CONNECTION_VERSION_SHIFT) & SSL_CONNECTION_VERSION_MASK {
        1 => SSLVersion::Ssl2,
        2 => SSLVersion::Ssl3,
        3 => SSLVersion::Tls1,
        4 => SSLVersion::Tls11,
        5 => SSLVersion::Tls12,
        6 => SSLVersion::Tls13,
        7 => SSLVersion::Quic,
        _ => SSLVersion::Unknown,
    }
}

/// `SSLConnectionStatusSetCipherSuite`.
pub fn ssl_connection_status_set_cipher_suite(cipher_suite: u16, connection_status: &mut i32) {
    *connection_status &= !SSL_CONNECTION_CIPHERSUITE_MASK;
    *connection_status |= i32::from(cipher_suite);
}

/// `SSLConnectionStatusSetVersion`. The C++ DCHECKs that the version is in
/// range. This port does not check it, and masks the value as C++ does in
/// release builds.
pub fn ssl_connection_status_set_version(version: i32, connection_status: &mut i32) {
    *connection_status &= !(SSL_CONNECTION_VERSION_MASK << SSL_CONNECTION_VERSION_SHIFT);
    *connection_status |= (version & SSL_CONNECTION_VERSION_MASK) << SSL_CONNECTION_VERSION_SHIFT;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_get_cipher_suite_and_version() {
        let mut status = 0;
        ssl_connection_status_set_cipher_suite(0xc02f, &mut status);
        ssl_connection_status_set_version(5, &mut status);
        assert_eq!(0xc02f, ssl_connection_status_to_cipher_suite(status));
        assert_eq!(SSLVersion::Tls12, ssl_connection_status_to_version(status));

        // Setting a version keeps the cipher suite, and setting a cipher
        // suite keeps the version.
        ssl_connection_status_set_version(6, &mut status);
        assert_eq!(0xc02f, ssl_connection_status_to_cipher_suite(status));
        assert_eq!(SSLVersion::Tls13, ssl_connection_status_to_version(status));
        ssl_connection_status_set_cipher_suite(0x1301, &mut status);
        assert_eq!(0x1301, ssl_connection_status_to_cipher_suite(status));
        assert_eq!(SSLVersion::Tls13, ssl_connection_status_to_version(status));
    }

    #[test]
    fn unknown_version_is_zero() {
        assert_eq!(SSLVersion::Unknown, ssl_connection_status_to_version(0));
        assert_eq!(SSLVersion::Quic, ssl_connection_status_to_version(7 << 20));
    }
}
