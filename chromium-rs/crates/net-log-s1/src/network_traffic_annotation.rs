// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/traffic_annotation/network_traffic_annotation.h`.
//!
//! An annotation is identified by a hash of its name. The C++ computes it at
//! compile time, and so does this port: the hash functions are `const`.
//!
//! The C++ keeps the completing id of a partial annotation only in debug
//! builds. Here it is always kept, and only the checks that use it are debug
//! checks.
//!
//! The macros `NO_TRAFFIC_ANNOTATION_YET` and `TRAFFIC_ANNOTATION_WITHOUT_PROTO`
//! are defined only on systems other than Linux and ChromeOS, so they are not
//! ported. `MISSING_TRAFFIC_ANNOTATION` is ported as a macro.

/// The internal helpers of the C++ `net::internal` namespace.
pub mod internal {
    /// `ComputeAnnotationHash`: the hash of a name. The bytes are added as
    /// signed `char`s, as on x86 Linux, and the arithmetic is `uint32_t`.
    pub const fn compute_annotation_hash(text: &str) -> i32 {
        let mut bytes = text.as_bytes();
        let mut ret: u32 = 0;
        while let [byte, rest @ ..] = bytes {
            let c = *byte as i8 as i32 as u32;
            ret = ret.wrapping_mul(31).wrapping_add(c) % 138_003_713;
            bytes = rest;
        }
        ret as i32
    }

    /// `TRAFFIC_ANNOTATION_UNINITIALIZED`.
    pub const TRAFFIC_ANNOTATION_UNINITIALIZED: i32 = -1;
    /// `TEST_PARTIAL_HASH`.
    pub const TEST_PARTIAL_HASH: i32 = compute_annotation_hash("test_partial");
    /// `UNDEFINED_HASH`.
    pub const UNDEFINED_HASH: i32 = compute_annotation_hash("undefined");
}

use internal::{compute_annotation_hash, TRAFFIC_ANNOTATION_UNINITIALIZED};

/// `StringLiteralToHash`: a name, with its hash. It is made from a string
/// literal, as the C++ consteval constructor is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringLiteralToHash {
    pub hash_value: i32,
}

impl StringLiteralToHash {
    /// The hash of `literal`.
    pub const fn new(literal: &str) -> Self {
        Self {
            hash_value: compute_annotation_hash(literal),
        }
    }
}

/// `NetworkTrafficAnnotationTag`: a complete annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkTrafficAnnotationTag {
    pub unique_id_hash_code: i32,
}

impl NetworkTrafficAnnotationTag {
    /// The C++ private constructor.
    const fn new(unique_id_hash_code: i32) -> Self {
        Self {
            unique_id_hash_code,
        }
    }

    /// `NotReached`. It is never called, and reaching it is a bug.
    pub fn not_reached() -> Self {
        unreachable!("NetworkTrafficAnnotationTag::NotReached is never called")
    }
}

/// `PartialNetworkTrafficAnnotationTag`: an annotation whose completing part is
/// given later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartialNetworkTrafficAnnotationTag {
    pub unique_id_hash_code: i32,
    pub completing_id_hash_code: i32,
}

impl PartialNetworkTrafficAnnotationTag {
    /// The C++ private constructor.
    const fn new(unique_id_hash_code: i32, completing_id_hash_code: i32) -> Self {
        Self {
            unique_id_hash_code,
            completing_id_hash_code,
        }
    }
}

/// `DefineNetworkTrafficAnnotation`. The C++ `proto` argument is unused here.
pub const fn define_network_traffic_annotation(
    unique_id: StringLiteralToHash,
    _proto: &str,
) -> NetworkTrafficAnnotationTag {
    NetworkTrafficAnnotationTag::new(unique_id.hash_value)
}

/// `DefinePartialNetworkTrafficAnnotation`.
pub const fn define_partial_network_traffic_annotation(
    unique_id: StringLiteralToHash,
    completing_id: StringLiteralToHash,
    _proto: &str,
) -> PartialNetworkTrafficAnnotationTag {
    PartialNetworkTrafficAnnotationTag::new(unique_id.hash_value, completing_id.hash_value)
}

/// `CompleteNetworkTrafficAnnotation`. The completing id is checked in debug
/// builds.
pub fn complete_network_traffic_annotation(
    unique_id: StringLiteralToHash,
    partial_annotation: &PartialNetworkTrafficAnnotationTag,
    _proto: &str,
) -> NetworkTrafficAnnotationTag {
    debug_assert!(
        partial_annotation.completing_id_hash_code == unique_id.hash_value
            || partial_annotation.unique_id_hash_code == internal::TEST_PARTIAL_HASH
            || partial_annotation.unique_id_hash_code == internal::UNDEFINED_HASH
    );
    NetworkTrafficAnnotationTag::new(partial_annotation.unique_id_hash_code)
}

/// `BranchedCompleteNetworkTrafficAnnotation`. The group id is checked in debug
/// builds.
pub const fn branched_complete_network_traffic_annotation(
    unique_id: StringLiteralToHash,
    group_id: StringLiteralToHash,
    partial_annotation: &PartialNetworkTrafficAnnotationTag,
    _proto: &str,
) -> NetworkTrafficAnnotationTag {
    debug_assert!(
        partial_annotation.completing_id_hash_code == group_id.hash_value
            || partial_annotation.unique_id_hash_code == internal::TEST_PARTIAL_HASH
            || partial_annotation.unique_id_hash_code == internal::UNDEFINED_HASH
    );
    NetworkTrafficAnnotationTag::new(unique_id.hash_value)
}

/// `MutableNetworkTrafficAnnotationTag`: an annotation that can be set later.
/// It is valid once it has an id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MutableNetworkTrafficAnnotationTag {
    pub unique_id_hash_code: i32,
}

impl Default for MutableNetworkTrafficAnnotationTag {
    fn default() -> Self {
        Self {
            unique_id_hash_code: TRAFFIC_ANNOTATION_UNINITIALIZED,
        }
    }
}

impl From<NetworkTrafficAnnotationTag> for MutableNetworkTrafficAnnotationTag {
    fn from(traffic_annotation: NetworkTrafficAnnotationTag) -> Self {
        Self::from_hash_code(traffic_annotation.unique_id_hash_code)
    }
}

impl MutableNetworkTrafficAnnotationTag {
    /// The C++ private constructor.
    const fn from_hash_code(unique_id_hash_code: i32) -> Self {
        Self {
            unique_id_hash_code,
        }
    }

    /// `is_valid`.
    pub const fn is_valid(&self) -> bool {
        self.unique_id_hash_code != TRAFFIC_ANNOTATION_UNINITIALIZED
    }

    /// `reset`.
    pub fn reset(&mut self) {
        self.unique_id_hash_code = TRAFFIC_ANNOTATION_UNINITIALIZED;
    }

    /// The C++ `explicit operator NetworkTrafficAnnotationTag()`, which is valid
    /// only for a valid annotation.
    pub fn to_tag(&self) -> NetworkTrafficAnnotationTag {
        debug_assert!(self.is_valid());
        NetworkTrafficAnnotationTag::new(self.unique_id_hash_code)
    }
}

/// `CreateMutableNetworkTrafficAnnotationTag`.
pub const fn create_mutable_network_traffic_annotation_tag(
    unique_id_hash_code: i32,
) -> MutableNetworkTrafficAnnotationTag {
    MutableNetworkTrafficAnnotationTag::from_hash_code(unique_id_hash_code)
}

/// `MutablePartialNetworkTrafficAnnotationTag`. Valid once both ids are set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MutablePartialNetworkTrafficAnnotationTag {
    pub unique_id_hash_code: i32,
    pub completing_id_hash_code: i32,
}

impl Default for MutablePartialNetworkTrafficAnnotationTag {
    fn default() -> Self {
        Self {
            unique_id_hash_code: TRAFFIC_ANNOTATION_UNINITIALIZED,
            completing_id_hash_code: TRAFFIC_ANNOTATION_UNINITIALIZED,
        }
    }
}

impl From<PartialNetworkTrafficAnnotationTag> for MutablePartialNetworkTrafficAnnotationTag {
    fn from(partial: PartialNetworkTrafficAnnotationTag) -> Self {
        Self {
            unique_id_hash_code: partial.unique_id_hash_code,
            completing_id_hash_code: partial.completing_id_hash_code,
        }
    }
}

impl MutablePartialNetworkTrafficAnnotationTag {
    /// `is_valid`.
    pub const fn is_valid(&self) -> bool {
        self.unique_id_hash_code != TRAFFIC_ANNOTATION_UNINITIALIZED
            && self.completing_id_hash_code != TRAFFIC_ANNOTATION_UNINITIALIZED
    }

    /// `reset`.
    pub fn reset(&mut self) {
        self.unique_id_hash_code = TRAFFIC_ANNOTATION_UNINITIALIZED;
        self.completing_id_hash_code = TRAFFIC_ANNOTATION_UNINITIALIZED;
    }

    /// The C++ `explicit operator PartialNetworkTrafficAnnotationTag()`, which
    /// is valid only for a valid annotation.
    pub fn to_partial_tag(&self) -> PartialNetworkTrafficAnnotationTag {
        debug_assert!(self.is_valid());
        PartialNetworkTrafficAnnotationTag::new(
            self.unique_id_hash_code,
            self.completing_id_hash_code,
        )
    }
}

/// `MISSING_TRAFFIC_ANNOTATION`: the annotation for a call that has none.
#[macro_export]
macro_rules! missing_traffic_annotation {
    () => {
        $crate::network_traffic_annotation::define_network_traffic_annotation(
            $crate::network_traffic_annotation::StringLiteralToHash::new("missing"),
            "Function called without traffic annotation.",
        )
    };
}

#[cfg(test)]
mod tests {
    use super::internal::*;
    use super::*;

    #[test]
    fn hash_of_a_name_is_the_cpp_hash() {
        // "a" is 97, and 97 % 138003713 is 97.
        assert_eq!(compute_annotation_hash("a"), 97);
        // "ab" is 97 * 31 + 98 = 3105.
        assert_eq!(compute_annotation_hash("ab"), 3105);
        assert_eq!(compute_annotation_hash(""), 0);
    }

    #[test]
    fn known_hashes_are_in_range() {
        assert_eq!(TRAFFIC_ANNOTATION_UNINITIALIZED, -1);
        assert!((0..138_003_713).contains(&TEST_PARTIAL_HASH));
        assert!((0..138_003_713).contains(&UNDEFINED_HASH));
        assert_ne!(TEST_PARTIAL_HASH, UNDEFINED_HASH);
    }

    #[test]
    fn defined_annotation_keeps_its_hash() {
        let tag = define_network_traffic_annotation(StringLiteralToHash::new("test_tag"), "proto");
        assert_eq!(tag.unique_id_hash_code, compute_annotation_hash("test_tag"));
    }

    #[test]
    fn complete_annotation_takes_the_partial_unique_id() {
        let partial = define_partial_network_traffic_annotation(
            StringLiteralToHash::new("partial"),
            StringLiteralToHash::new("complete"),
            "proto",
        );
        let complete = complete_network_traffic_annotation(
            StringLiteralToHash::new("complete"),
            &partial,
            "proto",
        );
        assert_eq!(complete.unique_id_hash_code, partial.unique_id_hash_code);
    }

    #[test]
    fn branched_annotation_takes_its_own_unique_id() {
        let partial = define_partial_network_traffic_annotation(
            StringLiteralToHash::new("partial"),
            StringLiteralToHash::new("group"),
            "proto",
        );
        let branched = branched_complete_network_traffic_annotation(
            StringLiteralToHash::new("branch"),
            StringLiteralToHash::new("group"),
            &partial,
            "proto",
        );
        assert_eq!(
            branched.unique_id_hash_code,
            compute_annotation_hash("branch")
        );
    }

    #[test]
    fn mutable_tags_start_invalid_and_reset() {
        let mut tag = MutableNetworkTrafficAnnotationTag::default();
        assert!(!tag.is_valid());
        tag = MutableNetworkTrafficAnnotationTag::from(define_network_traffic_annotation(
            StringLiteralToHash::new("x"),
            "proto",
        ));
        assert!(tag.is_valid());
        assert_eq!(
            tag.to_tag().unique_id_hash_code,
            compute_annotation_hash("x")
        );
        tag.reset();
        assert!(!tag.is_valid());
    }

    #[test]
    fn mutable_partial_tags_need_both_ids() {
        let mut tag = MutablePartialNetworkTrafficAnnotationTag::default();
        assert!(!tag.is_valid());
        tag.unique_id_hash_code = 5;
        assert!(!tag.is_valid());
        tag.completing_id_hash_code = 6;
        assert!(tag.is_valid());
        assert_eq!(
            tag.to_partial_tag(),
            PartialNetworkTrafficAnnotationTag {
                unique_id_hash_code: 5,
                completing_id_hash_code: 6,
            }
        );
        tag.reset();
        assert!(!tag.is_valid());
    }

    #[test]
    fn create_mutable_tag_keeps_the_hash() {
        let tag = create_mutable_network_traffic_annotation_tag(42);
        assert!(tag.is_valid());
        assert_eq!(tag.unique_id_hash_code, 42);
    }

    #[test]
    fn missing_annotation_macro_uses_the_missing_name() {
        let tag = missing_traffic_annotation!();
        assert_eq!(tag.unique_id_hash_code, compute_annotation_hash("missing"));
    }
}
