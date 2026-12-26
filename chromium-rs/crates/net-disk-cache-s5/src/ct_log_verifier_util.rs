// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ct_log_verifier_util.h` and `.cc`.
//!
//! SHA-256 comes from the caller, as a [`Primitives`] implementation, because
//! the C++ uses BoringSSL.

use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;

/// `net::ct::internal::HashNodes`: the hash of an internal Merkle tree node,
/// which is `SHA-256(0x01 || lh || rh)`. The inputs and the result are bytes.
pub fn hash_nodes(primitives: &dyn Primitives, lh: &[u8], rh: &[u8]) -> Vec<u8> {
    const TAG: [u8; 1] = [0x01];
    let mut data = Vec::with_capacity(TAG.len() + lh.len() + rh.len());
    data.extend_from_slice(&TAG);
    data.extend_from_slice(lh);
    data.extend_from_slice(rh);
    sha256(primitives, &data).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    #[test]
    fn hash_nodes_is_sha256_of_tag_and_children() {
        let p = ReferencePrimitives;
        let lh = [0xAAu8; 32];
        let rh = [0xBBu8; 32];
        let mut expected_input = vec![0x01u8];
        expected_input.extend_from_slice(&lh);
        expected_input.extend_from_slice(&rh);
        assert_eq!(
            sha256(&p, &expected_input).to_vec(),
            hash_nodes(&p, &lh, &rh)
        );
        assert_eq!(32, hash_nodes(&p, &lh, &rh).len());
    }
}
