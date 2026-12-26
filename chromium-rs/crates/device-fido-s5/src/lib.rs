// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `device/fido` in slice 5: CBOR helpers, the
//! large blob code, the PRF input, the authenticator info and options, the
//! public key credential parameters and relying party entity, the caBLEv2
//! pairing, and the software U2F device.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/cbor_util.h`, `device/fido/cbor_util.cc`: [`cbor_util`]
//! - `device/fido/prf_input.h`, `device/fido/prf_input.cc`: [`prf_input`]
//! - `device/fido/authenticator_supported_options.h`,
//!   `device/fido/authenticator_supported_options.cc`:
//!   [`authenticator_supported_options`]
//! - `device/fido/authenticator_get_info_response.h`,
//!   `device/fido/authenticator_get_info_response.cc`:
//!   [`authenticator_get_info_response`]
//! - `device/fido/large_blob.h`, `device/fido/large_blob.cc`: [`large_blob`]
//! - `device/fido/large_blob_compression.h`,
//!   `device/fido/large_blob_compression.cc`: [`large_blob_compression`]
//! - `device/fido/cable/pairing.h`, `device/fido/cable/pairing.cc`: [`pairing`]
//! - `device/fido/public/public_key_credential_params.h`,
//!   `device/fido/public/public_key_credential_params.cc`:
//!   [`public_key_credential_params`]
//! - `device/fido/public/public_key_credential_rp_entity.h`,
//!   `device/fido/public/public_key_credential_rp_entity.cc`:
//!   [`public_key_credential_rp_entity`]
//! - `device/fido/virtual_u2f_device.h`, `device/fido/virtual_u2f_device.cc`:
//!   [`virtual_u2f_device`], except `VirtualU2fDevice::GetWeakPtr`
//!
//! ## Not ported
//!
//! - `VirtualU2fDevice::GetWeakPtr` returns a weak pointer to `FidoDevice`.
//!   `FidoDevice` is in no crate, so the weak factory is not ported.
//! - The base class `VirtualFidoDevice` (`device/fido/virtual_fido_device.h`
//!   and `.cc`) is in no crate. Its calls are taken as the trait
//!   [`virtual_u2f_device::VirtualFidoBase`], and the state, observers and
//!   registration storage are left to the implementer of that trait.
//! - The APDU framing of `components/apdu/apdu_command.h` and
//!   `components/apdu/apdu_response.h` is in no crate. It is taken as the trait
//!   [`virtual_u2f_device::ApduCodec`].
//! - `components/compression/compression.h` (`compression::Deflate` and
//!   `compression::Inflate`) is in no crate. It is taken as the trait
//!   [`large_blob_compression::Compression`], which the caller implements with
//!   zlib.
//! - The `DataDecoder` of `services/data_decoder/public/cpp/data_decoder.h` is
//!   taken from `services-device-s3`. The crate does not start the service.
//! - The `WebAuthentication.LargeBlob.*` UMA histograms are recorded, but
//!   their bucket layouts are not set. The sink only counts samples.
//!
//! ## Tests not ported
//!
//! - `large_blob_compression_unittest.cc`, `CrossImplementationInterop`: it
//!   checks that zlib output inflates in this crate, and that this crate's
//!   output inflates with zlib, both through the data decoder. It needs zlib on
//!   both sides. zlib is in no crate, and the stand-in format of the other
//!   tests cannot show that two implementations agree.
//!
//! The tests that are ported, and in which file, are: `cbor_util_unittest.cc`
//! in [`cbor_util`]; `large_blob_unittest.cc` in `large_blob_unittest`; five of
//! the six tests of `large_blob_compression_unittest.cc` in
//! `large_blob_compression_unittest`; and `virtual_u2f_device_unittest.cc` in
//! `virtual_u2f_device_unittest`.
//!
//! The two `DataDecoder` tests of `large_blob_compression_unittest.cc` run
//! through the in-process Data Decoder service that `services-device-s3` takes
//! with `set_in_process_service`. This replaces the C++ harness
//! `data_decoder::test::InProcessDataDecoder`, whose implementation file
//! (`services/data_decoder/public/cpp/test_support/in_process_data_decoder.cc`)
//! is in no slice. The service's gzipper uses the stand-in format.
//!
//! `DestroyInsideSimulatePressCallback` runs the same register and sign
//! commands. Its `simulate_press` sets a flag at the point where the C++ test
//! destroys the device. The device is not dropped inside its own method, which
//! Rust does not allow. The test checks the flag, that the register answer is
//! posted, and that the sign answer is `SW_WRONG_DATA`, since the device has no
//! registration.
//!
//! The compression tests use [`large_blob_compression_unittest`]'s
//! `StoredCompression`, a stand-in with a 4-byte length prefix, in place of
//! zlib. Its inflate fails when the length does not match the data. They test
//! this crate's logic and its UMA samples, not zlib's bit stream.
//!
//! ## Differences from the C++
//!
//! - Hashing takes the primitives as `&dyn Primitives`, and AEAD takes an
//!   [`crypto_s2::aead::AeadLibrary`], as the other crates do. The C++
//!   functions call BoringSSL directly.
//! - Random bytes come from a `&dyn SecureRandom`.
//! - `Pairing::parse` takes the `Crypto` trait for the signature check, since
//!   the C++ `VerifyPairingSignature` calls BoringSSL.
//! - `CHECK` is an `assert!`, and the functions say so in `# Panics`. `DCHECK`
//!   is a `debug_assert!`.
//! - `LargeBlobsRequest::set_pin_param` panics for a read request. C++ only
//!   has a `DCHECK` for this.
//! - `AuthenticatorGetInfoResponse::encode_to_cbor` panics if the map does not
//!   encode.
//! - The attestation key check of `DoRegister` (`CHECK(key && key->IsEc())`)
//!   is not in this file. The implementer of [`virtual_u2f_device::VirtualFidoBase`]
//!   must make it in `sign_with_attestation_key`.
//! - `LargeBlobArrayFragment` is `Clone`, which the C++ type is not.
//! - The CBOR maps are [`components_cbor_s1::values::MapValue`], which keeps
//!   keys sorted, as the C++ `flat_map` does. Its `insert` keeps an existing
//!   key, as `emplace` does.
//! - The offsets and lengths of a large blob request are stored as `i64`, and
//!   the offset is narrowed to `u32` for the PIN auth data, as the C++ implicit
//!   conversions do.
//! - The UMA histograms go to a per-thread sink, returned by
//!   [`large_blob_compression::uma_histograms`], in place of the global recorder.

pub mod authenticator_get_info_response;
pub mod authenticator_supported_options;
pub mod cbor_util;
pub mod large_blob;
pub mod large_blob_compression;
pub mod pairing;
pub mod prf_input;
pub mod public_key_credential_params;
pub mod public_key_credential_rp_entity;
pub mod virtual_u2f_device;

#[cfg(test)]
mod large_blob_compression_unittest;
#[cfg(test)]
mod large_blob_unittest;
#[cfg(test)]
mod virtual_u2f_device_unittest;
