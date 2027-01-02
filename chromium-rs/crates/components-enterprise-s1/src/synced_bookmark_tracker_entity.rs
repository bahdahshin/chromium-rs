// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync_bookmarks/synced_bookmark_tracker_entity.{h,cc}`.
//!
//! The C++ class holds a raw pointer to a `bookmarks::BookmarkNode`, which
//! lives in the bookmark model and is not in this crate. The class is generic
//! over the node handle `N` instead, and `None` is the null pointer of a
//! tombstone.
//!
//! The metadata hashes specifics, so the methods that call it take the hashing
//! primitives. `ProcessorEntityMetadata::record_local_deletion` takes the
//! Chromium version string that `version_info` gives in C++, so the deletion
//! takes it too.

use std::mem::size_of;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitResponseData, UpdateResponseData,
};
use components_sync_s9::processor_entity_metadata::ProcessorEntityMetadata;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// `base::PassKey<SyncedBookmarkTracker>`: a token that only the tracker may
/// hold. The tracker's crate creates it with [`PassKey::for_tracker`], and
/// nothing else in this crate does.
#[derive(Debug)]
pub struct PassKey(());

impl PassKey {
    /// Creates the token. Only the `SyncedBookmarkTracker` may call this.
    pub const fn for_tracker() -> Self {
        Self(())
    }
}

/// `sync_bookmarks::SyncedBookmarkTrackerEntity`, with the node handle `N`.
#[derive(Debug)]
pub struct SyncedBookmarkTrackerEntity<N> {
    /// `None` for tombstones.
    bookmark_node: Option<N>,
    /// Serializable Sync metadata.
    metadata: ProcessorEntityMetadata,
    /// Whether there could be a commit sent to the server for this entity. It
    /// protects against sending tombstones for entities that have never been
    /// sent. It is false until the first commit request is sent.
    commit_may_have_started: bool,
}

impl<N> SyncedBookmarkTrackerEntity<N> {
    /// `SyncedBookmarkTrackerEntity(bookmark_node, entity_metadata)`.
    /// `bookmark_node` is `None` for tombstones.
    pub fn new(bookmark_node: Option<N>, entity_metadata: ProcessorEntityMetadata) -> Self {
        if bookmark_node.is_some() {
            debug_assert!(!entity_metadata.is_deleted());
        } else {
            debug_assert!(entity_metadata.is_deleted());
        }
        Self {
            bookmark_node,
            metadata: entity_metadata,
            commit_may_have_started: false,
        }
    }

    /// `IsDeleted()`: the entity is a tombstone.
    pub fn is_deleted(&self) -> bool {
        self.metadata.is_deleted()
    }

    /// `IsUnsynced()`: the data is out of sync with the server.
    pub fn is_unsynced(&self) -> bool {
        self.metadata.is_unsynced()
    }

    /// `IsUnsyncedLocalCreation()`.
    pub fn is_unsynced_local_creation(&self) -> bool {
        self.metadata.is_unsynced_local_creation()
    }

    /// `IsVersionAlreadyKnown(update_version)`.
    pub fn is_version_already_known(&self, update_version: i64) -> bool {
        self.metadata.is_version_already_known(update_version)
    }

    /// `MatchesData(data)`: the specifics hash and the parent information
    /// match `data`.
    pub fn matches_data(&self, primitives: &dyn ObsoletePrimitives, data: &EntityData) -> bool {
        self.metadata.matches_data(primitives, data)
    }

    /// `MatchesBaseData(data)`.
    pub fn matches_base_data(
        &self,
        primitives: &dyn ObsoletePrimitives,
        data: &EntityData,
    ) -> bool {
        self.metadata.matches_base_data(primitives, data)
    }

    /// `MatchesSpecificsHash(specifics)`.
    pub fn matches_specifics_hash(
        &self,
        primitives: &dyn ObsoletePrimitives,
        specifics: &EntitySpecifics,
    ) -> bool {
        self.metadata.matches_specifics_hash(primitives, specifics)
    }

    /// `MatchesFaviconHash(favicon_png_bytes)`. The favicon is binary data, so
    /// it is a byte slice.
    pub fn matches_favicon_hash(&self, favicon_png_bytes: &[u8]) -> bool {
        self.metadata.matches_favicon_hash(favicon_png_bytes)
    }

    /// `bookmark_node()`: the node, or `None` for tombstones.
    pub fn bookmark_node(&self) -> Option<&N> {
        self.bookmark_node.as_ref()
    }

    /// `metadata()`: the proto of the metadata.
    pub fn metadata(&self) -> &EntityMetadata {
        self.metadata.proto()
    }

    /// `commit_may_have_started()`.
    pub fn commit_may_have_started(&self) -> bool {
        self.commit_may_have_started
    }

    /// `MarkCommitMayHaveStarted()`.
    pub fn mark_commit_may_have_started(&mut self) {
        self.commit_may_have_started = true;
    }

    /// `GetClientTagHash()`.
    pub fn get_client_tag_hash(&self) -> ClientTagHash {
        self.metadata.get_client_tag_hash()
    }

    /// `RecordLocalUpdate(specifics, modification_time)`.
    ///
    /// # Panics
    ///
    /// Panics if the entity is a tombstone, as the C++ `CHECK` does.
    pub fn record_local_update(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        specifics: &EntitySpecifics,
        modification_time: Time,
    ) {
        assert!(!self.is_deleted());
        let data = EntityData {
            specifics: specifics.clone(),
            modification_time,
            ..EntityData::default()
        };
        self.metadata.record_local_update(
            primitives,
            &data,
            EntitySpecifics::default(),
            Some(specifics.bookmark().unique_position().clone()),
        );
    }

    /// `RecordAcceptedRemoteUpdate(update)`.
    pub fn record_accepted_remote_update(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        update: &UpdateResponseData,
    ) {
        let unique_position = unique_position_of(update);
        // Bookmark Sync does not yet trim and cache unknown `BookmarkSpecifics`
        // fields in `ProcessorEntityMetadata`.
        self.metadata.record_accepted_remote_update(
            primitives,
            update,
            EntitySpecifics::default(),
            unique_position,
        );
    }

    /// `RecordForcedRemoteUpdate(update)`.
    pub fn record_forced_remote_update(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        update: &UpdateResponseData,
    ) {
        let unique_position = unique_position_of(update);
        self.metadata.record_forced_remote_update(
            primitives,
            update,
            EntitySpecifics::default(),
            unique_position,
        );
    }

    /// `RecordIgnoredRemoteUpdate(update)`.
    pub fn record_ignored_remote_update(&mut self, update: &UpdateResponseData) {
        self.metadata.record_ignored_remote_update(update);
    }

    /// `OverrideServerMetadata(server_id, server_version)`.
    pub fn override_server_metadata(&mut self, server_id: &str, server_version: i64) {
        self.metadata
            .override_server_metadata(server_id, server_version);
    }

    /// `RecordCommitResponse(ack)`.
    pub fn record_commit_response(&mut self, ack: &CommitResponseData) {
        self.metadata.record_commit_response(ack);
    }

    /// `IncrementSequenceNumber()`.
    pub fn increment_sequence_number(&mut self) {
        self.metadata.increment_sequence_number();
    }

    /// `EstimateMemoryUsage()`: the metadata, plus the size of the node
    /// pointer.
    pub fn estimate_memory_usage(&self) -> usize {
        self.metadata.estimate_memory_usage() + size_of::<*const ()>()
    }

    /// `clear_bookmark_node(PassKey)`: marks the entity as a tombstone.
    pub fn clear_bookmark_node(&mut self, _pass_key: PassKey) {
        self.bookmark_node = None;
    }

    /// `set_bookmark_node(PassKey, node)`: replaces the node, which is how the
    /// otherwise immutable UUID is updated.
    pub fn set_bookmark_node(&mut self, _pass_key: PassKey, bookmark_node: Option<N>) {
        self.bookmark_node = bookmark_node;
    }

    /// `RecordLocalDeletion(PassKey, origin)`. `chromium_version` is the
    /// version string that `version_info` gives in C++.
    pub fn record_local_deletion(
        &mut self,
        _pass_key: PassKey,
        origin: &DeletionOrigin,
        chromium_version: &str,
    ) {
        self.metadata
            .record_local_deletion(origin, chromium_version);
    }

    /// `UndeleteTombstoneForBookmarkNode(PassKey, node, specifics,
    /// modification_time)`: re-associates a placeholder tombstone with a node,
    /// for example after an undo of a deletion.
    pub fn undelete_tombstone_for_bookmark_node(
        &mut self,
        primitives: &dyn ObsoletePrimitives,
        _pass_key: PassKey,
        node: N,
        specifics: &EntitySpecifics,
        modification_time: Time,
    ) {
        debug_assert!(self.is_deleted());
        self.bookmark_node = Some(node);
        let data = EntityData {
            specifics: specifics.clone(),
            modification_time,
            ..EntityData::default()
        };
        self.metadata.record_local_update(
            primitives,
            &data,
            EntitySpecifics::default(),
            Some(specifics.bookmark().unique_position().clone()),
        );
    }
}

/// The unique position of a bookmark update, if the specifics have one.
fn unique_position_of(update: &UpdateResponseData) -> Option<UniquePosition> {
    let bookmark = update.entity.specifics.bookmark();
    if bookmark.has_unique_position() {
        Some(bookmark.unique_position().clone())
    } else {
        None
    }
}
