// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of two files of Chromium's `device/fido`: the metadata of a
//! discoverable credential, and the virtual authenticator.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/discoverable_credential_metadata.h`,
//!   `device/fido/discoverable_credential_metadata.cc`:
//!   [`discoverable_credential_metadata`].
//! - `device/fido/virtual_fido_device.h`, `device/fido/virtual_fido_device.cc`:
//!   [`virtual_fido_device`].
//!
//! ## Not ported
//!
//! - `VirtualFidoDevice` does not implement the trait
//!   `device_fido_s8::fido_device::FidoDevice`. The C++ class is one, and its
//!   own `GetId`, `TryWink` and `DeviceTransport` are inherent methods here:
//!   [`virtual_fido_device::VirtualFidoDevice::get_id`],
//!   [`virtual_fido_device::VirtualFidoDevice::try_wink`] and
//!   [`virtual_fido_device::VirtualFidoDevice::device_transport`]. The C++
//!   `FidoDevice` state (`state_`, `supported_protocol_` and the others) is not
//!   kept by this type.
//! - `DeviceTransact` and `Cancel` are pure virtual in C++ too, and this slice
//!   does not define them.
//! - The `DCHECK` and logging calls (`DVLOG`, `DLOG`) are left out.
//! - `base::WeakPtr` (`GetWeakPtr`) in `SimulatePress`. `simulate_press` takes
//!   `&self`, so the device cannot be destroyed while it runs.
//!
//! ## Tests not ported
//!
//! The C++ files have no unit tests of their own. The tests in this crate were
//! written from the C++ code, and cover:
//!
//! - the attestation key algorithms and the `InvalidForTesting` key
//!   ([`virtual_fido_device::PrivateKey`]);
//! - the transport bits of the attestation certificate extension, the
//!   extension order and the subject name
//!   ([`virtual_fido_device::VirtualFidoDevice::generate_attestation_certificate`]);
//! - the registrations: lookup, erase, counts, the resident limit, the order of
//!   `get_all_registrations`, the dummy RP IDs of `store_new_key` and the
//!   creation order seen by observers ([`virtual_fido_device::State`]);
//! - the device ID, `simulate_press` and `try_wink`.
//!
//! The key library of these tests is a fake, `FakeKeys`, which is not
//! BoringSSL. Its signatures and keys are not real, so the tests check only the
//! structure and the order of the calls.
//!
//! ## Differences from the C++
//!
//! - The key operations of `crypto::keypair`, `crypto::sign`, `crypto::cose`,
//!   and `net::x509_util::CreateSelfSignedCert` are the trait
//!   [`virtual_fido_device::VirtualKeys`]. The key type `K` is a type
//!   parameter of [`virtual_fido_device::State`], [`virtual_fido_device::PrivateKey`],
//!   [`virtual_fido_device::RegistrationData`] and
//!   [`virtual_fido_device::VirtualFidoDevice`]. `K` is the key of the real
//!   library. Its `PrivateKey` keeps a `K`, and `sign` and the public-key
//!   functions take the trait. The C++ `PrivateKey::Sign` matches the algorithm
//!   to a key library call, which is the `kind` argument here.
//! - The SHA-256 hashes are `crypto_s1::hash::sha256` on a `&dyn Primitives`.
//!   The random bytes are `crypto_s1::random::rand_bytes` on a
//!   `&dyn SecureRandom`, for the device ID and the large-blob keys. The
//!   `base::Time::Now()` of the attestation certificate is a `&dyn Clock`.
//! - Large-blob functions take the AEAD of `crypto_s2::aead::AeadLibrary` as a
//!   type parameter `L`, and `LargeBlobData::encrypt` takes the random source.
//! - The C++ `State` is shared through `scoped_refptr`. It is an
//!   `Rc<RefCell<State<K>>>`. [`virtual_fido_device::VirtualFidoDevice::mutable_state`]
//!   returns a `RefMut`, and `find_registration_data` returns one too, so a
//!   caller that holds one must drop it before it uses the device again.
//! - `store_new_key` notifies the observers while the state is borrowed for
//!   reading. An observer may use `get_id`, `device_transport` and
//!   `new_reference_to_state`. A call to `mutable_state` or
//!   `find_registration_data` from an observer panics, where the C++ would
//!   only read the state. `Credential` is a pair of shared references.
//! - `State::get_all_registrations` gives shared references, where C++ gives
//!   mutable pointers, because the callers of this port read them.
//! - `NOTREACHED` cases of C++ do not abort here. `GenerateKeyForAlgorithm`
//!   and `PrivateKey::new` make no key for Es512, `PrivateKey::sign` returns no
//!   bytes for it, and `generate_attestation_certificate` returns `None` for the
//!   DeprecatedAoa transport.
//! - `PrivateKey::get_public_key` returns `None` when there is no key, and
//!   when the CBOR encoding fails.
//! - `PrivateKey::from_pkcs8` takes the key kinds that `VirtualKeys::key_kind`
//!   reports, so P-521 keys are not accepted, as in C++.
//! - The `CHECK` calls of C++ are `assert!` calls with a `# Panics` note:
//!   `get_x962_public_key`, `inject_registration`, `store_new_key`.
//! - `std::map` with `std::less<>` on spans is `BTreeMap` with `Vec<u8>` keys.
//!   Its order is the same.
//! - The counters of `next_creation_order` wrap, where a `u64` would not
//!   overflow in practice.

pub mod discoverable_credential_metadata;
pub mod virtual_fido_device;
