// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/client_tag_hash.h` and `.cc`.

use std::fmt;

use chromium_base::strings::base64_encode;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::wire::Message;
use components_sync_base_2::{add_default_field_value, DataType};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::Sha1;

/// `Sha1AsBase64ForClientTagHash`: the base64 text of the SHA-1 of `data`.
pub fn sha1_as_base64_for_client_tag_hash(
    primitives: &dyn ObsoletePrimitives,
    data: &[u8],
) -> String {
    base64_encode(&Sha1::hash(primitives, data))
}

/// The longest value that libc++ keeps inside a `std::string`, without a heap
/// allocation.
const SSO_CAPACITY: usize = 22;

/// A client defined unique hash for sync entities. The value is kept as bytes,
/// because a `std::string` may hold any bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientTagHash {
    value: Vec<u8>,
}

impl ClientTagHash {
    /// `ClientTagHash::FromUnhashed`: hashes the serialized type marker followed
    /// by `client_tag`.
    pub fn from_unhashed(
        primitives: &dyn ObsoletePrimitives,
        data_type: DataType,
        client_tag: &[u8],
    ) -> Self {
        // Blank protocol buffer with just the field in it has the termination
        // symbol, handy for a delimiter.
        let mut serialized_type = EntitySpecifics::default();
        add_default_field_value(data_type, &mut serialized_type);
        let mut hash_input = serialized_type.encode();
        hash_input.extend_from_slice(client_tag);
        Self::from_hashed(sha1_as_base64_for_client_tag_hash(primitives, &hash_input).into_bytes())
    }

    /// `ClientTagHash::FromHashed`: wraps a hash that was already computed.
    pub fn from_hashed(hash_value: Vec<u8>) -> Self {
        Self { value: hash_value }
    }

    /// The hash bytes.
    pub fn value(&self) -> &[u8] {
        &self.value
    }

    /// `ClientTagHash::EstimateMemoryUsage`. A value that fits the inline
    /// buffer costs nothing, and a longer one costs its capacity plus one.
    pub fn estimate_memory_usage(&self) -> usize {
        if self.value.len() <= SSO_CAPACITY {
            0
        } else {
            self.value.capacity() + 1
        }
    }
}

/// `operator<<`. Bytes that are not UTF-8 are shown as U+FFFD.
impl fmt::Display for ClientTagHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.value))
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use chromium_base::strings::base64_decode;
    use crypto_s1::primitives::{HashState, HmacState};

    use super::*;

    /// A SHA-1 that knows the digests of the inputs in `known`. Any other input
    /// panics, so the test also checks the exact bytes that are hashed.
    struct KnownDigests {
        known: Rc<Vec<(Vec<u8>, Vec<u8>)>>,
    }

    struct KnownHash {
        known: Rc<Vec<(Vec<u8>, Vec<u8>)>>,
        data: Vec<u8>,
    }

    impl HashState for KnownHash {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            match self.known.iter().find(|(input, _)| *input == self.data) {
                Some((_, digest)) => digest.clone(),
                None => panic!("SHA-1 of an unexpected input: {:02x?}", self.data),
            }
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(KnownHash {
                known: Rc::clone(&self.known),
                data: self.data.clone(),
            })
        }
    }

    impl ObsoletePrimitives for KnownDigests {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(KnownHash {
                known: Rc::clone(&self.known),
                data: Vec::new(),
            })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by client tag hashing")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by client tag hashing")
        }
    }

    /// The serialized `EntitySpecifics` of the preferences field, set to an empty
    /// message: the tag, the length 0.
    const PREFERENCES_MARKER: &[u8] = &[0xb2, 0xb4, 0x12, 0x00];
    /// The same for the autofill field.
    const AUTOFILL_MARKER: &[u8] = &[0x8a, 0xbf, 0x0f, 0x00];

    #[test]
    fn should_generate_from_unhashed() {
        // The expected values of `ClientTagHashTest.ShouldGenerateFromUnhashed`:
        // the base64 SHA-1 of the type marker followed by the tag.
        let cases: [(DataType, &[u8], &str, &str); 4] = [
            (
                DataType::Preferences,
                PREFERENCES_MARKER,
                "tag1",
                "iNFQtRFQb+IZcn1kKUJEZDDkLs4=",
            ),
            (
                DataType::Autofill,
                AUTOFILL_MARKER,
                "tag1",
                "gO1cPZQXaM73sHOvSA+tKCKFs58=",
            ),
            (
                DataType::Preferences,
                PREFERENCES_MARKER,
                "tag2",
                "XYxkF7bhS4eItStFgiOIAU23swI=",
            ),
            (
                DataType::Autofill,
                AUTOFILL_MARKER,
                "tag2",
                "GFiWzo5NGhjLlN+OyCfhy28DJTQ=",
            ),
        ];
        let known = cases
            .iter()
            .map(|(_, marker, tag, digest)| {
                let mut input = marker.to_vec();
                input.extend_from_slice(tag.as_bytes());
                (input, base64_decode(digest).unwrap_or_default())
            })
            .collect();
        let primitives = KnownDigests {
            known: Rc::new(known),
        };
        for (data_type, _, tag, expected) in cases {
            let hash = ClientTagHash::from_unhashed(&primitives, data_type, tag.as_bytes());
            assert_eq!(expected.as_bytes(), hash.value());
        }
    }

    #[test]
    fn from_hashed_keeps_bytes_and_displays_them() {
        let hash = ClientTagHash::from_hashed(b"abc".to_vec());
        assert_eq!(b"abc".as_slice(), hash.value());
        assert_eq!("abc", hash.to_string());
        assert_eq!(0, hash.estimate_memory_usage());
        let long = ClientTagHash::from_hashed(vec![b'x'; 28]);
        assert_eq!(29, long.estimate_memory_usage());
    }

    #[test]
    fn ordering_is_by_bytes() {
        let a = ClientTagHash::from_hashed(b"a".to_vec());
        let b = ClientTagHash::from_hashed(b"b".to_vec());
        assert!(a < b);
        assert_eq!(
            ClientTagHash::default(),
            ClientTagHash::from_hashed(Vec::new())
        );
    }
}
