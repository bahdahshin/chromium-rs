// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the attestation, authenticator data and credential files of
//! `device/fido`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/attestation_statement.h`, `device/fido/attestation_statement.cc`:
//!   [`attestation_statement`].
//! - `device/fido/public_key.h`, `device/fido/public_key.cc`: [`public_key`].
//! - `device/fido/attested_credential_data.h`,
//!   `device/fido/attested_credential_data.cc`: [`attested_credential_data`].
//! - `device/fido/authenticator_data.h`, `device/fido/authenticator_data.cc`:
//!   [`authenticator_data`].
//! - `device/fido/opaque_attestation_statement.h`,
//!   `device/fido/opaque_attestation_statement.cc`:
//!   [`opaque_attestation_statement`].
//! - `device/fido/attestation_object.h`, `device/fido/attestation_object.cc`:
//!   [`attestation_object`].
//! - `device/fido/attestation_statement_formats.h`,
//!   `device/fido/attestation_statement_formats.cc`:
//!   [`attestation_statement_formats`].
//! - `device/fido/cmtg_key_response.h`, `device/fido/cmtg_key_response.cc`:
//!   [`cmtg_key_response`].
//! - `device/fido/public/public_key_credential_descriptor.h`,
//!   `device/fido/public/public_key_credential_descriptor.cc`:
//!   [`public_key_credential_descriptor`].
//! - `device/fido/public/public_key_credential_user_entity.h`,
//!   `device/fido/public/public_key_credential_user_entity.cc`:
//!   [`public_key_credential_user_entity`].
//! - `device/fido/authenticator_get_assertion_response.h`,
//!   `device/fido/authenticator_get_assertion_response.cc`:
//!   [`authenticator_get_assertion_response`].
//!
//! [`cbs`] is not a port of a C++ file. It reads the DER data that
//! `attestation_statement_formats.cc` reads with BoringSSL's `CBS` calls.
//!
//! ## Not ported
//!
//! - Logging. The `FIDO_LOG` and `DLOG` calls are left out, as in the other
//!   crates of `device/fido`. Where the C++ logs and then returns, the port
//!   only returns.
//! - `AuthenticatorData::ValidateAuthenticatorDataStateOrCrash` and the other
//!   `CHECK`s are `assert!`s. The `DCHECK`s of `attestation_object.cc` that only
//!   run with `DCHECK_IS_ON()` are left out.
//! - `CBOR` diagnostic output (`cbor::WriteDiagnostic`) of the extensions in
//!   the log message of `DecodeAuthenticatorData`. The message is not ported.
//! - `base::HexEncode` of the rejected extension bytes in the log message.
//! - `cbor::Reader::ErrorCodeToString` in the log message.
//! - The `ECDSA_SIG_from_bytes` check is the `KeyLibrary::ecdsa_sig_from_der`
//!   of `crypto-s2`. The library is supplied by the caller.
//!
//! ## Tests not ported
//!
//! None. `device/fido/attestation_statement_formats_unittest.cc` is ported in
//! full, in [`attestation_statement_formats`]: its five tests have the same
//! names in lower case. The test data is copied from `fido_test_data.h` and the
//! unit test into `src/attestation_statement_formats/tests.rs`, because that
//! header is in no crate.
//!
//! ## Differences from the C++
//!
//! - The C++ class hierarchy `AttestationStatement` is the trait
//!   [`attestation_statement::AttestationStatement`]. Each statement keeps its
//!   own format name. `AsCBOR(const AttestationStatement&)` is
//!   [`attestation_statement::as_cbor`].
//! - Functions that take a `BoringSSL` key or a parsed key take a
//!   [`crypto_s2::keypair::KeyLibrary`] as their first argument. The C++
//!   `crypto::keypair::PublicKey` values are the `crypto_s2` keys of that
//!   library. `PublicKey` is [`public_key::PublicKey`], a plain struct.
//! - Overloaded constructors have different names. For example
//!   `AuthenticatorData::AuthenticatorData(... bool ...)` is
//!   [`authenticator_data::AuthenticatorData::from_flags`], which takes the four
//!   flag booleans as [`authenticator_data::FlagBits`].
//! - `AuthenticatorData::Flag` is [`authenticator_data::Flag`], with values
//!   that are the bits of the flags byte.
//! - `AttestationObject::AAGUID` is [`attestation_object::Aaguid`].
//! - Functions that return `std::unique_ptr` return the value itself.
//! - `AttestedCredentialData::DeleteAaguid` and the other methods of
//!   `AttestedCredentialData` do not need the key library.
//! - `AttestedCredentialData::SerializeAsBytes` appends no key bytes when
//!   there is no public key.
//! - `AttestationObject::ParseForResponseFields` returns `None` if the object
//!   has no attested public key, or if re-encoding the object fails. Neither
//!   happens for an object that was parsed.
//! - `AttestedCredentialData::CreateFromU2fRegisterResponse` ignores the result
//!   of `SpanReader::Skip`, which does not move the reader when the data is
//!   shorter than the offset. The port does the same, so the length byte is then
//!   read from the start of the data.
//! - The DER reader in [`cbs`] reads only single-byte tags. A high-tag-number
//!   element makes the read fail.
//! - `PublicKeyCredentialDescriptor()` has the credential type
//!   `CredentialType::PublicKey`.
//! - `PublicKeyCredentialDescriptor::operator==` and
//!   `PublicKeyCredentialUserEntity::operator==` are `PartialEq`, and compare the
//!   same fields as the C++ code.
//! - `AuthenticatorGetAssertionResponse` keeps its public fields. Its move
//!   constructor and assignment are the Rust moves.

pub mod attestation_object;
pub mod attestation_statement;
pub mod attestation_statement_formats;
pub mod attested_credential_data;
pub mod authenticator_data;
pub mod authenticator_get_assertion_response;
pub mod cmtg_key_response;
pub mod opaque_attestation_statement;
pub mod public_key;
pub mod public_key_credential_descriptor;
pub mod public_key_credential_user_entity;

mod cbs;
