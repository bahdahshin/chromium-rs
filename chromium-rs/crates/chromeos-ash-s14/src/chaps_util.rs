// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/chaps_util/chaps_util.h`.

/// `chromeos::ChapsUtil`: operations on the chapsd daemon that work with NSS.
///
/// The NSS types of the C++ signature are associated types here, because NSS
/// is not in any crate: `Slot` is `PK11SlotInfo`, and `PublicKey` and
/// `PrivateKey` are `crypto::ScopedSECKEYPublicKey` and
/// `crypto::ScopedSECKEYPrivateKey`. The caller picks them.
pub trait ChapsUtil {
    /// `PK11SlotInfo`. The C++ pointer is passed by reference.
    type Slot: ?Sized;
    /// The output of `crypto::ScopedSECKEYPublicKey`.
    type PublicKey;
    /// The output of `crypto::ScopedSECKEYPrivateKey`.
    type PrivateKey;

    /// `ChapsUtil::GenerateSoftwareBackedRSAKey`.
    ///
    /// Generates a new software-backed RSA key pair of size `num_bits` in
    /// `slot`. Returns `true` on success and `false` on failure. The generated
    /// key has a CKA_ID on both the public and private key objects, which lets
    /// NSS work with it.
    ///
    /// This is an expensive, blocking operation, and it may run only on a
    /// worker thread.
    fn generate_software_backed_rsa_key(
        &self,
        slot: &Self::Slot,
        num_bits: u16,
        out_public_key: &mut Self::PublicKey,
        out_private_key: &mut Self::PrivateKey,
    ) -> bool;
}

// `ChapsUtil::Create` and `ChapsUtil::SetFactoryForTesting` are not ported.
// `Create` falls back to `ChapsUtilImpl`, which is in `chaps_util_impl.h`, and
// that header is in no crate. The factory is a process-wide callback, and it
// is typed by the implementation types of the caller, so it has no place in
// this crate without them.
