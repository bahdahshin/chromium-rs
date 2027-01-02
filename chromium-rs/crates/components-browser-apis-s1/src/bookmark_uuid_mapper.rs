// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/bookmarks/bookmark_uuid_mapper.h` and its
//! `.cc`.
//!
//! The mapper gives each bookmark node an API UUID that is unique across the
//! local and the account storage, and keeps the two directions of the mapping.
//!
//! The C++ hashes with `crypto::obsolete::Sha1` and draws random UUIDs with
//! `base::Uuid::GenerateRandomV4`. The Rust mapper takes the SHA-1 primitives
//! and the random source when it is made, since no crate has a global for
//! either.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use chromium_base::token::Random;
use components_bookmarks_s2::base_uuid::Uuid;
use components_bookmarks_s2::bookmark_node::BookmarkNode;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_obsolete_s1::sha1::{Sha1, SHA1_SIZE};

/// `bookmarks_api::BookmarkIdTuple`: the native UUID and the model ID of a
/// node.
///
/// Equal tuples compare equal, and the order is by ID and then by UUID, as in
/// C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BookmarkIdTuple {
    uuid: Uuid,
    id: i64,
}

impl BookmarkIdTuple {
    /// `BookmarkIdTuple(const base::Uuid& uuid, int64_t id)`.
    pub fn new(uuid: Uuid, id: i64) -> Self {
        Self { uuid, id }
    }

    /// `explicit BookmarkIdTuple(const bookmarks::BookmarkNode* node)`.
    ///
    /// # Panics
    ///
    /// Does not panic: the node is a reference, so it cannot be null.
    pub fn from_node(node: &BookmarkNode) -> Self {
        Self {
            uuid: node.uuid(),
            id: node.id(),
        }
    }

    /// `uuid()`: the native storage UUID.
    pub fn uuid(&self) -> Uuid {
        self.uuid
    }

    /// `id()`: the model ID.
    pub fn id(&self) -> i64 {
        self.id
    }
}

impl PartialOrd for BookmarkIdTuple {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BookmarkIdTuple {
    /// `operator<`: the ID first, then the UUID.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.id
            .cmp(&other.id)
            .then_with(|| self.uuid.cmp(&other.uuid))
    }
}

/// `bookmarks_api::BookmarkIdTupleHash`: the hash of the UUID, combined with
/// the hash of the ID.
///
/// The maps of [`BookmarkUuidMapper`] use the derived `Hash` of the tuple. This
/// type has the C++ function for callers that want the same value.
#[derive(Clone, Copy, Debug, Default)]
pub struct BookmarkIdTupleHash;

impl BookmarkIdTupleHash {
    /// `operator()`.
    pub fn hash(&self, tuple: &BookmarkIdTuple) -> u64 {
        let mut uuid_hasher = DefaultHasher::new();
        tuple.uuid().hash(&mut uuid_hasher);
        let mut id_hasher = DefaultHasher::new();
        tuple.id().hash(&mut id_hasher);
        uuid_hasher.finish() ^ (id_hasher.finish() << 1)
    }
}

/// `bookmarks_api::BookmarkStorage`: where a node is stored. Part of the
/// derived API UUID, so each value has a fixed prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkStorage {
    /// Local or syncable nodes, i.e. `BookmarkModel`'s `kLocalOrSyncableNodes`.
    Local,
    /// Account nodes, i.e. `BookmarkModel`'s `kAccountNodes`.
    Account,
}

/// The prefix of each storage in the derivation. Changing these values could
/// break clients that assume the stability of the UUIDs.
const LOCAL_STORAGE_PREFIX: &str = "local";
const ACCOUNT_STORAGE_PREFIX: &str = "account";

/// `GetStoragePrefix`.
fn get_storage_prefix(storage: BookmarkStorage) -> &'static str {
    match storage {
        BookmarkStorage::Local => LOCAL_STORAGE_PREFIX,
        BookmarkStorage::Account => ACCOUNT_STORAGE_PREFIX,
    }
}

/// `bookmarks_api::Sha1ForBookmarkApiUuid`: the SHA-1 digest of `name`.
pub fn sha1_for_bookmark_api_uuid(
    primitives: &dyn ObsoletePrimitives,
    name: &str,
) -> [u8; SHA1_SIZE] {
    Sha1::hash(primitives, name.as_bytes())
}

/// `FormatAsV5Uuid`: formats the first 16 bytes as a name-based (version 5)
/// UUID, `xxxxxxxx-xxxx-5xxx-yxxx-xxxxxxxxxxxx`, with the RFC 9562 variant.
fn format_as_v5_uuid(input: &[u8; 16]) -> Uuid {
    let mut bytes = *input;
    bytes[6] = (bytes[6] & 0x0f) | 0x50; // Version 5.
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // RFC 9562 variant.
    let mut text = String::with_capacity(36);
    for (i, byte) in bytes.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    Uuid::parse_lowercase(&text)
}

/// `DeriveApiUuid`: `api_uuid = UUIDv5-style SHA-1(storage_prefix + ":" +
/// native_uuid)`. The same node always gets the same API UUID.
fn derive_api_uuid(
    primitives: &dyn ObsoletePrimitives,
    node: &BookmarkNode,
    storage: BookmarkStorage,
) -> Uuid {
    let name = format!(
        "{}:{}",
        get_storage_prefix(storage),
        node.uuid().as_lowercase_string()
    );
    let digest = sha1_for_bookmark_api_uuid(primitives, &name);
    let mut first16 = [0u8; 16];
    first16.copy_from_slice(&digest[..16]);
    format_as_v5_uuid(&first16)
}

/// Draws a random version 4 UUID from `random`.
fn generate_random_v4(random: &dyn Random) -> Uuid {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_le_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_le_bytes());
    Uuid::generate_random_v4(bytes)
}

/// `bookmarks_api::BookmarkUuidMapper`: the two-way mapping between API UUIDs
/// and bookmark model identities.
///
/// Every tuple maps to one API UUID, and every API UUID to at most one tuple.
pub struct BookmarkUuidMapper {
    primitives: Box<dyn ObsoletePrimitives>,
    random: Box<dyn Random>,
    tuple_to_uuid: HashMap<BookmarkIdTuple, Uuid>,
    uuid_to_tuple: HashMap<Uuid, BookmarkIdTuple>,
}

impl BookmarkUuidMapper {
    /// `BookmarkUuidMapper()`. `primitives` gives the SHA-1 of the derivation,
    /// and `random` gives the UUIDs that are drawn when a derived UUID is
    /// already taken.
    pub fn new(primitives: Box<dyn ObsoletePrimitives>, random: Box<dyn Random>) -> Self {
        Self {
            primitives,
            random,
            tuple_to_uuid: HashMap::new(),
            uuid_to_tuple: HashMap::new(),
        }
    }

    /// `SetUuidOverride(node, api_uuid)`: sets the API UUID of `node`.
    ///
    /// # Panics
    ///
    /// Panics when `api_uuid` is not valid, or when the node or the UUID is
    /// already mapped, as the C++ `CHECK`s do.
    pub fn set_uuid_override(&mut self, node: &BookmarkNode, api_uuid: Uuid) {
        self.set_uuid_override_for_tuple(BookmarkIdTuple::from_node(node), api_uuid);
    }

    fn set_uuid_override_for_tuple(&mut self, tuple: BookmarkIdTuple, api_uuid: Uuid) {
        assert!(api_uuid.is_valid(), "SetUuidOverride needs a valid UUID");
        assert!(
            !self.tuple_to_uuid.contains_key(&tuple),
            "the node already has an API UUID"
        );
        assert!(
            !self.uuid_to_tuple.contains_key(&api_uuid),
            "the API UUID is already used"
        );
        self.tuple_to_uuid.insert(tuple, api_uuid);
        self.uuid_to_tuple.insert(api_uuid, tuple);
    }

    /// `HasOverrideFor(node)`: true if an API UUID is set for `node`.
    pub fn has_override_for(&self, node: &BookmarkNode) -> bool {
        self.has_override_for_tuple(&BookmarkIdTuple::from_node(node))
    }

    fn has_override_for_tuple(&self, tuple: &BookmarkIdTuple) -> bool {
        self.tuple_to_uuid.contains_key(tuple)
    }

    /// `GetUuidFor(node, storage)`: the API UUID of `node`, derived and stored
    /// when there is none yet.
    ///
    /// # Panics
    ///
    /// Panics when the node has no valid UUID, as the C++ `CHECK` does.
    pub fn get_uuid_for(&mut self, node: &BookmarkNode, storage: BookmarkStorage) -> Uuid {
        self.get_uuid_for_with(node, || storage)
    }

    /// `GetUuidFor(node, get_storage)`. Calls `get_storage` only when `node`
    /// has no mapping or override yet.
    ///
    /// # Panics
    ///
    /// Panics when the node has no valid UUID, as the C++ `CHECK` does.
    pub fn get_uuid_for_with(
        &mut self,
        node: &BookmarkNode,
        get_storage: impl FnOnce() -> BookmarkStorage,
    ) -> Uuid {
        let tuple = BookmarkIdTuple::from_node(node);
        assert!(tuple.uuid().is_valid(), "the node needs a valid UUID");
        if let Some(existing) = self.tuple_to_uuid.get(&tuple) {
            return *existing;
        }
        let storage = get_storage();
        let mut api_uuid = derive_api_uuid(self.primitives.as_ref(), node, storage);
        // Only possible if the model breaks UUID uniqueness within a storage,
        // or if a node that moved between storages is still cached. Stay
        // unique at the cost of stability for this node.
        while self.uuid_to_tuple.contains_key(&api_uuid) {
            api_uuid = generate_random_v4(self.random.as_ref());
        }
        self.uuid_to_tuple.insert(api_uuid, tuple);
        self.tuple_to_uuid.insert(tuple, api_uuid);
        api_uuid
    }

    /// `MaybeGetModelId(api_uuid)`: the tuple of `api_uuid`, if it is mapped.
    pub fn maybe_get_model_id(&self, api_uuid: &Uuid) -> Option<BookmarkIdTuple> {
        self.uuid_to_tuple.get(api_uuid).copied()
    }

    /// `MaybeGetIdFromUuidOverride(api_uuid)`: the model ID of `api_uuid`, if
    /// it is mapped.
    pub fn maybe_get_id_from_uuid_override(&self, api_uuid: &Uuid) -> Option<i64> {
        self.uuid_to_tuple.get(api_uuid).map(BookmarkIdTuple::id)
    }

    /// `RemoveNode(node)`: removes the mappings of `node` and of its
    /// descendants.
    pub fn remove_node(&mut self, node: &BookmarkNode) {
        let children: Vec<Rc<BookmarkNode>> = node.children().clone();
        for child in &children {
            self.remove_node(child);
        }
        self.remove_tuple(&BookmarkIdTuple::from_node(node));
    }

    fn remove_tuple(&mut self, tuple: &BookmarkIdTuple) {
        if let Some(api_uuid) = self.tuple_to_uuid.remove(tuple) {
            self.uuid_to_tuple.remove(&api_uuid);
        }
    }

    /// `ClearAllExcept(nodes_to_retain)`: keeps only the mappings of the
    /// retained nodes.
    pub fn clear_all_except(&mut self, nodes_to_retain: &[&BookmarkNode]) {
        let mut new_tuple_to_uuid = HashMap::with_capacity(nodes_to_retain.len());
        let mut new_uuid_to_tuple = HashMap::with_capacity(nodes_to_retain.len());
        for node in nodes_to_retain {
            let tuple = BookmarkIdTuple::from_node(node);
            if let Some(api_uuid) = self.tuple_to_uuid.get(&tuple).copied() {
                new_tuple_to_uuid.entry(tuple).or_insert(api_uuid);
                new_uuid_to_tuple.entry(api_uuid).or_insert(tuple);
            }
        }
        self.tuple_to_uuid = new_tuple_to_uuid;
        self.uuid_to_tuple = new_uuid_to_tuple;
    }

    /// `Clear()`: removes every mapping.
    pub fn clear(&mut self) {
        self.tuple_to_uuid.clear();
        self.uuid_to_tuple.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::TestClock;
    use chromium_base::token::TestRandom;
    use components_bookmarks_s2::bookmark_node::BookmarkNode;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};
    use url_parse_s1::gurl;
    use url_s2::gurl::GURL;

    use super::*;

    const SHARED_NATIVE_UUID: &str = "aa7db4f9-ffd4-4268-9094-39e1be377c9d";
    const UUID_1: &str = "0f9b0b8e-3a61-4c2d-9b8a-7e5d1f2c3b4a";
    const UUID_2: &str = "5b1e2c3d-4f5a-4b6c-8d7e-9f0a1b2c3d4e";
    const UUID_3: &str = "6c2f3d4e-5a6b-4c7d-9e8f-0a1b2c3d4e5f";
    const OVERRIDE_UUID: &str = "7d3a4e5f-6b7c-4d8e-8f9a-1b2c3d4e5f60";

    fn uuid(text: &str) -> Uuid {
        Uuid::parse_lowercase(text)
    }

    /// The SHA-1 of the C++ tests. It comes from the reference primitives of
    /// crypto-s1, which are slow and are used by the tests only.
    struct ReferenceObsoletePrimitives;

    /// SHA-1 that hashes all the data at the end.
    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            SHA1_SIZE
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
        }
    }

    impl ObsoletePrimitives for ReferenceObsoletePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    fn mapper() -> BookmarkUuidMapper {
        BookmarkUuidMapper::new(
            Box::new(ReferenceObsoletePrimitives),
            Box::new(TestRandom(Cell::new(1))),
        )
    }

    fn create_node(id: i64, node_uuid: Uuid, url: &str) -> Rc<BookmarkNode> {
        let clock = TestClock::default();
        let url = if url.is_empty() {
            GURL::default()
        } else {
            gurl(url)
        };
        BookmarkNode::new(id, node_uuid, url, &clock)
    }

    #[test]
    fn bookmark_id_tuple_basics() {
        let node_uuid = uuid(SHARED_NATIVE_UUID);
        let tuple1 = BookmarkIdTuple::new(node_uuid, 42);
        assert_eq!(tuple1.uuid(), node_uuid);
        assert_eq!(tuple1.id(), 42);

        let tuple2 = BookmarkIdTuple::new(node_uuid, 42);
        assert_eq!(tuple1, tuple2);

        let tuple3 = BookmarkIdTuple::new(node_uuid, 43);
        assert_ne!(tuple1, tuple3);
        assert!(tuple1 < tuple3);

        let hash = BookmarkIdTupleHash;
        assert_eq!(hash.hash(&tuple1), hash.hash(&tuple2));

        let node = create_node(99, node_uuid, "https://example.com");
        let tuple_from_node = BookmarkIdTuple::from_node(&node);
        assert_eq!(tuple_from_node.id(), 99);
        assert_eq!(tuple_from_node.uuid(), node_uuid);
    }

    #[test]
    fn standard_unique_node_maps_to_derived_uuid() {
        let shared_native_uuid = uuid(SHARED_NATIVE_UUID);
        let mut mapper = mapper();
        let node = create_node(1, shared_native_uuid, "https://example.com");

        let api_uuid = mapper.get_uuid_for(&node, BookmarkStorage::Local);
        assert!(api_uuid.is_valid());
        assert_ne!(api_uuid, shared_native_uuid);

        // Subsequent lookups return the same API UUID.
        assert_eq!(mapper.get_uuid_for(&node, BookmarkStorage::Local), api_uuid);
        assert_eq!(mapper.maybe_get_id_from_uuid_override(&api_uuid), Some(1));

        let model_id = mapper.maybe_get_model_id(&api_uuid);
        assert!(model_id.is_some());
        let model_id = model_id.unwrap_or_default();
        assert_eq!(model_id.id(), 1);
        assert_eq!(model_id.uuid(), shared_native_uuid);
    }

    #[test]
    fn explicit_override_takes_precedence() {
        let shared_native_uuid = uuid(SHARED_NATIVE_UUID);
        let mut mapper = mapper();
        let node = create_node(2, shared_native_uuid, "https://example.com");
        let custom_override = uuid(OVERRIDE_UUID);

        mapper.set_uuid_override(&node, custom_override);
        assert!(mapper.has_override_for(&node));
        assert_eq!(
            mapper.get_uuid_for(&node, BookmarkStorage::Local),
            custom_override
        );
        assert_eq!(
            mapper.maybe_get_id_from_uuid_override(&custom_override),
            Some(2)
        );
    }

    // Nodes in the same storage should not share a native UUID, but if they do,
    // the mapper must still hand out distinct API UUIDs.
    #[test]
    fn nodes_with_same_uuid_in_same_storage_stay_unique() {
        let shared_native_uuid = uuid(SHARED_NATIVE_UUID);
        let mut mapper = mapper();
        let node_1 = create_node(10, shared_native_uuid, "https://node1.com");
        let node_2 = create_node(20, shared_native_uuid, "https://node2.com");

        let uuid1 = mapper.get_uuid_for(&node_1, BookmarkStorage::Local);
        let uuid2 = mapper.get_uuid_for(&node_2, BookmarkStorage::Local);

        assert!(uuid1.is_valid());
        assert!(uuid2.is_valid());
        assert_ne!(uuid1, shared_native_uuid);
        assert_ne!(uuid2, shared_native_uuid);
        assert_ne!(uuid1, uuid2);

        // Reverse lookups resolve to their respective model tuples.
        assert_eq!(mapper.maybe_get_id_from_uuid_override(&uuid1), Some(10));
        assert_eq!(mapper.maybe_get_id_from_uuid_override(&uuid2), Some(20));

        let tuple1 = mapper.maybe_get_model_id(&uuid1);
        assert!(tuple1.is_some());
        let tuple1 = tuple1.unwrap_or_default();
        assert_eq!(tuple1.id(), 10);
        assert_eq!(tuple1.uuid(), shared_native_uuid);

        let tuple2 = mapper.maybe_get_model_id(&uuid2);
        assert!(tuple2.is_some());
        let tuple2 = tuple2.unwrap_or_default();
        assert_eq!(tuple2.id(), 20);
        assert_eq!(tuple2.uuid(), shared_native_uuid);
    }

    #[test]
    fn synthetic_nodes_with_same_id_have_separate_mappings() {
        let uuid1 = uuid(UUID_1);
        let uuid2 = uuid(UUID_2);
        let mut mapper = mapper();
        let node_1 = create_node(0, uuid1, "https://node1.com");
        let node_2 = create_node(0, uuid2, "https://node2.com");

        let api_uuid1 = mapper.get_uuid_for(&node_1, BookmarkStorage::Local);
        let api_uuid2 = mapper.get_uuid_for(&node_2, BookmarkStorage::Local);
        assert!(api_uuid1.is_valid());
        assert!(api_uuid2.is_valid());
        assert_ne!(api_uuid1, api_uuid2);

        assert_eq!(
            mapper.get_uuid_for(&node_1, BookmarkStorage::Local),
            api_uuid1
        );
        assert_eq!(
            mapper.get_uuid_for(&node_2, BookmarkStorage::Local),
            api_uuid2
        );
        assert!(mapper.has_override_for(&node_1));
        assert!(mapper.has_override_for(&node_2));
    }

    #[test]
    fn node_removal_clears_mapping() {
        let shared_native_uuid = uuid(SHARED_NATIVE_UUID);
        let mut mapper = mapper();
        let node = create_node(50, shared_native_uuid, "https://example.com");

        let api_uuid = mapper.get_uuid_for(&node, BookmarkStorage::Local);
        assert!(api_uuid.is_valid());

        mapper.remove_node(&node);
        assert!(!mapper.has_override_for(&node));
        assert_eq!(mapper.maybe_get_id_from_uuid_override(&api_uuid), None);
        assert_eq!(mapper.maybe_get_model_id(&api_uuid), None);
    }

    #[test]
    fn subtree_node_removal_clears_mapping() {
        let uuid1 = uuid(UUID_1);
        let uuid2 = uuid(UUID_2);
        let mut mapper = mapper();
        let folder = create_node(10, uuid1, "");
        let child = create_node(11, uuid2, "https://example.com");
        folder.add(Rc::clone(&child));

        let api_folder_uuid = mapper.get_uuid_for(&folder, BookmarkStorage::Local);
        let api_child_uuid = mapper.get_uuid_for(&child, BookmarkStorage::Local);
        assert!(mapper.has_override_for(&folder));
        assert!(mapper.has_override_for(&child));

        mapper.remove_node(&folder);
        assert!(!mapper.has_override_for(&folder));
        assert!(!mapper.has_override_for(&child));
        assert_eq!(
            mapper.maybe_get_id_from_uuid_override(&api_folder_uuid),
            None
        );
        assert_eq!(
            mapper.maybe_get_id_from_uuid_override(&api_child_uuid),
            None
        );
    }

    #[test]
    fn clear_clears_all_mappings() {
        let uuid1 = uuid(UUID_1);
        let mut mapper = mapper();
        let node = create_node(100, uuid1, "https://example.com");

        let api_uuid = mapper.get_uuid_for(&node, BookmarkStorage::Local);
        assert!(mapper.has_override_for(&node));

        mapper.clear();
        assert!(!mapper.has_override_for(&node));
        assert_eq!(mapper.maybe_get_id_from_uuid_override(&api_uuid), None);
    }

    #[test]
    fn clear_all_except_preserves_specified_and_discards_others() {
        let uuid1 = uuid(UUID_1);
        let uuid2 = uuid(UUID_2);
        let uuid3 = uuid(UUID_3);
        let mut mapper = mapper();
        let permanent_node1 = create_node(1, uuid1, "");
        let permanent_node2 = create_node(2, uuid2, "");
        let user_node = create_node(10, uuid3, "https://example.com");

        let perm1_api_uuid = mapper.get_uuid_for(&permanent_node1, BookmarkStorage::Local);
        let perm2_api_uuid = mapper.get_uuid_for(&permanent_node2, BookmarkStorage::Local);
        let user_api_uuid = mapper.get_uuid_for(&user_node, BookmarkStorage::Local);
        assert!(mapper.has_override_for(&permanent_node1));
        assert!(mapper.has_override_for(&permanent_node2));
        assert!(mapper.has_override_for(&user_node));

        mapper.clear_all_except(&[&permanent_node1, &permanent_node2]);

        // Permanent node mappings are preserved with the same API UUIDs.
        assert!(mapper.has_override_for(&permanent_node1));
        assert!(mapper.has_override_for(&permanent_node2));
        assert_eq!(
            mapper.get_uuid_for(&permanent_node1, BookmarkStorage::Local),
            perm1_api_uuid
        );
        assert_eq!(
            mapper.get_uuid_for(&permanent_node2, BookmarkStorage::Local),
            perm2_api_uuid
        );
        assert_eq!(
            mapper.maybe_get_id_from_uuid_override(&perm1_api_uuid),
            Some(1)
        );
        assert_eq!(
            mapper.maybe_get_id_from_uuid_override(&perm2_api_uuid),
            Some(2)
        );

        // The user node mapping is discarded.
        assert!(!mapper.has_override_for(&user_node));
        assert_eq!(mapper.maybe_get_id_from_uuid_override(&user_api_uuid), None);
    }

    #[test]
    fn derived_uuid_is_version_5() {
        let mut mapper = mapper();
        let node = create_node(1, uuid(SHARED_NATIVE_UUID), "https://example.com");

        // xxxxxxxx-xxxx-5xxx-yxxx-xxxxxxxxxxxx, with y in [8, 9, a, b].
        let api_uuid = mapper
            .get_uuid_for(&node, BookmarkStorage::Local)
            .as_lowercase_string();
        let bytes = api_uuid.as_bytes();
        assert_eq!(bytes[14], b'5');
        assert!(b"89ab".contains(&bytes[19]));
    }

    // Simulates a browser restart: a new mapper must produce the same API UUID.
    #[test]
    fn derived_uuid_is_stable_across_mappers() {
        let node = create_node(1, uuid(SHARED_NATIVE_UUID), "https://example.com");
        let mut mapper1 = mapper();
        let mut mapper2 = mapper();
        assert_eq!(
            mapper1.get_uuid_for(&node, BookmarkStorage::Local),
            mapper2.get_uuid_for(&node, BookmarkStorage::Local)
        );
    }

    // Model IDs can change across sessions, so they must not affect the API UUID.
    #[test]
    fn derived_uuid_ignores_model_id() {
        let native_uuid = uuid(SHARED_NATIVE_UUID);
        let before = create_node(1, native_uuid, "https://example.com");
        let after = create_node(42, native_uuid, "https://example.com");
        let mut mapper1 = mapper();
        let mut mapper2 = mapper();
        assert_eq!(
            mapper1.get_uuid_for(&before, BookmarkStorage::Local),
            mapper2.get_uuid_for(&after, BookmarkStorage::Local)
        );
    }

    // Local and account storage may hold nodes with the same native UUID.
    #[test]
    fn same_uuid_in_different_storages_gets_distinct_uuids() {
        let native_uuid = uuid(SHARED_NATIVE_UUID);
        let local_node = create_node(1, native_uuid, "");
        let account_node = create_node(2, native_uuid, "");
        let mut mapper1 = mapper();
        let local_api_uuid = mapper1.get_uuid_for(&local_node, BookmarkStorage::Local);
        let account_api_uuid = mapper1.get_uuid_for(&account_node, BookmarkStorage::Account);
        assert_ne!(local_api_uuid, account_api_uuid);

        // Both remain stable in a new mapper.
        let mut mapper2 = mapper();
        assert_eq!(
            mapper2.get_uuid_for(&local_node, BookmarkStorage::Local),
            local_api_uuid
        );
        assert_eq!(
            mapper2.get_uuid_for(&account_node, BookmarkStorage::Account),
            account_api_uuid
        );
    }

    #[test]
    fn lazy_storage_callback_only_invoked_on_cache_miss() {
        let native_uuid = uuid(SHARED_NATIVE_UUID);
        let node = create_node(1, native_uuid, "https://example.com");
        let mut mapper = mapper();
        let storage_calls = Cell::new(0);
        let resolve_storage = || {
            storage_calls.set(storage_calls.get() + 1);
            BookmarkStorage::Account
        };

        let derived_uuid = mapper.get_uuid_for_with(&node, resolve_storage);
        assert_eq!(storage_calls.get(), 1);

        let mut reference_mapper = mapper_for_reference();
        assert_eq!(
            derived_uuid,
            reference_mapper.get_uuid_for(&node, BookmarkStorage::Account)
        );

        // A warm hit reuses the cached mapping without calling the callback.
        assert_eq!(
            mapper.get_uuid_for_with(&node, resolve_storage),
            derived_uuid
        );
        assert_eq!(storage_calls.get(), 1);

        // Removing the node clears the cache, so the next lookup resolves again.
        mapper.remove_node(&node);
        assert_eq!(
            mapper.get_uuid_for_with(&node, resolve_storage),
            derived_uuid
        );
        assert_eq!(storage_calls.get(), 2);

        // Explicit overrides also bypass the storage callback.
        let override_node = create_node(2, uuid(UUID_1), "https://override.example.com");
        let custom_uuid = uuid(OVERRIDE_UUID);
        mapper.set_uuid_override(&override_node, custom_uuid);
        let override_storage_calls = Cell::new(0);
        assert_eq!(
            mapper.get_uuid_for_with(&override_node, || {
                override_storage_calls.set(override_storage_calls.get() + 1);
                BookmarkStorage::Local
            }),
            custom_uuid
        );
        assert_eq!(override_storage_calls.get(), 0);
    }

    fn mapper_for_reference() -> BookmarkUuidMapper {
        mapper()
    }
}
