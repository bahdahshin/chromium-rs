// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/stream_model.{h,cc}`.
//!
//! The C++ `StreamModel` owns a `ContentMap` and a `FeatureTree` that points
//! into it. The Rust `FeatureTree` shares the map through an `Rc<RefCell<..>>`.
//! Observers are `Rc`s held by an [`ObserverList`], and the store observer is
//! held through a `Weak`, so a dropped observer is no longer called.

use std::cell::RefCell;
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::strings::base64_encode;
use chromium_base::time::Time;
use chromium_base::value::Value;
use chromium_proto::components::feed::core::proto::v2::store::{
    Content, DataOperation, StreamData, StreamStructure, StreamStructure_Operation,
};
use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;
use components_feed_s1::feedstore_util::{get_content_ids, get_last_added_time};
use components_feed_s1::proto_util::{content_id_string, equal};
use components_feed_s1::protocol_translator::{
    StreamModelUpdateRequest, StreamModelUpdateRequestSource,
};
use components_feed_s1::types::{
    ContentHashSet, ContentRevision, ContentRevisionClass, ContentStats,
};
use components_omnibox_s3::feature_tree::{ContentMap, FeatureTree, IdGenerator};
use components_signin_s6::stream_type::StreamType;
use components_signin_s6::types::EphemeralChangeId;

use crate::logging_parameters::LoggingParameters;
use crate::stream_model::ephemeral_change::{apply_ephemeral_changes, EphemeralChangeList};

pub mod ephemeral_change;

#[cfg(test)]
mod tests;

/// `StreamModel::Context`: the state that several models share.
#[derive(Default)]
pub struct Context {
    /// `ContentRevision::Generator`. Shared with the content maps of every
    /// model that uses this context.
    pub revision_generator: Rc<RefCell<IdGenerator<ContentRevisionClass>>>,
}

/// `StreamModel::UiUpdate::SharedStateInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedStateInfo {
    /// The shared state's unique ID.
    pub shared_state_id: String,
    /// Whether the shared state was just modified or added.
    pub updated: bool,
}

/// `StreamModel::UiUpdate`: information about an update to the model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UiUpdate {
    /// Whether the list of content has changed. Use
    /// [`StreamModel::get_content_list`] to get the updated list of content.
    pub content_list_changed: bool,
    /// The list of shared states in the model.
    pub shared_states: Vec<SharedStateInfo>,
}

/// `StreamModel::StoreUpdate`: data to write to the store.
#[derive(Debug, Default)]
pub struct StoreUpdate {
    pub stream_type: StreamType,
    /// Sequence number to use when writing to the store.
    pub sequence_number: i32,
    /// Whether the `update_request` should overwrite all stream data.
    pub overwrite_stream_data: bool,
    /// Data to write. Either a list of operations or an `update_request`.
    pub operations: Vec<DataOperation>,
    pub update_request: Option<Box<StreamModelUpdateRequest>>,
}

/// `StreamModel::Observer`.
pub trait Observer {
    /// Called when the UI model changes.
    fn on_ui_update(&self, update: &UiUpdate);
}

/// `StreamModel::StoreObserver`.
pub trait StoreObserver {
    /// Called when the persistent store should be modified to reflect a model
    /// change.
    fn on_store_change(&self, update: StoreUpdate);
}

#[derive(Debug, Default)]
struct SharedState {
    /// Whether the data has been changed since the last call to `on_ui_update`.
    updated: bool,
    data: Vec<u8>,
}

/// `StreamModel`: an in-memory stream model.
pub struct StreamModel {
    logging_parameters: LoggingParameters,
    /// The stream type for which this model is used. Used only for forwarding
    /// to observers.
    stream_type: StreamType,
    observers: ObserverList<dyn Observer>,
    store_observer: Option<Weak<dyn StoreObserver>>,
    base_feature_tree: FeatureTree,
    /// `base_feature_tree` with `ephemeral_changes` applied. `None` if there
    /// are no ephemeral changes.
    feature_tree_after_changes: Option<Box<FeatureTree>>,
    ephemeral_changes: EphemeralChangeList,
    /// The following data is associated with the stream, but lives outside of
    /// the tree.
    stream_data: StreamData,
    shared_states: BTreeMap<String, SharedState>,
    next_structure_sequence_number: i32,
    /// The flattened tree, updated after each tree change.
    content_list: Vec<ContentRevision>,
}

/// `kClearAll` check of `HasClearAll`.
fn has_clear_all(structures: &[StreamStructure]) -> bool {
    structures
        .iter()
        .any(|data| data.operation == StreamStructure_Operation::CLEAR_ALL)
}

/// `MergeSharedStateIds`: adds to `update_request_data` the shared state IDs of
/// the model that it does not have yet.
fn merge_shared_state_ids(model_data: &StreamData, update_request_data: &mut StreamData) {
    for content_id in &model_data.shared_state_ids {
        let found = update_request_data
            .shared_state_ids
            .iter()
            .any(|update_request_content_id| equal(update_request_content_id, content_id));
        if !found {
            update_request_data
                .shared_state_ids
                .push(content_id.clone());
        }
    }
}

impl StreamModel {
    /// `StreamModel(Context*, const LoggingParameters&)`.
    pub fn new(context: &Context, logging_parameters: LoggingParameters) -> Self {
        let content_map = Rc::new(RefCell::new(ContentMap::new(Rc::clone(
            &context.revision_generator,
        ))));
        Self {
            logging_parameters,
            stream_type: StreamType::default(),
            observers: ObserverList::default(),
            store_observer: None,
            // The tree shares the content map, as the C++ tree points into it.
            base_feature_tree: FeatureTree::new(content_map),
            feature_tree_after_changes: None,
            ephemeral_changes: EphemeralChangeList::new(),
            stream_data: StreamData::default(),
            shared_states: BTreeMap::new(),
            next_structure_sequence_number: 0,
            content_list: Vec::new(),
        }
    }

    /// `SetStoreObserver`. `None` clears the observer. The observer is held
    /// weakly.
    pub fn set_store_observer(&mut self, store_observer: Option<&Rc<dyn StoreObserver>>) {
        debug_assert!(
            store_observer.is_none() || self.store_observer.is_none(),
            "Attempting to set store_observer multiple times"
        );
        self.store_observer = store_observer.map(Rc::downgrade);
    }

    pub fn set_stream_type(&mut self, stream_type: &StreamType) {
        self.stream_type = *stream_type;
    }

    pub fn get_stream_type(&self) -> &StreamType {
        &self.stream_type
    }

    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `GetLoggingParameters`.
    pub fn get_logging_parameters(&self) -> &LoggingParameters {
        &self.logging_parameters
    }

    /// `signed_in()`: was this feed signed in.
    pub fn signed_in(&self) -> bool {
        self.stream_data.signed_in
    }

    /// `logging_enabled()`: is activity logging enabled?
    pub fn logging_enabled(&self) -> bool {
        self.stream_data.logging_enabled
    }

    /// `privacy_notice_fulfilled()`.
    pub fn privacy_notice_fulfilled(&self) -> bool {
        self.stream_data.privacy_notice_fulfilled
    }

    /// `last_added_time_millis()`: the client timestamp, in milliseconds from
    /// the Epoch, when the content from the response is retrieved.
    pub fn last_added_time_millis(&self) -> i64 {
        self.stream_data.last_added_time_millis
    }

    /// `GetContentList`: the full list of content in the order it should be
    /// presented.
    pub fn get_content_list(&self) -> &[ContentRevision] {
        &self.content_list
    }

    /// `GetSharedStateIds`: all shared state IDs, in sorted order.
    pub fn get_shared_state_ids(&self) -> Vec<String> {
        self.shared_states.keys().cloned().collect()
    }

    /// `Update`: applies an update from the network or storage.
    pub fn update(&mut self, mut update_request: Box<StreamModelUpdateRequest>) {
        let has_clear_all = has_clear_all(&update_request.stream_structures);
        match update_request.source {
            StreamModelUpdateRequestSource::NetworkUpdate => {
                // The stream state has been saved to persistent storage by the
                // caller. The next sequence number is always 1.
                self.next_structure_sequence_number = 1;
            }
            StreamModelUpdateRequestSource::InitialLoadFromStore => {
                // Use max_structure_sequence_number to derive the next sequence
                // number.
                self.next_structure_sequence_number =
                    update_request.max_structure_sequence_number.wrapping_add(1);
            }
            StreamModelUpdateRequestSource::NetworkLoadMore => {
                // The model triggers the update to the store. There are two
                // cases:
                // 1. The update request has a CLEAR_ALL (this is unexpected).
                //    All stored stream data is overwritten, since the old data
                //    is no longer useful. The sequence number starts at 0.
                // 2. The update request does not have a CLEAR_ALL. The new
                //    stream data is saved with the next sequence number.
                if has_clear_all {
                    self.next_structure_sequence_number = 0;
                } else {
                    merge_shared_state_ids(&self.stream_data, &mut update_request.stream_data);
                }
                // Never allow overwriting the root event ID.
                update_request.stream_data.root_event_id = self.stream_data.root_event_id.clone();
                // Note: some shared states may be overwritten unnecessarily.
                let store_update = StoreUpdate {
                    stream_type: self.stream_type,
                    overwrite_stream_data: has_clear_all,
                    update_request: Some(Box::new((*update_request).clone())),
                    sequence_number: self.next_structure_sequence_number,
                    ..StoreUpdate::default()
                };
                self.next_structure_sequence_number =
                    self.next_structure_sequence_number.wrapping_add(1);
                self.notify_store_change(store_update);
            }
        }

        self.stream_data = update_request.stream_data.clone();

        if has_clear_all {
            self.shared_states.clear();
        }

        // Update the feature tree.
        for structure in &update_request.stream_structures {
            self.base_feature_tree.apply_stream_structure(structure);
        }
        for content in std::mem::take(&mut update_request.content) {
            self.base_feature_tree.add_content(content);
        }
        for shared_state in std::mem::take(&mut update_request.shared_states) {
            let id = content_id_string(shared_state.content_id());
            if let Entry::Vacant(entry) = self.shared_states.entry(id) {
                entry.insert(SharedState {
                    updated: true,
                    data: shared_state.shared_state_data,
                });
            }
        }

        // The stream data content_id is not used for anything here.
        self.update_flattened_tree();
    }

    /// `FindContent`: the content identified by `revision`.
    pub fn find_content(&self, revision: ContentRevision) -> Option<Rc<Content>> {
        self.get_final_feature_tree().find_content(revision)
    }

    /// `FindContentId`: the ID of the content. An empty ID if there is no
    /// such content.
    pub fn find_content_id(&self, revision: ContentRevision) -> ContentId {
        match self.find_content(revision) {
            Some(content) => content.content_id().clone(),
            None => ContentId::default(),
        }
    }

    /// `FindSharedStateData`: the shared state data identified by `id`.
    pub fn find_shared_state_data(&self, id: &str) -> Option<&[u8]> {
        self.shared_states
            .get(id)
            .map(|state| state.data.as_slice())
    }

    /// `ExecuteOperations`: applies `operations` to the model.
    pub fn execute_operations(&mut self, operations: Vec<DataOperation>) {
        for operation in &operations {
            if operation.has_structure() {
                self.base_feature_tree
                    .apply_stream_structure(operation.structure());
            }
            if operation.has_content() {
                self.base_feature_tree
                    .add_content(operation.content().clone());
            }
        }
        if self.store_observer.is_some() {
            let store_update = StoreUpdate {
                stream_type: self.stream_type,
                operations,
                sequence_number: self.next_structure_sequence_number,
                ..StoreUpdate::default()
            };
            self.next_structure_sequence_number =
                self.next_structure_sequence_number.wrapping_add(1);
            self.notify_store_change(store_update);
        }
        self.update_flattened_tree();
    }

    /// `CreateEphemeralChange`: creates a temporary change that may be undone
    /// or committed later.
    pub fn create_ephemeral_change(&mut self, operations: Vec<DataOperation>) -> EphemeralChangeId {
        let id = self.ephemeral_changes.add_ephemeral_change(operations).id();
        self.update_flattened_tree();
        id
    }

    /// `CommitEphemeralChange`. Returns false if the change does not exist.
    pub fn commit_ephemeral_change(&mut self, id: EphemeralChangeId) -> bool {
        let Some(change) = self.ephemeral_changes.remove(id) else {
            return false;
        };
        // The change may still change the order that operations are applied in.
        // `execute_operations` makes sure the observers are updated.
        self.execute_operations(change.into_operations());
        true
    }

    /// `RejectEphemeralChange`. Returns false if the change does not exist.
    pub fn reject_ephemeral_change(&mut self, id: EphemeralChangeId) -> bool {
        if self.ephemeral_changes.remove(id).is_some() {
            self.update_flattened_tree();
            return true;
        }
        false
    }

    /// `GetNextPageToken`.
    pub fn get_next_page_token(&self) -> &[u8] {
        &self.stream_data.next_page_token
    }

    /// `GetLastAddedTime`: the time the client received this stream data.
    /// Next-page requests do not change this time.
    pub fn get_last_added_time(&self) -> Time {
        get_last_added_time(&self.stream_data)
    }

    /// `GetContentIds`: the set of content IDs contained. It stays the same
    /// after data operations or next-page requests.
    pub fn get_content_ids(&self) -> ContentHashSet {
        get_content_ids(&self.stream_data)
    }

    /// `DumpStateForTesting`: the model state for debugging or testing.
    pub fn dump_state_for_testing(&mut self) -> String {
        let mut ss = String::from("StreamModel{\n");
        ss.push_str(&format!(
            "root_event_id={}'\n",
            base64_encode(self.get_root_event_id())
        ));
        ss.push_str(&format!(
            "next_page_token='{}'\n",
            String::from_utf8_lossy(self.get_next_page_token())
        ));
        for (id, state) in &self.shared_states {
            // The C++ quotes the first 100 bytes of the data as JSON.
            let end = state.data.len().min(100);
            let prefix = String::from_utf8_lossy(&state.data[..end]).into_owned();
            ss.push_str(&format!(
                "shared_state[{}]={}\n",
                id,
                Value::String(prefix).to_json()
            ));
        }
        ss.push_str(&self.get_final_feature_tree_mut().dump_state_for_testing());
        ss.push_str("}StreamModel\n");
        ss
    }

    /// `HasVisibleContent`: true if one or more "cards" can be rendered from
    /// the content.
    pub fn has_visible_content(&self) -> bool {
        !self.content_list.is_empty()
    }

    /// `GetContentStats`.
    pub fn get_content_stats(&self) -> ContentStats {
        let mut stats = ContentStats::default();
        for content_revision in &self.content_list {
            if let Some(content) = self.find_content(*content_revision) {
                // The C++ sum is an int32 that wraps on overflow.
                stats.total_content_frame_size_bytes = stats
                    .total_content_frame_size_bytes
                    .wrapping_add(content.frame.len() as i32);
                stats.card_count = stats.card_count.wrapping_add(1);
            }
        }
        stats
    }

    /// `GetRootEventId`.
    pub fn get_root_event_id(&self) -> &[u8] {
        &self.stream_data.root_event_id
    }

    /// `GetFinalFeatureTree`: the final feature tree after any ephemeral
    /// changes are applied.
    fn get_final_feature_tree(&self) -> &FeatureTree {
        match &self.feature_tree_after_changes {
            Some(tree) => tree,
            None => &self.base_feature_tree,
        }
    }

    fn get_final_feature_tree_mut(&mut self) -> &mut FeatureTree {
        match &mut self.feature_tree_after_changes {
            Some(tree) => tree.as_mut(),
            None => &mut self.base_feature_tree,
        }
    }

    /// `UpdateFlattenedTree`: recomputes the final tree and the visible
    /// content, and tells the observers.
    fn update_flattened_tree(&mut self) {
        if self.ephemeral_changes.get_change_list().is_empty() {
            self.feature_tree_after_changes = None;
        } else {
            self.feature_tree_after_changes = Some(apply_ephemeral_changes(
                &self.base_feature_tree,
                &self.ephemeral_changes,
            ));
        }

        // Update the list of visible content.
        let new_state = self.get_final_feature_tree_mut().get_visible_content();
        let content_list_changed = self.content_list != new_state;
        self.content_list = new_state;

        // Pack the UiUpdate and send it.
        let mut update = UiUpdate {
            content_list_changed,
            shared_states: Vec::new(),
        };
        for (id, shared_state) in self.shared_states.iter_mut() {
            update.shared_states.push(SharedStateInfo {
                shared_state_id: id.clone(),
                updated: shared_state.updated,
            });
            shared_state.updated = false;
        }
        self.observers
            .notify(|observer| observer.on_ui_update(&update));
    }

    /// Sends `update` to the store observer, if there is one that is alive.
    ///
    /// The C++ `Update()` calls `store_observer_->OnStoreChange()` without a
    /// null check. Here, that call is skipped when no observer is set.
    fn notify_store_change(&self, update: StoreUpdate) {
        if let Some(observer) = self.store_observer.as_ref().and_then(Weak::upgrade) {
            observer.on_store_change(update);
        }
    }
}
