// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/bookmark_codec.{h,cc}`.
//!
//! `BookmarkCodec` encodes the bookmark tree into a JSON dictionary and decodes
//! it again. Differences from the C++ that come from the Rust side:
//!
//! - The C++ reads the global `base::FeatureList`, `base::Time::Now()`, the
//!   random bytes of `base::RandBytes`, the crypto primitives and the localized
//!   folder names. Here they are passed in [`BookmarkCodecServices`].
//! - `release_reassigned_ids_per_old_id()` returns a `Vec` of pairs, in the
//!   order that the reassignments were made, because `BTreeMap` cannot hold
//!   the duplicate keys of a multimap.
//! - A node's URL spec is written with U+FFFD for each byte that is not UTF-8.
//!   The C++ DCHECKs that the spec is UTF-8. The checksum still hashes the bytes
//!   of the spec, as the C++ does.

use std::collections::HashSet;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use components_bookmarks_s2::base_uuid::Uuid;
use components_bookmarks_s2::bookmark_node::{BookmarkNode, MetaInfoMap, PermanentFolderNames};
use components_history_s1::bookmark_features::ENABLE_BOOKMARK_CODEC_SHA256;
use components_history_s1::bookmark_uuids::{
    BANNED_UUID_DUE_TO_PAST_SYNC_BUG, BOOKMARK_BAR_NODE_UUID, MANAGED_NODE_UUID,
    MOBILE_BOOKMARKS_NODE_UUID, OTHER_BOOKMARKS_NODE_UUID, ROOT_NODE_UUID,
};
use crypto_obsolete_s1::md5::Md5;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::hash::{HashKind, Hasher};
use crypto_s1::primitives::Primitives;
use third_party_api::crypto::SecureRandom;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// `kCurrentVersion`: the version of the file.
const CURRENT_VERSION: i32 = 1;

/// Upper bound for persisted node IDs accepted without reassignment during
/// decoding. Leaves headroom below `i64::MAX` for later reassignments.
const MAX_VALID_NODE_ID: i64 = i64::MAX / 2;

pub const ROOTS_KEY: &str = "roots";
pub const BOOKMARK_BAR_FOLDER_NAME_KEY: &str = "bookmark_bar";
pub const OTHER_BOOKMARK_FOLDER_NAME_KEY: &str = "other";
/// The value is left as 'synced' for historical reasons.
pub const MOBILE_BOOKMARK_FOLDER_NAME_KEY: &str = "synced";
pub const VERSION_KEY: &str = "version";
pub const CHECKSUM_KEY: &str = "checksum";
pub const CHECKSUM_SHA256_KEY: &str = "checksum_sha256";
pub const ID_KEY: &str = "id";
pub const TYPE_KEY: &str = "type";
pub const NAME_KEY: &str = "name";
pub const GUID_KEY: &str = "guid";
pub const DATE_ADDED_KEY: &str = "date_added";
pub const URL_KEY: &str = "url";
pub const DATE_MODIFIED_KEY: &str = "date_modified";
pub const CHILDREN_KEY: &str = "children";
pub const META_INFO: &str = "meta_info";
pub const TYPE_URL: &str = "url";
pub const TYPE_FOLDER: &str = "folder";
/// Allows the BookmarkClient to read and a write a string blob from the JSON
/// file. That string captures the bookmarks sync metadata.
pub const SYNC_METADATA: &str = "sync_metadata";
pub const DATE_LAST_USED: &str = "date_last_used";

/// `SetAtEndOrDie`: sets `key` in `dict`. The C++ DCHECK only guards a
/// performance assumption of `Set_HintAtEnd()`, which the `BTreeMap` of [`Dict`]
/// does not have. So only the insert is kept, and no key order is checked.
fn set_at_end_or_die(dict: &mut Dict, key: &str, value: Value) {
    dict.insert(key.to_owned(), value);
}

/// `EncodeSyncMetadata`: the sync metadata as base64 text. The bytes are kept
/// as they are; only the text form is base64.
fn encode_sync_metadata(sync_metadata: &[u8]) -> Value {
    Value::String(base64_encode(sync_metadata))
}

/// `Time::ToDeltaSinceWindowsEpoch().InMicroseconds()`. `Time` in chromium-base
/// counts from the Windows epoch, so this is `since_origin()`.
fn to_microseconds_since_windows_epoch(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `FindMicrosecondsSinceWindowsEpoch`: `None` if the key is missing or the
/// value does not parse fully.
fn find_microseconds_since_windows_epoch(dict: &Dict, key: &str) -> Option<Time> {
    let string_value = dict.get(key)?.as_str()?;
    let (microseconds, valid) = string_to_int64(string_value);
    if !valid {
        return None;
    }
    Some(Time::from_origin(TimeDelta::from_micros(microseconds)))
}

/// `base::StringToInt64`. Returns the value and whether the whole string was a
/// number. On failure the value is the part that was parsed, or the limit of
/// the range on overflow, as in C++. Leading ASCII whitespace is skipped but
/// makes the result invalid. A leading `+` or `-` is accepted.
pub(crate) fn string_to_int64(text: &str) -> (i64, bool) {
    let bytes = text.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() && is_ascii_whitespace(bytes[pos]) {
        pos += 1;
    }
    let has_leading_whitespace = pos > 0;
    let mut negative = false;
    if pos < bytes.len() && bytes[pos] == b'-' {
        negative = true;
        pos += 1;
    } else if pos < bytes.len() && bytes[pos] == b'+' {
        pos += 1;
    }
    if pos >= bytes.len() {
        return (0, false);
    }
    let mut value: i64 = 0;
    for (index, &c) in bytes[pos..].iter().enumerate() {
        if !c.is_ascii_digit() {
            return (value, false);
        }
        let digit = i64::from(c - b'0');
        if index != 0 {
            // `CheckBounds`: stop before the value would overflow its range.
            let overflow = if negative {
                value < i64::MIN / 10 || (value == i64::MIN / 10 && digit > 8)
            } else {
                value > i64::MAX / 10 || (value == i64::MAX / 10 && digit > 7)
            };
            if overflow {
                return (if negative { i64::MIN } else { i64::MAX }, false);
            }
            value *= 10;
        }
        value = if negative {
            value - digit
        } else {
            value + digit
        };
    }
    (value, !has_leading_whitespace)
}

/// `IsAsciiWhitespace`: space, tab, newline, vertical tab, form feed and carriage
/// return.
fn is_ascii_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn is_valid_permanent_folder_dict(value: &Dict) -> bool {
    value.get(TYPE_KEY).and_then(Value::as_str) == Some(TYPE_FOLDER)
        && value.get(CHILDREN_KEY).and_then(Value::as_list).is_some()
}

/// `base::Uuid::ParseCaseInsensitive`: the canonical form in either case.
fn parse_case_insensitive(text: &str) -> Uuid {
    Uuid::parse_lowercase(&text.to_ascii_lowercase())
}

/// Lowercase hexadecimal, as `base::HexEncodeLower`.
fn hex_encode_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The services that the codec needs from its embedder.
pub struct BookmarkCodecServices {
    /// `base::Time::Now()` for the dates that are missing from the file.
    pub clock: Rc<dyn Clock>,
    /// The feature list, for `kEnableBookmarkCodecSHA256`.
    pub features: FeatureList,
    /// `base::RandBytes`: the secure random bytes of the UUIDs that are
    /// generated for nodes that have none.
    pub random: Rc<dyn SecureRandom>,
    /// The primitives for SHA-256.
    pub primitives: Rc<dyn Primitives>,
    /// The primitives for MD5.
    pub obsolete_primitives: Rc<dyn ObsoletePrimitives>,
    /// The localized names of the permanent folders.
    pub names: Rc<dyn PermanentFolderNames>,
}

/// Encodes the bookmark model into JSON values and decodes them again. The
/// encoded values are written to disk via the bookmark storage.
pub struct BookmarkCodec {
    services: BookmarkCodecServices,
    /// Whether the IDs were reassigned during decoding. Always false after
    /// encoding.
    ids_reassigned: bool,
    /// Nodes with an invalid ID, which require reassignment.
    nodes_requiring_id_reassignment: Vec<Rc<BookmarkNode>>,
    /// Mapping from old ID to new IDs if IDs were reassigned, in the order of the
    /// reassignments. Old IDs may repeat.
    reassigned_ids_per_old_id: Vec<(i64, i64)>,
    /// Whether the UUIDs were reassigned by the codec.
    uuids_reassigned: bool,
    /// The IDs of the nodes in the file, to find duplicates.
    ids: HashSet<i64>,
    /// The UUIDs of the nodes in the file, to find duplicates.
    uuids: HashSet<Uuid>,
    /// MD5 context used to compute the MD5 hash of all bookmark data.
    md5_hasher: Md5,
    /// SHA-256 context, which is intended to replace the MD5 one.
    sha256_hasher: Hasher,
    /// MD5 checksum computed during the last encoding.
    computed_checksum: String,
    /// SHA-256 checksum computed during the last encoding.
    computed_sha256_checksum: String,
    /// Maximum ID assigned when decoding data.
    maximum_id: i64,
}

/// The three permanent folders that [`BookmarkCodec::decode`] fills.
pub struct PermanentNodes<'a> {
    pub bookmark_bar: &'a Rc<BookmarkNode>,
    pub other: &'a Rc<BookmarkNode>,
    pub mobile: &'a Rc<BookmarkNode>,
}

impl BookmarkCodec {
    /// Creates an instance of the codec. During decoding, if the IDs in the file
    /// are not unique, IDs are reassigned to make them unique.
    pub fn new(services: BookmarkCodecServices) -> Self {
        let md5_hasher = Md5::new(&*services.obsolete_primitives);
        let sha256_hasher = Hasher::new(&*services.primitives, HashKind::Sha256);
        Self {
            services,
            ids_reassigned: false,
            nodes_requiring_id_reassignment: Vec::new(),
            reassigned_ids_per_old_id: Vec::new(),
            uuids_reassigned: false,
            ids: HashSet::new(),
            uuids: HashSet::new(),
            md5_hasher,
            sha256_hasher,
            computed_checksum: String::new(),
            computed_sha256_checksum: String::new(),
            maximum_id: 0,
        }
    }

    /// A new random version 4 UUID, from the secure random bytes of the services.
    fn generate_uuid(&self) -> Uuid {
        let mut bytes = [0u8; 16];
        self.services.random.fill(&mut bytes);
        Uuid::generate_random_v4(bytes)
    }

    /// Encodes the bookmark bar and other folders, returning the JSON value.
    /// Either none or all permanent nodes must be given. The `None` case is
    /// useful to encode sync metadata only.
    ///
    /// # Panics
    ///
    /// Panics if only some permanent nodes are given (`CHECK`).
    pub fn encode(
        &mut self,
        bookmark_bar_node: Option<&Rc<BookmarkNode>>,
        other_folder_node: Option<&Rc<BookmarkNode>>,
        mobile_folder_node: Option<&Rc<BookmarkNode>>,
        sync_metadata: Vec<u8>,
    ) -> Dict {
        self.ids_reassigned = false;
        self.uuids_reassigned = false;

        let mut main = Dict::new();
        set_at_end_or_die(&mut main, VERSION_KEY, Value::Int(CURRENT_VERSION));

        // Encode Sync metadata before the other fields, as the C++ does.
        if !sync_metadata.is_empty() {
            set_at_end_or_die(
                &mut main,
                SYNC_METADATA,
                encode_sync_metadata(&sync_metadata),
            );
        }

        self.initialize_checksum();
        let mut roots = Dict::new();
        match (bookmark_bar_node, other_folder_node, mobile_folder_node) {
            (Some(bar), Some(other), Some(mobile)) => {
                set_at_end_or_die(
                    &mut roots,
                    BOOKMARK_BAR_FOLDER_NAME_KEY,
                    Value::Dict(self.encode_node(bar)),
                );
                set_at_end_or_die(
                    &mut roots,
                    OTHER_BOOKMARK_FOLDER_NAME_KEY,
                    Value::Dict(self.encode_node(other)),
                );
                set_at_end_or_die(
                    &mut roots,
                    MOBILE_BOOKMARK_FOLDER_NAME_KEY,
                    Value::Dict(self.encode_node(mobile)),
                );
            }
            (None, None, None) => {}
            _ => panic!("either none or all permanent nodes must be given"),
        }
        self.finalize_checksum();

        set_at_end_or_die(
            &mut main,
            CHECKSUM_KEY,
            Value::String(self.computed_checksum.clone()),
        );
        if self
            .services
            .features
            .is_enabled(&ENABLE_BOOKMARK_CODEC_SHA256)
        {
            set_at_end_or_die(
                &mut main,
                CHECKSUM_SHA256_KEY,
                Value::String(self.computed_sha256_checksum.clone()),
            );
        }
        set_at_end_or_die(&mut main, ROOTS_KEY, Value::Dict(roots));
        main
    }

    /// Decodes the previously encoded value into the given permanent nodes, and
    /// sets `max_node_id` to one more than the greatest node ID. Returns whether
    /// decoding succeeded. On an error nothing is decoded, and the permanent
    /// nodes keep the children they had.
    ///
    /// `already_assigned_ids` are reserved, so that decoding does not produce
    /// nodes with these IDs. Collisions lead to reassigned IDs.
    pub fn decode(
        &mut self,
        value: &Dict,
        already_assigned_ids: HashSet<i64>,
        permanent_nodes: PermanentNodes,
        max_node_id: &mut i64,
        mut sync_metadata: Option<&mut Vec<u8>>,
    ) -> bool {
        let PermanentNodes {
            bookmark_bar: bb_node,
            other: other_folder_node,
            mobile: mobile_folder_node,
        } = permanent_nodes;
        if let Some(out) = sync_metadata.as_deref_mut() {
            out.clear();
        }
        self.ids = already_assigned_ids;
        self.maximum_id = self.ids.iter().copied().fold(0, i64::max);
        self.uuids = [
            ROOT_NODE_UUID,
            BOOKMARK_BAR_NODE_UUID,
            OTHER_BOOKMARKS_NODE_UUID,
            MOBILE_BOOKMARKS_NODE_UUID,
            MANAGED_NODE_UUID,
        ]
        .into_iter()
        .map(Uuid::parse_lowercase)
        .collect();
        self.ids_reassigned = false;
        self.uuids_reassigned = false;
        self.nodes_requiring_id_reassignment.clear();
        self.reassigned_ids_per_old_id.clear();

        let success = self.decode_helper(
            bb_node,
            other_folder_node,
            mobile_folder_node,
            value,
            sync_metadata,
        );
        self.reassign_ids_if_required();
        // The C++ adds one without a check. A maximum ID near `i64::MAX` is
        // not reachable from a file, which is limited to `MAX_VALID_NODE_ID`.
        *max_node_id = self.maximum_id.saturating_add(1);
        success
    }

    /// Whether the on-disk state was corrupt and had to be recovered: an ID or
    /// UUID collision.
    pub fn required_recovery(&self) -> bool {
        self.ids_reassigned || self.uuids_reassigned
    }

    /// Whether the IDs were reassigned during decoding. Always false after
    /// encoding.
    pub fn ids_reassigned(&self) -> bool {
        self.ids_reassigned
    }

    /// If IDs were reassigned during decoding, returns the mapping from the old
    /// (on-disk) ID to the new ones, and clears it.
    pub fn release_reassigned_ids_per_old_id(&mut self) -> Vec<(i64, i64)> {
        std::mem::take(&mut self.reassigned_ids_per_old_id)
    }

    /// The IDs that were in use during decoding, and clears them.
    pub fn release_assigned_ids(&mut self) -> HashSet<i64> {
        std::mem::take(&mut self.ids)
    }

    /// Test-only: the MD5 checksum of the last encoding.
    pub fn computed_checksum_for_test(&self) -> &str {
        &self.computed_checksum
    }

    /// Test-only: the SHA-256 checksum of the last encoding.
    pub fn computed_sha256_checksum_for_test(&self) -> &str {
        &self.computed_sha256_checksum
    }

    fn encode_node(&mut self, node: &BookmarkNode) -> Dict {
        let id = node.id().to_string();
        let title = node.get_title();
        let meta_info_map = node.get_meta_info_map();
        let is_url = node.is_url();

        let mut value = Dict::new();
        if !is_url {
            // Update the folder checksum before recursing into the children, to
            // keep the pre-order traversal checksum.
            self.update_checksum_with_folder_node(&id, &title);
            let children: List = node
                .children()
                .iter()
                .map(|child| Value::Dict(self.encode_node(child)))
                .collect();
            set_at_end_or_die(&mut value, CHILDREN_KEY, Value::List(children));
        }
        set_at_end_or_die(
            &mut value,
            DATE_ADDED_KEY,
            Value::from(to_microseconds_since_windows_epoch(node.date_added()).to_string()),
        );
        set_at_end_or_die(
            &mut value,
            DATE_LAST_USED,
            Value::from(to_microseconds_since_windows_epoch(node.date_last_used()).to_string()),
        );
        if !is_url {
            set_at_end_or_die(
                &mut value,
                DATE_MODIFIED_KEY,
                Value::from(
                    to_microseconds_since_windows_epoch(node.date_folder_modified()).to_string(),
                ),
            );
        }
        set_at_end_or_die(
            &mut value,
            GUID_KEY,
            Value::from(node.uuid().as_lowercase_string()),
        );
        set_at_end_or_die(&mut value, ID_KEY, Value::from(id.as_str()));
        if let Some(map) = &meta_info_map {
            set_at_end_or_die(&mut value, META_INFO, Value::Dict(encode_meta_info(map)));
        }
        let name = String::from_utf16_lossy(&title);
        set_at_end_or_die(&mut value, NAME_KEY, Value::from(name));
        set_at_end_or_die(
            &mut value,
            TYPE_KEY,
            Value::from(if is_url { TYPE_URL } else { TYPE_FOLDER }),
        );
        if is_url {
            // The checksum takes the spec bytes as they are, as the C++ does. Only
            // the JSON text replaces the bytes that are not UTF-8.
            let node_url = node.url();
            let spec = node_url.possibly_invalid_spec();
            let url = String::from_utf8_lossy(spec).into_owned();
            set_at_end_or_die(&mut value, URL_KEY, Value::from(url.as_str()));
            self.update_checksum_with_url_node(&id, &title, spec);
        }
        value
    }

    fn decode_helper(
        &mut self,
        bb_node: &Rc<BookmarkNode>,
        other_folder_node: &Rc<BookmarkNode>,
        mobile_folder_node: &Rc<BookmarkNode>,
        value: &Dict,
        sync_metadata: Option<&mut Vec<u8>>,
    ) -> bool {
        let Some(version) = value.get(VERSION_KEY).and_then(Value::as_int) else {
            return false;
        };
        if version != CURRENT_VERSION {
            // Unknown version.
            return false;
        }
        if let Some(out) = sync_metadata {
            if let Some(base64_text) = value.get(SYNC_METADATA).and_then(Value::as_str) {
                if let Some(bytes) = base64_decode(base64_text) {
                    *out = bytes;
                }
            }
        }

        // No roots, or invalid type for roots.
        let Some(roots) = value.get(ROOTS_KEY).and_then(Value::as_dict) else {
            return false;
        };
        let bb_value = roots
            .get(BOOKMARK_BAR_FOLDER_NAME_KEY)
            .and_then(Value::as_dict);
        let other_value = roots
            .get(OTHER_BOOKMARK_FOLDER_NAME_KEY)
            .and_then(Value::as_dict);
        let mobile_value = roots
            .get(MOBILE_BOOKMARK_FOLDER_NAME_KEY)
            .and_then(Value::as_dict);
        let (Some(bb_value), Some(other_value), Some(mobile_value)) =
            (bb_value, other_value, mobile_value)
        else {
            return false;
        };
        if !is_valid_permanent_folder_dict(bb_value)
            || !is_valid_permanent_folder_dict(other_value)
            || !is_valid_permanent_folder_dict(mobile_value)
        {
            return false;
        }

        self.decode_node(bb_value, None, Some(Rc::clone(bb_node)));
        self.decode_node(other_value, None, Some(Rc::clone(other_folder_node)));
        self.decode_node(mobile_value, None, Some(Rc::clone(mobile_folder_node)));

        // The title is persisted and restored from the file, so it is reset to
        // the localized name.
        bb_node.set_title(&self.services.names.bookmark_bar_folder_name());
        other_folder_node.set_title(&self.services.names.other_folder_name());
        mobile_folder_node.set_title(&self.services.names.mobile_folder_name());
        true
    }

    fn decode_children(&mut self, child_value_list: &List, parent: &Rc<BookmarkNode>) {
        for child_value in child_value_list {
            if let Value::Dict(child) = child_value {
                self.decode_node(child, Some(parent), None);
            }
        }
    }

    /// Decodes the node from `value`. If `node` is `None`, a node is created and
    /// added to `parent`, which must then be given. Otherwise `node` is used.
    ///
    /// # Panics
    ///
    /// Panics on the same invalid combinations as the C++ `CHECK`s: neither or
    /// both of `node` and `parent` given, or a bad value for a given node.
    fn decode_node(
        &mut self,
        value: &Dict,
        parent: Option<&Rc<BookmarkNode>>,
        node: Option<Rc<BookmarkNode>>,
    ) {
        assert!(node.is_some() || parent.is_some(), "CHECK(node || parent)");
        assert!(
            node.is_none() || parent.is_none(),
            "CHECK(!node || !parent)"
        );

        // `id` keeps the partly parsed value on failure, as in C++.
        let mut id: i64 = 0;
        let mut id_requires_reassignment = true;
        if let Some(string) = value.get(ID_KEY).and_then(Value::as_str) {
            let (parsed, valid) = string_to_int64(string);
            id = parsed;
            if valid && id > 0 && id <= MAX_VALID_NODE_ID && self.ids.insert(id) {
                id_requires_reassignment = false;
                self.maximum_id = self.maximum_id.max(id);
            }
        }

        let title: Vec<u16> = value
            .get(NAME_KEY)
            .and_then(Value::as_str)
            .unwrap_or("")
            .encode_utf16()
            .collect();

        let mut uuid = Uuid::default();
        // The UUIDs of permanent nodes are hard-coded, so they are not checked.
        if node.is_none() {
            // UUIDs can be empty for bookmarks that were created before UUIDs
            // were required. An invalid or duplicate UUID is replaced too.
            uuid =
                parse_case_insensitive(value.get(GUID_KEY).and_then(Value::as_str).unwrap_or(""));
            if !uuid.is_valid() {
                uuid = self.generate_uuid();
                self.uuids_reassigned = true;
            }
            if uuid.as_lowercase_string() == BANNED_UUID_DUE_TO_PAST_SYNC_BUG {
                uuid = self.generate_uuid();
                self.uuids_reassigned = true;
            }
            // Guard against UUID collisions, which would violate the invariant
            // that each UUID is unique.
            if !self.uuids.insert(uuid) {
                uuid = self.generate_uuid();
                self.uuids_reassigned = true;
                self.uuids.insert(uuid);
            }
        }

        let Some(type_string) = value.get(TYPE_KEY).and_then(Value::as_str) else {
            assert!(node.is_none());
            return;
        };
        if type_string != TYPE_URL && type_string != TYPE_FOLDER {
            // Unknown type.
            assert!(node.is_none());
            return;
        }

        let node = if type_string == TYPE_URL {
            let Some(url_string) = value.get(URL_KEY).and_then(Value::as_str) else {
                assert!(node.is_none());
                return;
            };
            let url: GURL = gurl(url_string);
            let had_node = node.is_some();
            let node = match node {
                None if url.is_valid() => {
                    assert!(uuid.is_valid());
                    BookmarkNode::new(id, uuid, url, &*self.services.clock)
                }
                _ => {
                    // Node invalid. A given node is a `CHECK` failure.
                    assert!(!had_node, "CHECK(!node)");
                    return;
                }
            };
            if let Some(parent) = parent {
                parent.add(Rc::clone(&node));
            }
            node
        } else {
            let Some(child_values) = value.get(CHILDREN_KEY).and_then(Value::as_list) else {
                assert!(node.is_none());
                return;
            };
            let node = match node {
                None => {
                    assert!(uuid.is_valid());
                    BookmarkNode::new(id, uuid, GURL::default(), &*self.services.clock)
                }
                // If a new node is not created, the ID is assigned to the existing one.
                Some(node) => {
                    node.set_id(id);
                    node
                }
            };
            node.set_date_folder_modified(
                find_microseconds_since_windows_epoch(value, DATE_MODIFIED_KEY)
                    .unwrap_or_else(|| self.services.clock.now()),
            );
            if let Some(parent) = parent {
                parent.add(Rc::clone(&node));
            }
            self.decode_children(child_values, &node);
            node
        };

        if id_requires_reassignment {
            self.nodes_requiring_id_reassignment.push(Rc::clone(&node));
        }
        node.set_title(&title);
        node.set_date_added(
            find_microseconds_since_windows_epoch(value, DATE_ADDED_KEY)
                .unwrap_or_else(|| self.services.clock.now()),
        );
        node.set_date_last_used(
            find_microseconds_since_windows_epoch(value, DATE_LAST_USED).unwrap_or_default(),
        );
        let mut meta_info_map = MetaInfoMap::new();
        if self.decode_meta_info(value, &mut meta_info_map) {
            node.set_meta_info_map(&meta_info_map);
        }
    }

    /// Decodes the meta info of `value` into `meta_info_map`, which is cleared
    /// first. Returns false if the meta info is present but malformed.
    fn decode_meta_info(&self, value: &Dict, meta_info_map: &mut MetaInfoMap) -> bool {
        meta_info_map.clear();
        let Some(meta_info) = value.get(META_INFO) else {
            return true;
        };
        // Meta info used to be stored as a serialized dictionary, so a string is
        // parsed as one.
        let deserialized;
        let meta_info = match meta_info.as_str() {
            Some(text) => {
                deserialized = Value::from_json(text);
                match &deserialized {
                    Some(parsed) => parsed,
                    None => return false,
                }
            }
            None => meta_info,
        };
        // Either way it should now be a (possibly nested) dictionary.
        let Value::Dict(dict) = meta_info else {
            return false;
        };
        decode_meta_info_helper(dict, "", meta_info_map);
        true
    }

    /// Reassigns the IDs of the nodes that need it, if any.
    fn reassign_ids_if_required(&mut self) {
        if self.nodes_requiring_id_reassignment.is_empty() {
            return;
        }
        for node in std::mem::take(&mut self.nodes_requiring_id_reassignment) {
            let old_id = node.id();
            // See `decode` for the overflow.
            self.maximum_id = self.maximum_id.saturating_add(1);
            node.set_id(self.maximum_id);
            self.reassigned_ids_per_old_id
                .push((old_id, self.maximum_id));
            self.ids.insert(self.maximum_id);
        }
        self.ids_reassigned = true;
    }

    fn update_checksum_bytes(&mut self, data: &[u8]) {
        self.md5_hasher.update(data);
        self.sha256_hasher.update(data);
    }

    /// Updates the checksums with the UTF-16 text in host byte order.
    fn update_checksum_utf16(&mut self, text: &[u16]) {
        let bytes: Vec<u8> = text.iter().flat_map(|unit| unit.to_ne_bytes()).collect();
        self.update_checksum_bytes(&bytes);
    }

    fn update_checksum_with_url_node(&mut self, id: &str, title: &[u16], url: &[u8]) {
        self.update_checksum_bytes(id.as_bytes());
        self.update_checksum_utf16(title);
        self.update_checksum_bytes(TYPE_URL.as_bytes());
        self.update_checksum_bytes(url);
    }

    fn update_checksum_with_folder_node(&mut self, id: &str, title: &[u16]) {
        self.update_checksum_bytes(id.as_bytes());
        self.update_checksum_utf16(title);
        self.update_checksum_bytes(TYPE_FOLDER.as_bytes());
    }

    fn initialize_checksum(&mut self) {
        self.md5_hasher = Md5::new(&*self.services.obsolete_primitives);
        self.sha256_hasher = Hasher::new(&*self.services.primitives, HashKind::Sha256);
    }

    fn finalize_checksum(&mut self) {
        let md5 = self.md5_hasher.finish();
        self.computed_checksum = hex_encode_lower(&md5);
        let mut digest = [0u8; crypto_s1::hash::SHA256_SIZE];
        self.sha256_hasher.finish(&mut digest);
        self.computed_sha256_checksum = hex_encode_lower(&digest);
    }
}

/// `EncodeMetaInfo`: the map as a dictionary of strings.
fn encode_meta_info(map: &MetaInfoMap) -> Dict {
    map.iter()
        .map(|(key, value)| (key.clone(), Value::from(value.as_str())))
        .collect()
}

/// `DecodeMetaInfoHelper`: flattens nested dictionaries into dotted keys.
/// Deprecated `stars.` keys are skipped, and non-string leaves are ignored.
fn decode_meta_info_helper(dict: &Dict, prefix: &str, meta_info_map: &mut MetaInfoMap) {
    for (key, value) in dict {
        // Deprecated keys should be excluded after removing enhanced bookmarks.
        if key.starts_with("stars.") {
            continue;
        }
        match value {
            Value::Dict(nested) => {
                decode_meta_info_helper(nested, &format!("{prefix}{key}."), meta_info_map);
            }
            Value::String(text) => {
                meta_info_map.insert(format!("{prefix}{key}"), text.clone());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use components_bookmarks_s2::bookmark_node::PermanentFolderNames;
    use crypto_s1::primitives::{HashState, Primitives};
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::Cell;
    use third_party_api::crypto::SecureRandom;

    /// A test-only source of random bytes: a counter, so that the UUIDs of the
    /// tests are distinct and the runs are repeatable. It is not random.
    #[derive(Default)]
    struct CounterRandom(Cell<u64>);

    impl SecureRandom for CounterRandom {
        fn fill(&self, out: &mut [u8]) {
            let n = self.0.get();
            self.0.set(n + 1);
            let counter = n.to_le_bytes();
            for (i, byte) in out.iter_mut().enumerate() {
                *byte = counter.get(i).copied().unwrap_or(0xa5);
            }
        }
    }

    /// The names of the permanent folders in the tests.
    struct TestNames;

    impl PermanentFolderNames for TestNames {
        fn bookmark_bar_folder_name(&self) -> Vec<u16> {
            utf16("Bookmarks bar")
        }

        fn other_folder_name(&self) -> Vec<u16> {
            utf16("Other bookmarks")
        }

        fn mobile_folder_name(&self) -> Vec<u16> {
            utf16("Mobile bookmarks")
        }
    }

    /// A test-only stand-in for the MD5 primitive: the first 16 bytes of the
    /// reference SHA-256. It is not MD5. The tests here compare checksums of the
    /// same encoding, and do not compare their values, which the golden-file
    /// tests would need.
    struct StandInMd5Primitives;

    /// The state of [`StandInMd5Primitives`].
    struct TruncatedHash(Box<dyn HashState>);

    impl HashState for TruncatedHash {
        fn update(&mut self, data: &[u8]) {
            self.0.update(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            let mut digest = self.0.finish();
            digest.truncate(16);
            digest
        }

        fn digest_size(&self) -> usize {
            16
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(TruncatedHash(self.0.clone_state()))
        }
    }

    impl ObsoletePrimitives for StandInMd5Primitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            panic!("SHA-1 is not used by these tests")
        }

        fn md5_start(&self) -> Box<dyn HashState> {
            Box::new(TruncatedHash(
                ReferencePrimitives.hash_start(HashKind::Sha256),
            ))
        }

        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn crypto_s1::primitives::HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn services(clock: Rc<dyn Clock>, features: FeatureList) -> BookmarkCodecServices {
        BookmarkCodecServices {
            clock,
            features,
            random: Rc::new(CounterRandom::default()),
            primitives: Rc::new(ReferencePrimitives),
            obsolete_primitives: Rc::new(StandInMd5Primitives),
            names: Rc::new(TestNames),
        }
    }

    fn codec() -> BookmarkCodec {
        let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
        BookmarkCodec::new(services(clock, FeatureList::default()))
    }

    /// A bookmark model for the tests: the permanent folders, with the IDs 1, 2
    /// and 3, and a counter for the IDs of new nodes, as `BookmarkModel` has.
    struct TestModel {
        clock: Rc<dyn Clock>,
        root: Rc<BookmarkNode>,
        bar: Rc<BookmarkNode>,
        other: Rc<BookmarkNode>,
        mobile: Rc<BookmarkNode>,
        next_node_id: i64,
    }

    impl TestModel {
        fn new() -> Self {
            let clock: Rc<dyn Clock> = Rc::new(TestClock::default());
            let names = TestNames;
            let bar = BookmarkNode::create_bookmark_bar(1, false, &names, &*clock);
            let other = BookmarkNode::create_other_bookmarks(2, false, &names, &*clock);
            let mobile = BookmarkNode::create_mobile_bookmarks(3, false, &names, &*clock);
            let root = BookmarkNode::new(
                0,
                Uuid::parse_lowercase(ROOT_NODE_UUID),
                GURL::default(),
                &*clock,
            );
            root.add(Rc::clone(&bar));
            root.add(Rc::clone(&other));
            root.add(Rc::clone(&mobile));
            Self {
                clock,
                root,
                bar,
                other,
                mobile,
                next_node_id: 4,
            }
        }

        fn allocate(&mut self) -> (i64, Uuid) {
            let id = self.next_node_id;
            self.next_node_id += 1;
            let mut bytes = [0xa5u8; 16];
            bytes[..8].copy_from_slice(&(id as u64).to_le_bytes());
            (id, Uuid::generate_random_v4(bytes))
        }

        fn add_url(
            &mut self,
            parent: &Rc<BookmarkNode>,
            index: usize,
            title: &str,
            url: &str,
        ) -> Rc<BookmarkNode> {
            let (id, uuid) = self.allocate();
            let node = BookmarkNode::new(id, uuid, gurl(url), &*self.clock);
            node.set_title(&utf16(title));
            node.set_date_added(self.clock.now());
            parent.add_at(Rc::clone(&node), index)
        }

        fn add_folder(
            &mut self,
            parent: &Rc<BookmarkNode>,
            index: usize,
            title: &str,
        ) -> Rc<BookmarkNode> {
            let (id, uuid) = self.allocate();
            let node = BookmarkNode::new(id, uuid, GURL::default(), &*self.clock);
            node.set_title(&utf16(title));
            node.set_date_added(self.clock.now());
            parent.add_at(Rc::clone(&node), index)
        }
    }

    fn model1() -> TestModel {
        let mut model = TestModel::new();
        let bar = Rc::clone(&model.bar);
        model.add_url(&bar, 0, "url1", "http://www.url1.com");
        model
    }

    fn model2() -> TestModel {
        let mut model = model1();
        let bar = Rc::clone(&model.bar);
        model.add_url(&bar, 1, "url2", "http://www.url2.com");
        model
    }

    fn model3() -> TestModel {
        let mut model = TestModel::new();
        let bar = Rc::clone(&model.bar);
        model.add_url(&bar, 0, "url1", "http://www.url1.com");
        let folder1 = model.add_folder(&bar, 1, "folder1");
        model.add_url(&folder1, 0, "url2", "http://www.url2.com");
        model
    }

    fn encode_model(model: &TestModel, codec: &mut BookmarkCodec, sync: Vec<u8>) -> Dict {
        assert!(codec.computed_checksum_for_test().is_empty());
        assert!(codec.computed_sha256_checksum_for_test().is_empty());
        let value = codec.encode(
            Some(&model.bar),
            Some(&model.other),
            Some(&model.mobile),
            sync,
        );
        assert!(!codec.computed_checksum_for_test().is_empty());
        value
    }

    fn encode(model: &TestModel) -> Dict {
        encode_model(model, &mut codec(), Vec::new())
    }

    fn decode_into(
        codec: &mut BookmarkCodec,
        value: &Dict,
        already_assigned_ids: HashSet<i64>,
        model: &mut TestModel,
        sync: Option<&mut Vec<u8>>,
    ) -> bool {
        let mut max_id = 0;
        let ok = codec.decode(
            value,
            already_assigned_ids,
            PermanentNodes {
                bookmark_bar: &model.bar,
                other: &model.other,
                mobile: &model.mobile,
            },
            &mut max_id,
            sync,
        );
        model.next_node_id = max_id;
        ok
    }

    fn decode_new(value: &Dict) -> (bool, TestModel, BookmarkCodec) {
        let mut codec = codec();
        let mut model = TestModel::new();
        let ok = decode_into(&mut codec, value, HashSet::new(), &mut model, None);
        (ok, model, codec)
    }

    fn dict_mut<'a>(dict: &'a mut Dict, key: &str) -> &'a mut Dict {
        match dict.get_mut(key) {
            Some(Value::Dict(inner)) => inner,
            other => panic!("{key} is not a dictionary: {other:?}"),
        }
    }

    /// `GetBookmarksBarChildValue`: the child at `index` of the bookmark bar.
    fn bar_child_mut(value: &mut Dict, index: usize) -> &mut Dict {
        let roots = dict_mut(value, ROOTS_KEY);
        let bar = dict_mut(roots, BOOKMARK_BAR_FOLDER_NAME_KEY);
        match bar.get_mut(CHILDREN_KEY) {
            Some(Value::List(children)) => match &mut children[index] {
                Value::Dict(child) => child,
                other => panic!("child is not a dictionary: {other:?}"),
            },
            other => panic!("children are not a list: {other:?}"),
        }
    }

    fn assert_nodes_equal(expected: &BookmarkNode, actual: &BookmarkNode) {
        assert_eq!(expected.id(), actual.id());
        assert_eq!(expected.uuid(), actual.uuid());
        assert_eq!(expected.get_title(), actual.get_title());
        assert_eq!(expected.is_url(), actual.is_url());
        assert_eq!(expected.date_added(), actual.date_added());
        if expected.is_url() {
            assert_eq!(expected.url(), actual.url());
        } else {
            assert_eq!(
                expected.date_folder_modified(),
                actual.date_folder_modified()
            );
            let expected_children = expected.children();
            let actual_children = actual.children();
            assert_eq!(expected_children.len(), actual_children.len());
            for (e, a) in expected_children.iter().zip(actual_children.iter()) {
                assert_nodes_equal(e, a);
            }
        }
    }

    fn assert_models_equal(expected: &TestModel, actual: &TestModel) {
        assert_nodes_equal(&expected.bar, &actual.bar);
        assert_nodes_equal(&expected.other, &actual.other);
        assert_nodes_equal(&expected.mobile, &actual.mobile);
    }

    fn check_ids(node: &BookmarkNode, assigned: &mut HashSet<i64>) {
        assert!(assigned.insert(node.id()), "duplicate id {}", node.id());
        for child in node.children().iter() {
            check_ids(child, assigned);
        }
    }

    fn expect_ids_unique(model: &TestModel) {
        let mut assigned = HashSet::new();
        check_ids(&model.bar, &mut assigned);
        check_ids(&model.other, &mut assigned);
        check_ids(&model.mobile, &mut assigned);
    }

    #[test]
    fn encode_decode_test() {
        let model_to_encode = model1();
        let value = encode(&model_to_encode);
        let (ok, _, _) = decode_new(&value);
        assert!(ok);
    }

    /// Regression test for crbug.com/1232410: a node without an ID decodes.
    #[test]
    fn decode_with_no_id() {
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        assert!(dict_mut_remove(bar_child_mut(&mut value, 0), ID_KEY));
        let (ok, _, _) = decode_new(&value);
        assert!(ok);
    }

    fn dict_mut_remove(dict: &mut Dict, key: &str) -> bool {
        dict.remove(key).is_some()
    }

    #[test]
    fn persist_ids_test() {
        let model_to_encode = model3();
        let model_value = encode(&model_to_encode);
        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &model_value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert!(!decoder.required_recovery());
        assert_models_equal(&model_to_encode, &decoded_model);

        // Add more items to the decoded model, and check that the IDs persist.
        let bar = Rc::clone(&decoded_model.bar);
        let index = bar.children().len();
        decoded_model.add_url(&bar, index, "url3", "http://www.url3.com");
        let index = bar.children().len();
        let folder2 = decoded_model.add_folder(&bar, index, "folder2");
        decoded_model.add_url(&folder2, 0, "url4", "http://www.url4.com");

        let model_value2 = encode(&decoded_model);
        let mut decoder2 = codec();
        let mut decoded_model2 = TestModel::new();
        assert!(decode_into(
            &mut decoder2,
            &model_value2,
            HashSet::new(),
            &mut decoded_model2,
            None
        ));
        assert!(!decoder2.required_recovery());
        assert_models_equal(&decoded_model, &decoded_model2);
    }

    #[test]
    fn cannot_decode_model_with_permanent_folder_missing_children() {
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        let roots = dict_mut(&mut value, ROOTS_KEY);
        let other = dict_mut(roots, OTHER_BOOKMARK_FOLDER_NAME_KEY);
        assert!(dict_mut_remove(other, CHILDREN_KEY));

        // A missing `children` list on a permanent folder fails without
        // populating the earlier permanent folders.
        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(!decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert!(decoded_model.bar.children().is_empty());
        assert!(decoder.release_assigned_ids().is_empty());
    }

    #[test]
    fn cannot_decode_model_with_permanent_folder_wrong_type() {
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        let roots = dict_mut(&mut value, ROOTS_KEY);
        let bb = dict_mut(roots, BOOKMARK_BAR_FOLDER_NAME_KEY);
        bb.insert(TYPE_KEY.to_owned(), Value::from(TYPE_URL));
        let (ok, _, _) = decode_new(&value);
        assert!(!ok);
    }

    #[test]
    fn reassign_extreme_id() {
        let model_to_encode = model2();
        let mut value = encode(&model_to_encode);
        bar_child_mut(&mut value, 0).insert(ID_KEY.to_owned(), Value::from(i64::MAX.to_string()));

        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert!(decoder.ids_reassigned());
        assert!(decoder.required_recovery());
        let bar_children = decoded_model.bar.children();
        assert_eq!(bar_children.len(), 2);
        assert_eq!(bar_children[0].id(), 6);
        assert_eq!(bar_children[1].id(), 5);
        assert_eq!(decoded_model.next_node_id, 7);
        drop(bar_children);
        expect_ids_unique(&decoded_model);
    }

    #[test]
    fn encode_and_decode_meta_info() {
        let model = model1();
        let child = model.bar.children()[0].clone();
        assert!(child.set_meta_info("node_info", "value1"));
        let value = encode(&model);

        let (ok, decoded, _) = decode_new(&value);
        assert!(ok);
        assert_eq!(decoded.root.get_meta_info("other_key"), None);
        let bbn = &decoded.bar;
        assert_eq!(bbn.children().len(), 1);
        let child = bbn.children()[0].clone();
        assert_eq!(child.get_meta_info("node_info").as_deref(), Some("value1"));
        assert_eq!(child.get_meta_info("other_key"), None);
    }

    #[test]
    fn encode_and_decode_multi_key_meta_info() {
        let model = model3();
        let url1 = model.bar.children()[0].clone();
        let folder1 = model.bar.children()[1].clone();
        assert!(url1.set_meta_info("z_key", "url_z"));
        assert!(url1.set_meta_info("a_key", "url_a"));
        assert!(folder1.set_meta_info("b_key", "folder_b"));
        assert!(folder1.set_meta_info("a_key", "folder_a"));
        let encoded = encode(&model);

        let (ok, decoded, _) = decode_new(&encoded);
        assert!(ok);
        assert_models_equal(&model, &decoded);
        let bar_children = decoded.bar.children();
        assert_eq!(
            bar_children[0].get_meta_info("a_key").as_deref(),
            Some("url_a")
        );
        assert_eq!(
            bar_children[0].get_meta_info("z_key").as_deref(),
            Some("url_z")
        );
        assert_eq!(
            bar_children[1].get_meta_info("a_key").as_deref(),
            Some("folder_a")
        );
        assert_eq!(
            bar_children[1].get_meta_info("b_key").as_deref(),
            Some("folder_b")
        );
    }

    #[test]
    fn encode_and_decode_sync_metadata() {
        let model = model1();
        // The metadata is a serialized proto, so it can hold any bytes.
        let sync_metadata = b"a/2'\"".to_vec();
        let value = encode_model(&model, &mut codec(), sync_metadata.clone());

        let mut decoded_sync = Vec::new();
        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            Some(&mut decoded_sync)
        ));
        assert_eq!(decoded_sync, sync_metadata);
    }

    #[test]
    fn encode_and_decode_sync_metadata_without_permanent_nodes() {
        // The metadata is a serialized proto, so it can hold any bytes.
        let sync_metadata = b"a/2'\"".to_vec();
        let mut encoder = codec();
        let value = encoder.encode(None, None, None, sync_metadata.clone());
        assert!(!encoder.computed_checksum_for_test().is_empty());

        // The decoder reports a failure, although the metadata is still decoded.
        let mut decoded_sync = Vec::new();
        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(!decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            Some(&mut decoded_sync)
        ));
        assert_eq!(decoded_sync, sync_metadata);
    }

    #[test]
    fn encode_and_decode_guid() {
        let model = model2();
        let value = encode(&model);

        let (ok, decoded, _) = decode_new(&value);
        assert!(ok);
        assert_models_equal(&model, &decoded);
        assert_eq!(
            model.bar.children()[0].uuid(),
            decoded.bar.children()[0].uuid()
        );
        assert_eq!(
            model.bar.children()[1].uuid(),
            decoded.bar.children()[1].uuid()
        );
    }

    #[test]
    fn reassign_empty_uuid() {
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        let (ok, _, first) = decode_new(&value);
        assert!(ok);
        assert!(!first.required_recovery());

        let original = bar_child_mut(&mut value, 0)
            .get(GUID_KEY)
            .and_then(Value::as_str)
            .expect("guid")
            .to_owned();
        bar_child_mut(&mut value, 0).insert(GUID_KEY.to_owned(), Value::from(""));
        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        let original_uuid = parse_case_insensitive(&original);
        assert!(original_uuid.is_valid());
        let child_uuid = decoded_model.bar.children()[0].uuid();
        assert_ne!(original_uuid, child_uuid);
        assert!(child_uuid.is_valid());
        assert!(decoder.required_recovery());
    }

    #[test]
    fn reassign_missing_uuid() {
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        let (ok, _, first) = decode_new(&value);
        assert!(ok);
        assert!(!first.required_recovery());

        let original = bar_child_mut(&mut value, 0)
            .get(GUID_KEY)
            .and_then(Value::as_str)
            .expect("guid")
            .to_owned();
        assert!(dict_mut_remove(bar_child_mut(&mut value, 0), GUID_KEY));
        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        let original_uuid = parse_case_insensitive(&original);
        assert!(original_uuid.is_valid());
        let child_uuid = decoded_model.bar.children()[0].uuid();
        assert_ne!(original_uuid, child_uuid);
        assert!(child_uuid.is_valid());
        assert!(decoder.required_recovery());
    }

    #[test]
    fn reassign_invalid_uuid() {
        let invalid_guid = "0000";
        assert!(!parse_case_insensitive(invalid_guid).is_valid());
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        bar_child_mut(&mut value, 0).insert(GUID_KEY.to_owned(), Value::from(invalid_guid));

        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert!(decoder.required_recovery());
        assert!(decoded_model.bar.children()[0].uuid().is_valid());
    }

    #[test]
    fn reassign_duplicate_uuid() {
        let model_to_encode = model2();
        let mut value = encode(&model_to_encode);
        let child1_uuid = bar_child_mut(&mut value, 0)
            .get(GUID_KEY)
            .and_then(Value::as_str)
            .expect("guid")
            .to_owned();
        bar_child_mut(&mut value, 1).insert(GUID_KEY.to_owned(), Value::from(child1_uuid.as_str()));

        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert!(decoder.required_recovery());
        let bar_children = decoded_model.bar.children();
        assert_ne!(bar_children[0].uuid(), bar_children[1].uuid());
    }

    #[test]
    fn reassign_banned_uuid() {
        let banned_guid = Uuid::parse_lowercase(BANNED_UUID_DUE_TO_PAST_SYNC_BUG);
        assert!(banned_guid.is_valid());
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        bar_child_mut(&mut value, 0).insert(
            GUID_KEY.to_owned(),
            Value::from(banned_guid.as_lowercase_string()),
        );

        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert!(decoder.required_recovery());
        let child_uuid = decoded_model.bar.children()[0].uuid();
        assert!(child_uuid.is_valid());
        assert_ne!(child_uuid, banned_guid);
    }

    #[test]
    fn reassign_permanent_node_duplicate_uuid() {
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        bar_child_mut(&mut value, 0).insert(GUID_KEY.to_owned(), Value::from(ROOT_NODE_UUID));

        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert!(decoder.required_recovery());
        assert_ne!(
            Uuid::parse_lowercase(ROOT_NODE_UUID),
            decoded_model.bar.children()[0].uuid()
        );
    }

    #[test]
    fn canonicalize_uuid() {
        let guid = Uuid::generate_random_v4([0x42; 16]);
        let upper_case_guid = guid.as_lowercase_string().to_ascii_uppercase();
        let model_to_encode = model1();
        let mut value = encode(&model_to_encode);
        // A capitalized UUID, as an older version could have written it.
        bar_child_mut(&mut value, 0).insert(GUID_KEY.to_owned(), Value::from(upper_case_guid));

        let mut decoder = codec();
        let mut decoded_model = TestModel::new();
        assert!(decode_into(
            &mut decoder,
            &value,
            HashSet::new(),
            &mut decoded_model,
            None
        ));
        assert_eq!(guid, decoded_model.bar.children()[0].uuid());
    }
}
