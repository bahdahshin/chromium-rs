// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/deletion_origin.h` and `.cc`.

use chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin as DeletionOriginProto;

/// The longest file name that is kept whole. A longer one keeps only its end.
const MAX_FILE_NAME_BEFORE_TRUNCATION: usize = 30;
const ELLIPSIS: &[u8] = b"...";

/// `base::Location` for the parts that the deletion origin uses: the file name
/// and the line. `FROM_HERE` is [`Location::here`] in tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub file_name: &'static str,
    pub line_number: i32,
}

/// Where a sync entity was deleted. It can be unspecified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeletionOrigin {
    location: Option<Location>,
}

impl DeletionOrigin {
    /// `DeletionOrigin::Unspecified`.
    pub fn unspecified() -> Self {
        Self { location: None }
    }

    /// `DeletionOrigin::FromLocation`.
    pub fn from_location(location: Location) -> Self {
        Self {
            location: Some(location),
        }
    }

    /// `is_specified`: true when the origin is not empty.
    pub fn is_specified(&self) -> bool {
        self.location.is_some()
    }

    /// `ToProto`. Must only be called when [`Self::is_specified`] is true.
    ///
    /// # Panics
    ///
    /// Panics if the origin is not specified, as the C++ `CHECK` does.
    pub fn to_proto(&self, chromium_version: &str) -> DeletionOriginProto {
        let Some(location) = self.location else {
            panic!("ToProto is called on an unspecified DeletionOrigin");
        };
        DeletionOriginProto {
            chromium_version: Some(chromium_version.to_owned()),
            file_name_hash: Some(persistent_hash(location.file_name.as_bytes())),
            file_line_number: Some(location.line_number),
            file_name_possibly_truncated: location
                .file_name
                .is_ascii()
                .then(|| maybe_truncate_file_name(location.file_name)),
            ..DeletionOriginProto::default()
        }
    }

    /// `GetLocationForTesting`.
    pub fn location_for_testing(&self) -> Option<&Location> {
        self.location.as_ref()
    }
}

/// `MaybeTruncateFileName`: keeps the last 27 bytes behind "...". The name is
/// ASCII, which the caller checks.
fn maybe_truncate_file_name(file_name: &str) -> String {
    let bytes = file_name.as_bytes();
    if bytes.len() <= MAX_FILE_NAME_BEFORE_TRUNCATION {
        return file_name.to_owned();
    }
    let keep_from = bytes.len() - MAX_FILE_NAME_BEFORE_TRUNCATION + ELLIPSIS.len();
    let mut result = ELLIPSIS.to_vec();
    result.extend_from_slice(bytes.get(keep_from..).unwrap_or(&[]));
    String::from_utf8_lossy(&result).into_owned()
}

/// `base::PersistentHash` (`base/hash/hash.cc`): SuperFastHash, a hash whose
/// values are stored on disk and must not change.
fn persistent_hash(data: &[u8]) -> u32 {
    if data.is_empty() {
        return 0;
    }
    // Reads a 16-bit little-endian value from the first two bytes of `b`.
    fn get16(b: &[u8]) -> u32 {
        let lo = u32::from(b.first().copied().unwrap_or(0));
        let hi = u32::from(b.get(1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    let mut hash = data.len() as u32;
    let mut chunks = data.chunks_exact(4);
    for chunk in &mut chunks {
        hash = hash.wrapping_add(get16(chunk));
        let tmp = (get16(chunk.get(2..).unwrap_or(&[])) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }
    // Handle the end of the data.
    let rem = chunks.remainder();
    match rem.len() {
        3 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 16;
            let last = rem.get(2).copied().unwrap_or(0) as i8 as i32 as u32;
            hash ^= last << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(rem));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            let first = rem.first().copied().unwrap_or(0) as i8 as i32 as u32;
            hash = hash.wrapping_add(first);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Force avalanching of the final 127 bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FROM_HERE`.
    fn here() -> Location {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    }

    #[test]
    fn should_distinguish_specified_from_unspecified() {
        assert!(!DeletionOrigin::unspecified().is_specified());
        assert!(DeletionOrigin::from_location(here()).is_specified());
    }

    #[test]
    fn should_convert_to_proto() {
        let location = here();
        let test_version = "1234.0.5.0";
        let proto = DeletionOrigin::from_location(location).to_proto(test_version);
        assert_eq!(test_version, proto.chromium_version());
        assert_eq!(
            persistent_hash(location.file_name.as_bytes()),
            proto.file_name_hash()
        );
        assert_eq!(location.line_number, proto.file_line_number());
        assert!(proto
            .file_name_possibly_truncated()
            .ends_with("deletion_origin.rs"));
    }

    #[test]
    fn should_truncate_file_name() {
        let location = |file_name| Location {
            file_name,
            line_number: 1,
        };
        let short = "foo.cc";
        let long = "components/xxxxxxxxxxxxxxxxxxxx/foo.cc";
        let exact = "components/xxxxxxxxxxxx/foo.cc";
        assert!(short.len() < MAX_FILE_NAME_BEFORE_TRUNCATION);
        assert!(long.len() > MAX_FILE_NAME_BEFORE_TRUNCATION);
        assert_eq!(MAX_FILE_NAME_BEFORE_TRUNCATION, exact.len());
        let truncated = |file_name| {
            DeletionOrigin::from_location(location(file_name))
                .to_proto("")
                .file_name_possibly_truncated
                .unwrap_or_default()
        };
        assert_eq!(short, truncated(short));
        assert_eq!(exact, truncated(exact));
        assert_eq!("...xxxxxxxxxxxxxxxxxxxx/foo.cc", truncated(long));
    }

    #[test]
    fn persistent_hash_of_empty_input_is_zero() {
        assert_eq!(0, persistent_hash(b""));
    }

    /// `HashTest.PersistentHashFromSpan` in `base/hash/hash_unittest.cc`: the
    /// hashes of every prefix of two strings.
    #[test]
    fn persistent_hash_matches_the_cpp_vectors() {
        let str1: &[u8] = b"hello world";
        let expected1: [u32; 12] = [
            0, 1213478405, 2371107848, 2412215855, 2296013106, 2963130491, 342812795, 1345887711,
            2394271580, 2806845956, 2484860346, 2794219650,
        ];
        for (i, expected) in expected1.iter().enumerate() {
            assert_eq!(
                *expected,
                persistent_hash(str1.get(..i).unwrap_or(&[])),
                "length {i}"
            );
        }
        let str2: &[u8] = b"\xf0\xf1\xf2\xf3\xf4\xf5\xf6\xf7\xf8\xf9\xfa";
        let expected2: [u32; 12] = [
            0, 2524495555, 901867827, 52332316, 1053305007, 4170027104, 1891345481, 2246421829,
            1241531838, 4191939542, 4100345281, 896950651,
        ];
        for (i, expected) in expected2.iter().enumerate() {
            assert_eq!(
                *expected,
                persistent_hash(str2.get(..i).unwrap_or(&[])),
                "length {i}"
            );
        }
    }
}
