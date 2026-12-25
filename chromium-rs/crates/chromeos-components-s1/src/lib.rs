// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/components/onc`.
//!
//! ## Files covered
//!
//! - `chromeos/components/onc/onc_signature.h` and `.cc`, in
//!   [`onc_signature`]. Fully ported.
//! - `chromeos/components/onc/onc_utils.h` and `.cc`, in [`onc_utils`]. Not
//!   fully ported, see below.
//!
//! ## Not ported
//!
//! - `ParseAndValidateOncForImport`: needs the ONC validator
//!   (`onc_validator.cc`), which is not in any slice.
//! - `MaskCredentialsInOncObject` and the `OncMaskValues` class: need
//!   `Mapper` (`onc_mapper.h`), which is not in any slice.
//! - `ReadDictionaryFromJson`: the JSON reader of `chromium-base` only reads
//!   strict JSON. The Chromium extensions (comments) and trailing commas are
//!   not supported.
//! - `Decrypt` and `MakeCryptoPassKey`: decryption needs PBKDF2 and
//!   AES-256-CBC, which no crate provides (`third-party-api` has HMAC-SHA1 but
//!   not these two), and the plaintext needs `ReadDictionaryFromJson`.
//!   [`onc_utils::unpack_message`] and
//!   [`onc_utils::verify_hmac_sha1_for_encrypted_onc`] are ported.
//! - Logging: `NET_LOG`, `LOG` and `DCHECK` are left out, as in
//!   `chromium-base`.
//!
//! ## Tests not ported
//!
//! All tests of `onc_utils_unittest.cc` are not ported. Most of them read test
//! data files, which are not in the slice. The others use `Decrypt`,
//! `ParseAndValidateOncForImport`, `VariableExpander` (only through a trait
//! here) or the masker. Tests of this crate's own are in the modules, derived
//! from the C++ code. They cover the signature tables, the credential table,
//! the certificate reference resolution, the APN defaults, the SSID helpers and
//! the parsing of encrypted configurations.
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
//!   The C++ dereferences a null pointer.
//! - `VariableExpander` is a trait, because its class is not in any slice.
//!   `CertificateCodec` is a trait for the BoringSSL PEM tokenizer and for
//!   `net::X509Certificate::GetPEMEncodedFromDER`, which are third-party code.
//! - Names are in Rust style: `IdToAPNMap` is [`onc_utils::IdToApnMap`],
//!   `CertPEMsByGUIDMap` is [`onc_utils::CertPemsByGuidMap`], and
//!   `GetSourceAsString` returns `&'static str`.
//! - Some helpers are `pub` although they are private in C++. They are used
//!   only by `ParseAndValidateOncForImport`, which is not ported, so without
//!   `pub` they would be dead code. They are: `set_apn_dict_and_recommended_if_none`,
//!   `add_custom_apn_list_to_recommended`, `fill_in_cellular_defaults_in_onc_object`,
//!   `fill_in_cellular_defaults_in_networks`, `build_id_to_apn_map`,
//!   `extract_apns_by_ids_and_set_admin_source`,
//!   `update_cellular_fields_with_admin_apns`,
//!   `construct_and_set_psim_admin_apns`, `apply_admin_apns_to_onc_object`,
//!   `configure_admin_apns_in_cellular_networks`,
//!   `fill_in_hex_ssid_fields_in_networks`, `set_hidden_ssid_fields_in_networks`
//!   and `get_server_and_ca_certs_by_guid`.
//! - `components_viz_s1::onc_constants` has `kIssuerCAPEMs` and
//!   `kServerCAPEMs` as `ISSUER_CAPE_MS` and `SERVER_CAPE_MS`, and has
//!   `kUseSystemCAs` as `USE_SYSTEM_C_AS`, which is not the C++ name. The
//!   private module `onc_extra` of this file has the one name that is missing,
//!   `eap::USE_SYSTEM_CAS`, with the C++ value.

pub mod onc_signature;
pub mod onc_utils;

/// ONC names that `components_viz_s1::onc_constants` does not have under the
/// C++ name. The value is that of `components/onc/onc_constants.h`.
mod onc_extra {
    pub mod eap {
        pub const USE_SYSTEM_CAS: &str = "UseSystemCAs";
    }
}
