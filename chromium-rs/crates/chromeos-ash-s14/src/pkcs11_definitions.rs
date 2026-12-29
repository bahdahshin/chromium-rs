// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the constants of `chromeos/constants/pkcs11_definitions.h` that the
//! Kcer chaps clients use. The values are the PKCS #11 v2.20 values from that
//! header, which was compared with the source tree.
//!
//! The C++ types are `chromeos::PKCS11_CK_ULONG` (`unsigned long`), which is 64
//! bits on the Linux and ChromeOS targets. Attribute types and result codes are
//! typed here as `u32`, because the C++ constants are `uint32_t`.

/// `chromeos::PKCS11_CK_BBOOL`, a `CK_BYTE`. Its C++ size is 1 byte.
pub type CkBBool = u8;

/// `chromeos::PKCS11_CK_KEY_TYPE`, an `unsigned long`. Its C++ size is 8 bytes
/// on the 64-bit targets.
pub const CK_KEY_TYPE_SIZE: usize = 8;

/// `PKCS11_CK_FALSE`.
pub const CK_FALSE: CkBBool = 0;
/// `PKCS11_CK_TRUE`.
pub const CK_TRUE: CkBBool = 1;

/// `PKCS11_INVALID_SESSION_ID`.
pub const INVALID_SESSION_ID: u64 = 0;
/// `PKCS11_CKF_RW_SESSION`.
pub const CKF_RW_SESSION: u64 = 0x0000_0002;
/// `PKCS11_CKF_SERIAL_SESSION`.
pub const CKF_SERIAL_SESSION: u64 = 0x0000_0004;
/// `PKCS11_CK_UNAVAILABLE_INFORMATION`, `static_cast<uint32_t>(~0UL)`.
pub const CK_UNAVAILABLE_INFORMATION: u32 = u32::MAX;

/// `PKCS11_CKO_PUBLIC_KEY`.
pub const CKO_PUBLIC_KEY: u32 = 0x0000_0002;
/// `PKCS11_CKO_PRIVATE_KEY`.
pub const CKO_PRIVATE_KEY: u32 = 0x0000_0003;

/// `PKCS11_CKA_LABEL`.
pub const CKA_LABEL: u32 = 0x0000_0003;
/// `PKCS11_CKA_VALUE`.
pub const CKA_VALUE: u32 = 0x0000_0011;
/// `PKCS11_CKA_CLASS`.
pub const CKA_CLASS: u32 = 0x0000_0000;
/// `PKCS11_CKA_ID`.
pub const CKA_ID: u32 = 0x0000_0102;
/// `PKCS11_CKA_KEY_TYPE`.
pub const CKA_KEY_TYPE: u32 = 0x0000_0100;
/// `PKCS11_CKA_MODULUS`.
pub const CKA_MODULUS: u32 = 0x0000_0120;
/// `PKCS11_CKA_PUBLIC_EXPONENT`.
pub const CKA_PUBLIC_EXPONENT: u32 = 0x0000_0122;
/// `PKCS11_CKA_EC_POINT`.
pub const CKA_EC_POINT: u32 = 0x0000_0181;

/// `PKCS11_CKK_RSA`.
pub const CKK_RSA: u32 = 0x0000_0000;
/// `PKCS11_CKK_EC`.
pub const CKK_EC: u32 = 0x0000_0003;

/// `PKCS11_CKR_OK`.
pub const CKR_OK: u32 = 0x0000_0000;
/// `PKCS11_CKR_GENERAL_ERROR`.
pub const CKR_GENERAL_ERROR: u32 = 0x0000_0005;
/// `PKCS11_CKR_SESSION_CLOSED`.
pub const CKR_SESSION_CLOSED: u32 = 0x0000_00B0;
/// `PKCS11_CKR_SESSION_HANDLE_INVALID`.
pub const CKR_SESSION_HANDLE_INVALID: u32 = 0x0000_00B3;
/// `PKCS11_CKR_BUFFER_TOO_SMALL`.
pub const CKR_BUFFER_TOO_SMALL: u32 = 0x0000_0150;
