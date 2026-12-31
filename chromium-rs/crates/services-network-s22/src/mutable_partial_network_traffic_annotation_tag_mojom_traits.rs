// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/mutable_partial_network_traffic_annotation_tag_mojom_traits.h`.
//!
//! The C++ sends the completing id only in builds where `NDEBUG` is not set,
//! and sends -1 otherwise. Here the same choice is made with
//! `debug_assertions`.

use net_log_s1::network_traffic_annotation::MutablePartialNetworkTrafficAnnotationTag;

/// The value that the C++ sends for `completing_id_hash_code` in release builds.
const RELEASE_COMPLETING_ID_HASH_CODE: i32 = -1;

/// `unique_id_hash_code`.
pub fn unique_id_hash_code(tag: &MutablePartialNetworkTrafficAnnotationTag) -> i32 {
    tag.unique_id_hash_code
}

/// `completing_id_hash_code`: the value, or -1 in release builds.
pub fn completing_id_hash_code(tag: &MutablePartialNetworkTrafficAnnotationTag) -> i32 {
    if cfg!(debug_assertions) {
        tag.completing_id_hash_code
    } else {
        RELEASE_COMPLETING_ID_HASH_CODE
    }
}

/// `Read`: the tag from the wire values. The completing id is read only in
/// builds where it is sent; in others it stays 0, the default of the struct.
pub fn read(
    unique_id_hash_code: i32,
    completing_id_hash_code: i32,
) -> MutablePartialNetworkTrafficAnnotationTag {
    let mut out = MutablePartialNetworkTrafficAnnotationTag {
        unique_id_hash_code,
        completing_id_hash_code: 0,
    };
    if cfg!(debug_assertions) {
        out.completing_id_hash_code = completing_id_hash_code;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_test() {
        let original = read(1, 2);
        let copy = read(
            unique_id_hash_code(&original),
            completing_id_hash_code(&original),
        );
        assert_eq!(copy.unique_id_hash_code, 1);
        if cfg!(debug_assertions) {
            assert_eq!(copy.completing_id_hash_code, 2);
        }
    }
}
