// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of four files of `device/fido`: the CTAP responses of
//! authenticatorMakeCredential, authenticatorGetAssertion and
//! authenticatorGetInfo, the authenticatorGetAssertion request, and the
//! hmac-secret inputs.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/authenticator_make_credential_response.h` and `.cc`:
//!   [`authenticator_make_credential_response`].
//! - `device/fido/device_response_converter.h` and `.cc`:
//!   [`device_response_converter`].
//! - `device/fido/ctap_request_common.h` and `.cc`: [`ctap_request_common`].
//! - `device/fido/ctap_get_assertion_request.h` and `.cc`:
//!   [`ctap_get_assertion_request`].
//!
//! ## Not ported
//!
//! - Logging. The `FIDO_LOG` calls are left out, as in the other crates of
//!   `device/fido`. Where the C++ logs and then returns, the port only returns.
//! - The copy, move and destructor declarations of the C++ structs. Rust
//!   provides these with `Clone` or by default.
//! ## Tests not ported
//!
//! Of the unit tests of `device/fido/ctap_request_unittest.cc` (8 tests) and
//! `device/fido/ctap_response_unittest.cc` (32 tests), these are not ported:
//!
//! - `TestConstructMakeCredentialRequestParam`. It serializes a
//!   `CtapMakeCredentialRequest`, whose code is in
//!   `device/fido/ctap_make_credential_request.cc`, which is in `device-fido-s7`.
//!   That crate depends on this one, so the test cannot be built here.
//! - The second half of `ParseHMACSecret`. It parses a make-credential request
//!   with `CtapMakeCredentialRequest::Parse`, which is in `device-fido-s7` for the
//!   same reason. The first half, which parses the `HMACSecret` of a request, is
//!   ported as `parse_hmac_secret`.
//! - `AttestationObjectResponseFields` and `EcPublicKey`. Both compare the
//!   SubjectPublicKeyInfo bytes that BoringSSL makes with fixed bytes. They run
//!   `AttestationObject::ParseForResponseFields` of `device/fido/attestation_object.cc`
//!   and `PublicKey::FromCOSEKey` and `PublicKey::FromSpkiDer` of
//!   `device/fido/public_key.cc`. Those files are in `device-fido-s4`, not in this
//!   crate. `EcPublicKey` also uses the fixed P-256 and P-384 keys of `crypto::test`.
//!   The test library of this crate does not make SubjectPublicKeyInfo bytes, so
//!   these checks cannot be made here.
//! - `MldsaPublicKey`. It needs ML-DSA public keys, which the test library of this
//!   crate does not parse. It also runs `PublicKey` of `device/fido/public_key.cc`,
//!   which is in `device-fido-s4`. The fixed ML-DSA keys are also in `crypto::test`.
//!
//! The other tests are ported in `ctap_request_tests` and `ctap_response_tests`.
//! They use the test data of `test_data`, copied byte for byte from the C++.
//!
//! ## Tests of this crate
//!
//! The tests use `test_support::PointKeyLibrary`, a `KeyLibrary` of this crate,
//! because the only other fake, in `crypto-s2`, is private to that crate. It is
//! not BoringSSL. It keeps an uncompressed P-256 or P-384 point and gives it
//! back unchanged. It rejects a point that is not `0x04` followed by two
//! coordinates of the right length, and the all-zero point. It does not check
//! that other points lie on the curve. Its public key encoding starts with the
//! text `FAKE-SPKI`. It also reads the short-form DER of an ECDSA signature, which
//! the sign response parser checks with BoringSSL in the C++. It does not check
//! the values of the signature. Tests that depend on real key bytes are named
//! above.
//!
//! ## Differences from the C++
//!
//! - Functions that parse an EC key take the [`crypto_s2::keypair::KeyLibrary`]
//!   as their first argument: `HmacSecret::parse`, `CtapGetAssertionRequest::parse`,
//!   `AuthenticatorMakeCredentialResponse::create_from_u2f_register_response`,
//!   `read_ctap_make_credential_response` and `read_ctap_get_assertion_response`.
//! - `CtapGetAssertionRequest::new` takes the [`crypto_s1::primitives::Primitives`]
//!   that computes the SHA-256 of `client_data_json`.
//! - `read_ctap_get_info_response` takes the [`chromium_base::feature::FeatureList`]
//!   that the C++ reads from the global `base::FeatureList`.
//! - Overloads have different names. `Parse(map)` is `parse`, `Parse(map,
//!   opts)` is `parse_with_opts`, and `AsCTAPRequestValuePair` for the next
//!   request is `as_ctap_next_request_value_pair`.
//! - `CtapGetAssertionOptions` is generic over the key type of the
//!   `KeyLibrary`, because its `pin_key_agreement` has that type.
//! - `operator<` on `PRFInput` is the function `prf_input_less`. The C++
//!   `std::sort` is not stable, but `sort_by` is. Inputs that compare equal may
//!   keep their input order.
//! - `base::StreamingUtf8Validator` is replaced by `std::str::from_utf8`. It
//!   gives the same result for a truncated or an invalid string.
//! - `num_credentials` keeps the low eight bits of the CBOR integer, as the C++
//!   assignment to `std::optional<uint8_t>` does.
//! - The original size of a large blob is a `u64` in `LargeBlob`, and it is
//!   checked to fit in an `i64` when it is encoded.
//! - `DCHECK` is `debug_assert!`. `CHECK` is `assert!` with a `# Panics` note.
//! - The blink `Hint` values are the `chromium_mojom` type.
//! - The C++ `scoped_refptr<JSONRequest>` is an `Rc<JsonRequest>`.
//! - The PRF results are checked against the length 32 or 64 with `assert_eq!`,
//!   as the C++ `CHECK_EQ` does.

pub mod authenticator_make_credential_response;
pub mod ctap_get_assertion_request;
pub mod ctap_request_common;
pub mod device_response_converter;

#[cfg(test)]
mod ctap_request_tests;
#[cfg(test)]
mod ctap_response_tests;
#[cfg(test)]
mod test_data;
#[cfg(test)]
mod test_support;
