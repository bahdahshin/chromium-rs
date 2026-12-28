// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/merkle_consistency_proof.{h,cc}`.
//!
//! The C++ `std::string` fields hold raw bytes: `log_id` is the binary hash of
//! the log, and each node is a binary hash. They are `Vec<u8>` here.

/// `net::ct::MerkleConsistencyProof`: a consistency proof between two signed
/// tree heads, as in section 2.1.2 of RFC 6962.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MerkleConsistencyProof {
    /// The origin of this proof, the binary log ID.
    pub log_id: Vec<u8>,
    /// The consistency proof nodes.
    pub nodes: Vec<Vec<u8>>,
    /// The size of the older tree.
    pub first_tree_size: u64,
    /// The size of the newer tree.
    pub second_tree_size: u64,
}

impl MerkleConsistencyProof {
    /// The parameter constructor of the C++ class. The arguments are copied.
    pub fn new(log_id: &[u8], proof_nodes: &[Vec<u8>], old_size: u64, new_size: u64) -> Self {
        Self {
            log_id: log_id.to_vec(),
            nodes: proof_nodes.to_vec(),
            first_tree_size: old_size,
            second_tree_size: new_size,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let proof = MerkleConsistencyProof::default();
        assert!(proof.log_id.is_empty());
        assert!(proof.nodes.is_empty());
        assert_eq!(proof.first_tree_size, 0);
        assert_eq!(proof.second_tree_size, 0);
    }

    #[test]
    fn new_copies_the_fields() {
        let log_id = [0x00, 0xff, 0x10];
        let nodes = vec![vec![1, 2], vec![0x80]];
        let proof = MerkleConsistencyProof::new(&log_id, &nodes, 3, 7);
        assert_eq!(proof.log_id, log_id.to_vec());
        assert_eq!(proof.nodes, nodes);
        assert_eq!(proof.first_tree_size, 3);
        assert_eq!(proof.second_tree_size, 7);
    }
}
