// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/content_hash_tree.{h,cc}`.
//!
//! `ComputeTreeHashRoot` hashes the leaves in groups of `branch_factor`, level
//! by level, until one hash is left.
//!
//! Differences from the C++: the SHA-256 comes from the caller as a
//! [`Primitives`] implementation, since this crate has no hash of its own. The
//! hashes are `Vec<u8>`, as the C++ strings hold bytes.

use crypto_s1::hash::{sha256, SHA256_SIZE};
use crypto_s1::primitives::Primitives;

/// `ComputeTreeHashRoot`: the root of the hash tree over `leaf_hashes`, where
/// each parent is the SHA-256 of up to `branch_factor` children. Returns an
/// empty value when there are no leaves or when `branch_factor` is less than 2.
pub fn compute_tree_hash_root(
    primitives: &dyn Primitives,
    leaf_hashes: &[Vec<u8>],
    branch_factor: i32,
) -> Vec<u8> {
    let branch = match usize::try_from(branch_factor) {
        Ok(branch) if branch >= 2 => branch,
        _ => return Vec::new(),
    };
    if leaf_hashes.is_empty() {
        return Vec::new();
    }

    // The nodes of the level that is operated on. The first level is the
    // leaves, and the later levels are owned here.
    let mut current_nodes: Option<Vec<Vec<u8>>> = None;
    loop {
        let current: &[Vec<u8>] = current_nodes.as_deref().unwrap_or(leaf_hashes);
        if current.len() <= 1 {
            break;
        }
        let mut parent_nodes: Vec<Vec<u8>> = Vec::with_capacity(current.len().div_ceil(branch));
        for group in current.chunks(branch) {
            let mut input = Vec::with_capacity(group.len() * SHA256_SIZE);
            for node in group {
                debug_assert_eq!(node.len(), SHA256_SIZE);
                input.extend_from_slice(node);
            }
            parent_nodes.push(sha256(primitives, &input).to_vec());
        }
        current_nodes = Some(parent_nodes);
    }

    let current: &[Vec<u8>] = current_nodes.as_deref().unwrap_or(leaf_hashes);
    debug_assert_eq!(1, current.len());
    current.first().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    /// `FakeSignatureWithSeed`: the SHA-256 of `3 * seed` bytes.
    fn fake_signature_with_seed(primitives: &dyn Primitives, seed: i32) -> Vec<u8> {
        let input: Vec<u8> = (0..seed * 3)
            .map(|i| (((i + 19) * seed).rem_euclid(256)) as u8)
            .collect();
        sha256(primitives, &input).to_vec()
    }

    fn concat(parts: &[&[u8]]) -> Vec<u8> {
        parts.iter().flat_map(|part| part.iter().copied()).collect()
    }

    #[test]
    fn hash_tree_basics() {
        let primitives = ReferencePrimitives;
        let mut nodes: Vec<Vec<u8>> = Vec::new();

        // Empty array.
        assert_eq!(
            Vec::<u8>::new(),
            compute_tree_hash_root(&primitives, &nodes, 16)
        );

        // One node.
        let node1 = fake_signature_with_seed(&primitives, 1);
        nodes.push(node1.clone());
        assert_eq!(node1, compute_tree_hash_root(&primitives, &nodes, 16));

        // Two nodes.
        let node2 = fake_signature_with_seed(&primitives, 2);
        nodes.push(node2.clone());
        let expected = sha256(&primitives, &concat(&[&node1, &node2])).to_vec();
        assert_eq!(expected, compute_tree_hash_root(&primitives, &nodes, 16));
    }

    #[test]
    fn hash_tree_multiple_levels() {
        let primitives = ReferencePrimitives;
        let nodes: Vec<Vec<u8>> = (0..3)
            .map(|i| fake_signature_with_seed(&primitives, i))
            .collect();

        // With a branch factor of at least 3, the root is the hash of all 3
        // concatenated together: 4 in the diagram
        //   4
        // 1 2 3
        let expected = sha256(&primitives, &concat(&[&nodes[0], &nodes[1], &nodes[2]])).to_vec();
        assert_eq!(expected, compute_tree_hash_root(&primitives, &nodes, 4));

        // With a branch factor of 2:
        //   6
        //  4 5
        // 1 2 3
        // where 4 is the hash of 1 and 2, 5 is the hash of 3, and 6 is the
        // hash of 4 and 5.
        let hash_of_first_2 = sha256(&primitives, &concat(&[&nodes[0], &nodes[1]])).to_vec();
        let hash_of_third = sha256(&primitives, &nodes[2]).to_vec();
        let expected = sha256(&primitives, &concat(&[&hash_of_first_2, &hash_of_third])).to_vec();
        assert_eq!(expected, compute_tree_hash_root(&primitives, &nodes, 2));
    }

    #[test]
    fn branch_factor_below_two_gives_nothing() {
        let primitives = ReferencePrimitives;
        let nodes = vec![fake_signature_with_seed(&primitives, 1)];
        assert_eq!(
            Vec::<u8>::new(),
            compute_tree_hash_root(&primitives, &nodes, 1)
        );
        assert_eq!(
            Vec::<u8>::new(),
            compute_tree_hash_root(&primitives, &nodes, 0)
        );
    }
}
