// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/lens`, `components/dbus/utils`,
//! `components/private_ai` and `components/gcm_driver/crypto`, and of the
//! wallet network requests of `components/wallet`.
//!
//! ## State
//!
//! This crate has not been accepted, because the D-Bus helpers, the
//! certificate transparency verifier and the key utilities are not ported.
//!
//! ## Ported
//!
//! - `components/gcm_driver/crypto/encryption_header_parsers.{h,cc}`: see
//!   [`encryption_header_parsers`]. All eight C++ tests are ported.
//! - `components/private_ai/proto_utils/client_metadata_utils.{h,cc}`: see
//!   [`client_metadata_utils`]. The three C++ tests are ported. The product name
//!   (`version_info::GetProductName()`, a branding value) is a parameter of
//!   `create_client_metadata`. The build platform is a parameter too, so the
//!   ChromeOS and Linux values are both available.
//! - `components/lens/lens_identity_delegation_helper.{h,cc}`: see
//!   [`lens_identity_delegation_helper`]. The 20 C++ tests of the file are
//!   ported in `lens_identity_delegation_helper_tests.rs`, including
//!   `StripAuthorizationHeader`, which the C++ test file also holds. The cookie
//!   manager and the identity manager are traits, with fakes in the tests. The
//!   cookies of the cookie list are [`lens_identity_delegation_helper::CookieWithAccessResult`],
//!   since no crate has the list type.
//! - `components/lens/lens_request_construction.{h,cc}`: see
//!   [`lens_request_construction`]. It has no C++ tests of its own. The variations
//!   client is the trait `VariationsClient` of `components-variations-s1`, and the
//!   `UseIdentityDelegationForLensComposeboxRequests` feature and the
//!   `GaiaUrls::oauth2_chrome_client_id()` value are parameters.
//! - `components/wallet/core/browser/network/get_unmasked_pass_request.{h,cc}`,
//!   `upsert_private_pass_request.{h,cc}` and `upsert_public_pass_request.{h,cc}`:
//!   see [`get_unmasked_pass_request`], [`upsert_private_pass_request`] and
//!   [`upsert_public_pass_request`]. The 7, 7 and 5 C++ tests are ported. The
//!   messages of `api_v1.proto` and `pass.proto` that they use are written by hand
//!   in [`wallet_private_pass_api`], since chromium-proto does not generate them.
//!   The version that the client info reports, the consent feature and the
//!   consent session ID are parameters.
//!
//! ## Not ported
//!
//! These files of the slice are not ported yet. Their rows in `PORTED.tsv` say
//! `missing`:
//!
//! - `components/dbus/utils/export_method.h`, `bind_weak_ptr_for_export_method.h`,
//!   `call_method.{h,cc}`. The D-Bus messages of `dbus-s1` are typed over
//!   `LibDbus`, and the fake of that trait is private to `components-dbus-s2`.
//! - `components/private_ai/attestation/oak_ct_verifier.{h,cc}`. It needs the X.509
//!   certificate parser and the PEM certificate list of `net`, which are not in a
//!   crate that this port can take.
//! - `components/private_ai/proto_utils/attestation_evidence_utils.{h,cc}`. The Oak
//!   protos `AttestResponse` and `SessionBindingPublicKeyEndorsement` are not in
//!   the source tree, so their field numbers cannot be checked.
//! - `components/gcm_driver/crypto/p256_key_util.{h,cc}`,
//!   `rfc8291_util.{h,cc}`. P-256 key agreement and AES-128-GCM are not in
//!   `crypto-s1`, and the tests compare real keys and ciphertexts.
//!
//! ## Tests not ported
//!
//! The C++ tests of the files above are not ported yet, for the same reasons:
//! `call_method_unittest.cc`, `export_method_unittest.cc`,
//! `bind_weak_ptr_for_export_method_unittest.cc`, `oak_ct_verifier_unittest.cc`,
//! `attestation_evidence_utils_unittest.cc`, `p256_key_util_unittest.cc` and
//! `rfc8291_util_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - Headers are byte strings (`Vec<Vec<u8>>`), as C++ `std::string` is.
//! - `CreateVariationsHeaders()` returns an error when a variations header
//!   cannot be built.
//! - `ShouldRetryRequestWithoutAuthOn401()` takes the response as an `Option`
//!   and the feature as a `bool`.
//! - `UpsertPrivatePassRequest` leaves out the `EES-Proto-Tokenization` header for
//!   a pass with no data.

pub mod client_metadata_utils;
pub mod encryption_header_parsers;
pub mod get_unmasked_pass_request;
pub mod lens_identity_delegation_helper;
pub mod lens_request_construction;
pub mod upsert_private_pass_request;
pub mod upsert_public_pass_request;
pub mod wallet_private_pass_api;

#[cfg(test)]
mod lens_identity_delegation_helper_tests;
