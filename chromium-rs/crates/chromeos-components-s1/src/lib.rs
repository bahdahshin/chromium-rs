// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/components/onc`.
//!
//! ## Files covered
//!
//! - `chromeos/components/onc/onc_signature.h` and `.cc`, in [`onc_signature`]. Fully ported.
//! - `chromeos/components/onc/onc_mapper.h` and `.cc`, in [`onc_mapper`]. The
//!   [`onc_mapper::Mapper`] trait, whose default methods are the C++ ones.
//! - `chromeos/components/onc/onc_utils.h` and `.cc`, in [`onc_utils`]. Fully
//!   ported, with the decryption and the validator behind traits, see below.
//!
//! ## Not ported
//!
//! - The validator (`onc_validator.cc`) and the variable expander are not in
//!   any slice. [`onc_utils::OncValidator`] and [`onc_utils::VariableExpander`]
//!   are traits, which the caller implements.
//! - Decryption needs PBKDF2-HMAC-SHA1 and AES-256-CBC, which no crate in this
//!   workspace provides. [`onc_utils::OncCipher`] is the trait for them. The
//!   HMAC-SHA1 check uses `third_party_api::crypto::Digest`.
//! - Logging: `NET_LOG`, `LOG`, `DVLOG` and `DCHECK` are left out, as in
//!   `chromium-base`. The message constants `kUnableToDecrypt` and
//!   `kUnableToDecode` are logging only.
//!
//! ## Tests not ported
//!
//! - The tests of `onc_utils_unittest.cc` that read files from
//!   `chromeos/test/data` (the test data is not in the checkout), and the
//!   decryption tests (`ONCDecrypterTest`), which need real PBKDF2 and AES.
//! - The `ONCStringExpansion` tests use the real variable expander, which is
//!   not in any slice.
//! - The `ParseAndValidateOncForImport` tests use the real validator, which is
//!   not in any slice. A validator that accepts every object is used instead, in
//!   `onc_utils_tests.rs`.
//!
//! The tests that are ported are in `onc_utils_tests.rs`, with the mask cases
//! of the C++ table, and in the modules.
//!
//! ## Differences from the C++
//!
//! - Dictionaries and lists are `chromium_base::value::Dict` (a `BTreeMap`)
//!   and `List` (a `Vec`). `base::DictValue` and `base::ListValue` have no
//!   other type here, so `Clone` is the copy.
//! - Signatures are `static` items. A C++ identity test `&signature ==
//!   &kEAPSignature` is `std::ptr::eq` in Rust. The fields are slices, with no
//!   `nullptr` terminator. Default values are functions, since a `Value` is not
//!   static. `base::Value::Type` is [`onc_signature::ValueType`].
//! - Where C++ calls `GetDict()`, `GetList()` or `GetString()` on a value of
//!   another type, it CHECK-fails. Here such entries are skipped, or the
//!   operation counts as failed, as each function's documentation says.
//! - `FillInCellularCustomAPNListFieldsInOncObject` with no list does nothing.
//! - `CertificateCodec` is a trait for the BoringSSL PEM tokenizer and for
//!   `net::X509Certificate::GetPEMEncodedFromDER`, which are third-party code.
//! - The `Mapper` methods take `&self`, and the mask is an `OncMaskValues`
//!   value. A C++ `Mapper` override calls the base method through the
//!   matching `*_default` function in [`onc_mapper`].
//! - `ParseAndValidateOncForImport` takes its outputs as `Option<&mut _>`. The
//!   validation result is `Invalid` until the validator sets it. Without
//!   a validated object, the result is false.
//! - The validated certificates are used for the reference resolution even
//!   when no certificates output is given.
//! - Names are in Rust style: `IdToAPNMap` is [`onc_utils::IdToApnMap`],
//!   `CertPEMsByGUIDMap` is [`onc_utils::CertPemsByGuidMap`], and
//!   `GetSourceAsString` returns `&'static str`.

pub mod onc_mapper;
pub mod onc_signature;
pub mod onc_utils;
#[cfg(test)]
mod onc_utils_tests;

/// ONC names that `components_viz_s1::onc_constants` does not have under the
/// C++ name. The value is that of `components/onc/onc_constants.h`.
mod onc_extra {
    pub mod eap {
        pub const USE_SYSTEM_CAS: &str = "UseSystemCAs";
    }
}
