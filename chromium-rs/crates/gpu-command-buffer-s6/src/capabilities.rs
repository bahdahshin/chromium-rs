// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Capability strings: space-separated lists of keys. Ports
//! `remoting/base/capabilities.{h,cc}`.
//!
//! The C++ takes `std::string`, which may hold any bytes, so these functions
//! take byte slices and return bytes.

/// Splits `capabilities` at spaces. Empty pieces are dropped, and other bytes
/// (including tabs) are kept, as `SplitStringPiece` with `SPLIT_WANT_NONEMPTY`.
fn split(capabilities: &[u8]) -> impl Iterator<Item = &[u8]> {
    capabilities
        .split(|&byte| byte == b' ')
        .filter(|piece| !piece.is_empty())
}

/// Returns true if `capabilities` contain the capability `key`.
pub fn has_capability(capabilities: &[u8], key: &[u8]) -> bool {
    split(capabilities).any(|capability| capability == key)
}

/// Returns the capabilities contained in both `client_capabilities` and
/// `host_capabilities`, joined with spaces, in sorted order.
///
/// As `std::set_intersection`, a capability that appears more than once in
/// both lists appears the smaller number of times in the result.
pub fn intersect_capabilities(client_capabilities: &[u8], host_capabilities: &[u8]) -> Vec<u8> {
    let mut client_caps: Vec<&[u8]> = split(client_capabilities).collect();
    client_caps.sort_unstable();
    let mut host_caps: Vec<&[u8]> = split(host_capabilities).collect();
    host_caps.sort_unstable();

    let mut result: Vec<&[u8]> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while let (Some(left), Some(right)) = (client_caps.get(i), host_caps.get(j)) {
        match left.cmp(right) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                result.push(left);
                i += 1;
                j += 1;
            }
        }
    }

    result.join(&b' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All the orders of `items`, as `std::next_permutation` gives them,
    /// starting with the sorted order.
    fn permutations(items: &[&str]) -> Vec<String> {
        let mut items: Vec<&str> = items.to_vec();
        items.sort_unstable();
        let mut result = Vec::new();
        loop {
            result.push(items.join(" "));
            // Next lexicographic permutation.
            let Some(pivot) = (1..items.len()).rev().find(|&k| items[k - 1] < items[k]) else {
                break;
            };
            let swap_with = (pivot..items.len())
                .rev()
                .find(|&k| items[k] > items[pivot - 1]);
            let Some(swap_with) = swap_with else { break };
            items.swap(pivot - 1, swap_with);
            items[pivot..].reverse();
        }
        result
    }

    /// The capabilities of `text`, split at single spaces, as the C++ test does.
    fn words(text: &str) -> Vec<&str> {
        text.split(' ').filter(|piece| !piece.is_empty()).collect()
    }

    #[test]
    fn empty() {
        // Expect that nothing can be found in an empty set.
        assert!(!has_capability(b"", b"a"));
        assert!(!has_capability(b" ", b"a"));
        assert!(!has_capability(b"  ", b"a"));

        // Expect that nothing can be found in an empty set, event when the key
        // is empty.
        assert!(!has_capability(b"", b""));
        assert!(!has_capability(b" ", b""));
        assert!(!has_capability(b"  ", b""));
    }

    #[test]
    fn has_capability_test() {
        let data: [(&str, &str, bool); 14] = [
            ("", "", false),
            ("a", "", false),
            ("a", "a", true),
            ("a a", "", false),
            ("a a", "a", true),
            ("a a", "z", false),
            ("a b", "", false),
            ("a b", "a", true),
            ("a b", "b", true),
            ("a b", "z", false),
            ("a b c", "", false),
            ("a b c", "a", true),
            ("a b c", "b", true),
            ("a b c", "z", false),
        ];
        // Verify that HasCapability(capabilities, key) returns result, for
        // every order of the capabilities.
        for (capabilities, key, result) in data {
            for order in permutations(&words(capabilities)) {
                assert_eq!(has_capability(order.as_bytes(), key.as_bytes()), result);
            }
        }
    }

    #[test]
    fn intersect() {
        assert_eq!(intersect_capabilities(b"a", b"a"), b"a");

        let data: [(&str, &str, &str); 13] = [
            ("", "", ""),
            ("a", "", ""),
            ("a", "a", "a"),
            ("a", "b", ""),
            ("a b", "", ""),
            ("a b", "a", "a"),
            ("a b", "b", "b"),
            ("a b", "z", ""),
            ("a b c", "a", "a"),
            ("a b c", "b", "b"),
            ("a b c", "a b", "a b"),
            ("a b c", "b a", "a b"),
            ("a b c", "z", ""),
        ];
        // Verify that the intersection of right with all permutations of left
        // yields result.
        for (left, right, result) in data {
            for order in permutations(&words(left)) {
                assert_eq!(
                    intersect_capabilities(order.as_bytes(), right.as_bytes()),
                    result.as_bytes()
                );
            }
        }
    }

    #[test]
    fn duplicates_keep_the_smaller_count() {
        assert_eq!(intersect_capabilities(b"a a b", b"a b b a"), b"a a b");
        assert_eq!(intersect_capabilities(b"a", b"a a"), b"a");
    }

    #[test]
    fn non_utf8_bytes_are_kept() {
        let left = [0xffu8, b' ', 0x80];
        assert!(has_capability(&left, &[0x80]));
        assert_eq!(
            intersect_capabilities(&left, &[0x80, b' ', 0xff]),
            [0x80, b' ', 0xff]
        );
    }
}
