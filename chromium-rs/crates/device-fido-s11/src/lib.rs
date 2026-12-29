// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `device/fido` files in the cable and enclave areas.
//!
//! C++ files covered:
//!
//! - `device/fido/cable/v2_authenticator.{h,cc}`: [`cable_v2_authenticator`].
//! - `device/fido/enclave/attestation.{h,cc}`: [`enclave_attestation`].
//! - `device/fido/u2f_command_constructor.{h,cc}`: [`u2f_command_constructor`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `Platform` class of `v2_authenticator.h`, and its `BLEAdvert`. The
//!   processors return [`cable_v2_authenticator::Output`] values, and the
//!   caller makes the platform calls. There is no trait.
//! - Mojo and the network. `TunnelTransport::StartWebSocket` (the Mojo
//!   `CreateWebSocket` call and its handle setup) and the 250ms delayed start.
//!   `start_reading` returns the URL to open, and the caller opens it with the
//!   `fido.cable` subprotocol. The WebSocket state machine is in
//!   `device-fido-cable-3`.
//! - The `Transaction` and `Transport` base classes. Ownership is the
//!   caller's, as the processors and the tunnel transport are plain structs.
//! - The `kTrafficAnnotation` network annotation and the logging calls
//!   (`FIDO_LOG`).
//! - The `cbor::WriteDiagnostic` debug log of incoming CTAP messages.
//! - The `Transact*Deprecated` functions do not take a Mojo `NetworkContext`.
//!   They are the same as their non-deprecated versions.
//!
//! ## Tests not ported
//!
//! - `attestation_unittest.cc` has the two tests `Basic` and `DontCrash`. Both
//!   are ported in `enclave_attestation_tests.rs`. They use a fake key library
//!   and a recording verifier. No ECDSA or RSA-PSS verification exists in the
//!   tree that the tests could use, so the recording verifier accepts every
//!   signature. The `Basic` test checks the parsed fields, the order of the
//!   signature checks, and the result. It does not check that the signatures
//!   verify. `each_signature_check_can_fail` checks that each check can fail.
//! - `u2f_command_constructor_unittest.cc` has ten tests. All ten are ported.
//! - There is no unit test for `v2_authenticator.cc` in this slice. Its Rust
//!   tests cover only the pure helpers: the `getInfo` response, the feature
//!   list order and the padding target.
//!
//! ## Differences from the C++
//!
//! - Crypto and randomness are traits. The primitives, the key library and the
//!   secure random source are arguments, not globals: `crypto_s1::primitives`,
//!   `crypto_s2::keypair::KeyLibrary`, `device_fido_cable_3::traits::Crypto`
//!   and `third_party_api::crypto::SecureRandom`. The feature list of
//!   `u2f_command_constructor` is also an argument.
//! - `enclave_attestation`: a C++ `CHECK` failure in `EC_KEYFromCOSE` is
//!   returned as an error. The DER and CBS rules of BoringSSL (the INTEGER
//!   rules of `ECDSA_SIG_parse` and `CBS_get_asn1_uint64`, and the BIT STRING
//!   rule of `der::Parser`) are written from the author's knowledge of
//!   BoringSSL. BoringSSL's source is not in the tree, so they are not compared
//!   with it. `parse_attestation_report` is added: the C++ copies the report
//!   bytes into the packed struct, and the Rust reads each field from the AMD
//!   layout, with the same size of 1184 bytes. An RSA verifier `Error` is
//!   reported as `EVP_DigestVerifyInit failed`, where the C++ reports a failed
//!   padding setup as `EVP_PKEY_CTX_set_rsa_padding failed`.
//! - `enclave_attestation`, `EC_KEYFromX962`: the C++ `EC_POINT_oct2point` may
//!   accept the one-byte point-at-infinity encoding `0x00`. This is not
//!   verified, because the BoringSSL source is not in the tree. If it does, the
//!   C++ builds the key and fails later, in a signature check. The
//!   [`KeyLibrary`](crypto_s2::keypair::KeyLibrary) trait cannot build a point
//!   at infinity, so the Rust rejects `0x00` at parse time with `Failed to
//!   parse public key`. The error text and the order of the checks may then
//!   differ for this input. Either way the attestation is rejected.
//! - `v2_authenticator`: a sans-IO design. The C++ callbacks
//!   (`base::OnceCallback`, `base::RepeatingCallback`) and the `WeakPtr`
//!   bindings become returned values. `TunnelTransport` returns
//!   `TunnelOutput`s from `on_adapter_event` and `write` returns the frame to
//!   send. Processors return `Output`s, and the CTAP responses come back through
//!   `on_make_credential_response` and `on_get_assertion_response`. The
//!   platform callback must not run inside the call that started it.
//! - `v2_authenticator`: a C++ `DCHECK` or `CHECK` becomes a returned value.
//!   `DigitalIdentityProcessor` ignores updates after completion where the
//!   C++ `CHECK`s. A `TunnelTransport` in an unexpected state ignores the frame
//!   instead of hitting `NOTREACHED`. An EID that cannot be encrypted, or a
//!   pairing signature that cannot be made, is reported as `InternalError` or
//!   left out.
//! - `v2_authenticator`: `TunnelTransport` takes a `Crypto`, a `NoiseState` and
//!   a `SecureRandom` as type parameters. The C++ `eid::Components` uses the
//!   `tunnel_server_domain` of `cable-3`, so `TUNNEL_SERVER` is converted with
//!   `to_known_domain_id`.
//! - `v2_authenticator`: the CBOR values are `components_cbor_s1::Value`, not
//!   the `CborValue` of `cable-3`, because `cable-3` has no arrays.

pub mod cable_v2_authenticator;
pub mod enclave_attestation;
pub mod u2f_command_constructor;
