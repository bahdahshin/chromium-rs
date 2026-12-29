// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/constants/pkcs11_definitions.h`: the types and constants of
//! the PKCS #11 standard. The names keep the `PKCS11_` prefix of the C++ header,
//! which avoids clashes with NSS, and the field names are in Rust style.

#![allow(non_camel_case_types)]

/// PKCS #11 v2.20 section 5 page 11.
pub type PKCS11_CK_BYTE = u8;
/// PKCS #11 v2.20 section 5 page 11.
pub type PKCS11_CK_BBOOL = PKCS11_CK_BYTE;
/// PKCS #11 v2.20 section 5 page 11. `unsigned long` is 64 bits on Linux.
pub type PKCS11_CK_ULONG = u64;
/// PKCS #11 v2.20 section 9.4 pages 48-50.
pub type PKCS11_CK_OBJECT_CLASS = PKCS11_CK_ULONG;
/// PKCS #11 v2.20 section 9.4 pages 48-50.
pub type PKCS11_CK_KEY_TYPE = PKCS11_CK_ULONG;
/// PKCS #11 v2.20 section 9.4 pages 48-50.
pub type PKCS11_CK_ATTRIBUTE_TYPE = PKCS11_CK_ULONG;
/// PKCS #11 v2.20 section 9.4 pages 48-50.
pub type PKCS11_CK_CERTIFICATE_TYPE = PKCS11_CK_ULONG;
/// PKCS #11 v2.20 section 9.5 page 52.
pub type PKCS11_CK_MECHANISM_TYPE = PKCS11_CK_ULONG;
/// PKCS #11 v2.20 section 12.1.6 page 198.
pub type PKCS11_CK_RSA_PKCS_MGF_TYPE = PKCS11_CK_ULONG;

/// PKCS #11 v2.20 section 12.1.8 page 201.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PKCS11_CK_RSA_PKCS_PSS_PARAMS {
    /// The hash algorithm, `hashAlg` in the C++ struct.
    pub hash_alg: PKCS11_CK_MECHANISM_TYPE,
    /// The mask generation function, `mgf` in the C++ struct.
    pub mgf: PKCS11_CK_RSA_PKCS_MGF_TYPE,
    /// The length of the salt, `sLen` in the C++ struct.
    pub s_len: PKCS11_CK_ULONG,
}

/// PKCS #11 v2.20 section 5 page 12.
pub const PKCS11_CK_FALSE: PKCS11_CK_BBOOL = 0;
/// PKCS #11 v2.20 section 5 page 12.
pub const PKCS11_CK_TRUE: PKCS11_CK_BBOOL = 1;

/// PKCS #11 v2.20 section 6.7.5 page 23: valid session IDs are non-zero.
pub const PKCS11_INVALID_SESSION_ID: u64 = 0;

/// PKCS #11 v2.20 section 9.3 page 48.
pub const PKCS11_CKF_RW_SESSION: u32 = 0x0000_0002;
/// PKCS #11 v2.20 section 9.3 page 48.
pub const PKCS11_CKF_SERIAL_SESSION: u32 = 0x0000_0004;

/// PKCS #11 v2.20 section A Manifest constants page 375. The C++ value is
/// `static_cast<uint32_t>(~0UL)`.
pub const PKCS11_CK_UNAVAILABLE_INFORMATION: u32 = u32::MAX;

/// PKCS #11 v2.20 section A Manifest constants page 375.
pub const PKCS11_CKO_CERTIFICATE: u32 = 0x0000_0001;
/// PKCS #11 v2.20 section A Manifest constants page 375.
pub const PKCS11_CKO_PUBLIC_KEY: u32 = 0x0000_0002;
/// PKCS #11 v2.20 section A Manifest constants page 375.
pub const PKCS11_CKO_PRIVATE_KEY: u32 = 0x0000_0003;

/// PKCS #11 v2.20 section A Manifest constants page 375.
pub const PKCS11_CKK_RSA: u32 = 0x0000_0000;
/// PKCS #11 v2.20 section A Manifest constants page 375.
pub const PKCS11_CKK_EC: u32 = 0x0000_0003;

/// PKCS #11 v2.20 section A Manifest constants page 376.
pub const PKCS11_CKC_X_509: u32 = 0x0000_0000;

/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_CLASS: u32 = 0x0000_0000;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_TOKEN: u32 = 0x0000_0001;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_PRIVATE: u32 = 0x0000_0002;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_LABEL: u32 = 0x0000_0003;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_VALUE: u32 = 0x0000_0011;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_CERTIFICATE_TYPE: u32 = 0x0000_0080;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_ISSUER: u32 = 0x0000_0081;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_SERIAL_NUMBER: u32 = 0x0000_0082;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_KEY_TYPE: u32 = 0x0000_0100;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_SUBJECT: u32 = 0x0000_0101;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_ID: u32 = 0x0000_0102;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_SENSITIVE: u32 = 0x0000_0103;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_ENCRYPT: u32 = 0x0000_0104;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_DECRYPT: u32 = 0x0000_0105;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_WRAP: u32 = 0x0000_0106;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_UNWRAP: u32 = 0x0000_0107;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_SIGN: u32 = 0x0000_0108;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_SIGN_RECOVER: u32 = 0x0000_0109;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_VERIFY: u32 = 0x0000_010A;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_DERIVE: u32 = 0x0000_010C;
/// Should be used for CreateObject, GetAttributeValue.
pub const PKCS11_CKA_MODULUS: u32 = 0x0000_0120;
/// Should be used for GenerateKeyPair.
pub const PKCS11_CKA_MODULUS_BITS: u32 = 0x0000_0121;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_PUBLIC_EXPONENT: u32 = 0x0000_0122;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_PRIVATE_EXPONENT: u32 = 0x0000_0123;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_PRIME_1: u32 = 0x0000_0124;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_PRIME_2: u32 = 0x0000_0125;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_EXPONENT_1: u32 = 0x0000_0126;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_EXPONENT_2: u32 = 0x0000_0127;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_COEFFICIENT: u32 = 0x0000_0128;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_EXTRACTABLE: u32 = 0x0000_0162;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_EC_PARAMS: u32 = 0x0000_0180;
/// PKCS #11 v2.20 section A Manifest constants pages 376-377.
pub const PKCS11_CKA_EC_POINT: u32 = 0x0000_0181;

/// PKCS #11 v2.20 section A Manifest constants pages 377-380.
pub const PKCS11_CKM_RSA_PKCS_KEY_PAIR_GEN: u32 = 0x0000_0000;
/// PKCS #11 v2.20 section A Manifest constants pages 377-380.
pub const PKCS11_CKM_RSA_PKCS: u32 = 0x0000_0001;
/// PKCS #11 v2.20 section A Manifest constants pages 377-380.
pub const PKCS11_CKM_RSA_PKCS_PSS: u32 = 0x0000_000D;
/// PKCS #11 v2.20 section A Manifest constants pages 377-380.
pub const PKCS11_CKM_EC_KEY_PAIR_GEN: u32 = 0x0000_1040;
/// PKCS #11 v2.20 section A Manifest constants pages 377-380.
pub const PKCS11_CKM_ECDSA: u32 = 0x0000_1041;

/// PKCS #11 v2.20 section A Manifest constants pages 381-382.
pub const PKCS11_CKR_OK: u32 = 0x0000_0000;
/// PKCS #11 v2.20 section A Manifest constants pages 381-382.
pub const PKCS11_CKR_GENERAL_ERROR: u32 = 0x0000_0005;
/// PKCS #11 v2.20 section A Manifest constants pages 381-382.
pub const PKCS11_CKR_ATTRIBUTE_TYPE_INVALID: u32 = 0x0000_0012;
/// PKCS #11 v2.20 section A Manifest constants pages 381-382.
pub const PKCS11_CKR_SESSION_CLOSED: u32 = 0x0000_00B0;
/// PKCS #11 v2.20 section A Manifest constants pages 381-382.
pub const PKCS11_CKR_SESSION_HANDLE_INVALID: u32 = 0x0000_00B3;
/// PKCS #11 v2.20 section A Manifest constants pages 381-382.
pub const PKCS11_CKR_BUFFER_TOO_SMALL: u32 = 0x0000_0150;
