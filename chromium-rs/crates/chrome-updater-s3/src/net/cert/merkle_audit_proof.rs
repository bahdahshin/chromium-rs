// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/merkle_audit_proof.h` and `merkle_audit_proof.cc`.

/// `net::ct::CalculateAuditPathLength`: the number of nodes in the audit path
/// of a leaf (RFC 6962, section 2.1.1).
///
/// # Panics
///
/// Panics if `leaf_index` is not less than `tree_size`, as the `CHECK_LT` in
/// C++ does.
pub fn calculate_audit_path_length(leaf_index: u64, tree_size: u64) -> u64 {
    assert!(leaf_index < tree_size, "leaf_index < tree_size");
    let mut length = 0;
    let mut index = leaf_index;
    let mut last_node = tree_size - 1;
    while last_node != 0 {
        if !index.is_multiple_of(2) || index != last_node {
            length += 1;
        }
        index /= 2;
        last_node /= 2;
    }
    length
}

/// `net::ct::MerkleAuditProof`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MerkleAuditProof {
    /// Index of the tree leaf in the log.
    pub leaf_index: u64,
    /// The proof works only in conjunction with an STH for this tree size.
    pub tree_size: u64,
    /// Audit path nodes. Each node is a binary hash, so it is bytes and not
    /// text.
    pub nodes: Vec<Vec<u8>>,
}

impl MerkleAuditProof {
    /// The constructor with all fields.
    pub fn new(leaf_index: u64, tree_size: u64, audit_path: Vec<Vec<u8>>) -> Self {
        Self {
            leaf_index,
            tree_size,
            nodes: audit_path,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_audit_path_length_correctly() {
        // Test all leaves up to a tree size of 4:
        assert_eq!(0, calculate_audit_path_length(0, 1));
        assert_eq!(1, calculate_audit_path_length(0, 2));
        assert_eq!(1, calculate_audit_path_length(1, 2));
        assert_eq!(2, calculate_audit_path_length(0, 3));
        assert_eq!(2, calculate_audit_path_length(1, 3));
        assert_eq!(1, calculate_audit_path_length(2, 3));
        assert_eq!(2, calculate_audit_path_length(0, 4));
        assert_eq!(2, calculate_audit_path_length(1, 4));
        assert_eq!(2, calculate_audit_path_length(2, 4));
        assert_eq!(2, calculate_audit_path_length(3, 4));
        // Boundary cases for a larger tree size:
        assert_eq!(9, calculate_audit_path_length(0, 257));
        assert_eq!(9, calculate_audit_path_length(255, 257));
        assert_eq!(1, calculate_audit_path_length(256, 257));
        // Example from CT over DNS draft RFC:
        assert_eq!(20, calculate_audit_path_length(123456, 999999));
        // Test data from the Python merkle_test of certificate-transparency.
        assert_eq!(22, calculate_audit_path_length(848049, 3630887));
    }

    #[test]
    #[should_panic(expected = "leaf_index < tree_size")]
    fn dies_if_leaf_index_is_greater_than_or_equal_to_tree_size_0_0() {
        calculate_audit_path_length(0, 0);
    }

    #[test]
    #[should_panic(expected = "leaf_index < tree_size")]
    fn dies_if_leaf_index_is_greater_than_or_equal_to_tree_size_10_10() {
        calculate_audit_path_length(10, 10);
    }

    #[test]
    #[should_panic(expected = "leaf_index < tree_size")]
    fn dies_if_leaf_index_is_greater_than_or_equal_to_tree_size_11_10() {
        calculate_audit_path_length(11, 10);
    }

    #[test]
    fn constructor_keeps_fields() {
        let proof = MerkleAuditProof::new(3, 5, vec![vec![1, 0xff]]);
        assert_eq!(proof.leaf_index, 3);
        assert_eq!(proof.tree_size, 5);
        assert_eq!(proof.nodes, vec![vec![1, 0xff]]);
        assert_eq!(MerkleAuditProof::default().tree_size, 0);
    }
}
