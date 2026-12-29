// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/call_stacks/call_stack_profile_metadata.{h,cc}`.
//!
//! `base::MetadataRecorder` is not in any crate. What this class uses of it is
//! the [`metadata_recorder::Item`] and the [`metadata_recorder::MetadataProvider`]
//! trait. The C++ `MetadataProvider` takes its items from a recorder, filtered
//! by thread, and an implementation of the trait does the same.

use chromium_proto::third_party::metrics_proto::call_stack_profile::{
    CallStackProfile_MetadataItem, CallStackProfile_StackSample,
};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

/// The part of `base::MetadataRecorder` that this class uses.
pub mod metadata_recorder {
    /// `base::MetadataRecorder::Item`: a metadata value that applies to the
    /// samples of a thread, or of all threads.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Item {
        /// Hash of the metadata name.
        pub name_hash: u64,
        /// Optional key that distinguishes several values of one name.
        pub key: Option<i64>,
        pub value: i64,
    }

    /// `base::MetadataRecorder::MetadataProvider::GetItems`: the metadata that
    /// is active for the thread that is sampled.
    pub trait MetadataProvider {
        fn get_items(&self) -> Vec<Item>;
    }
}

use metadata_recorder::{Item, MetadataProvider};

/// `CallStackProfileMetadata::MetadataKey`: the name hash and key that uniquely
/// identify a metadata value. Ordered as `MetadataKeyCompare`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct MetadataKey {
    name_hash: u64,
    key: Option<i64>,
}

type MetadataMap = BTreeMap<MetadataKey, i64>;

/// Helper class for maintaining metadata state across samples and generating
/// metadata proto messages.
#[derive(Default)]
pub struct CallStackProfileMetadata {
    /// The data provided for the next sample.
    metadata_items: Vec<Item>,
    /// The data provided for the previous sample.
    previous_items: MetadataMap,
    /// Maps a metadata name hash to its index in `metadata_name_hashes`.
    metadata_hashes_cache: HashMap<u64, usize>,
}

/// `MatchesNameHashIndexAndKey`.
fn matches_name_hash_index_and_key(
    item: &CallStackProfile_MetadataItem,
    name_hash_index: i32,
    key: Option<i64>,
) -> bool {
    item.name_hash_index() == name_hash_index && item.key == key
}

/// `FindLastOpenEndedMetadataValue`: the value that was active at the end of
/// `samples[range]`, searching backward. `None` if the last application of the
/// item was removed, or if the item was never applied.
fn find_last_open_ended_metadata_value(
    name_hash_index: i32,
    key: Option<i64>,
    samples: &[CallStackProfile_StackSample],
    range: Range<usize>,
) -> Option<i64> {
    for sample in samples.get(range).unwrap_or(&[]).iter().rev() {
        let Some(item) = sample
            .metadata
            .iter()
            .find(|item| matches_name_hash_index_and_key(item, name_hash_index, key))
        else {
            // The sample does not contain a matching item.
            continue;
        };
        // A removal is recorded as an item without a value.
        // `item.value` is `None` when the item was removed.
        return item.value;
    }
    // No matching items were previously applied.
    None
}

/// `ClearExistingMetadata`: removes the matching items from `samples[range]`.
fn clear_existing_metadata(
    name_hash_index: i32,
    key: Option<i64>,
    samples: &mut [CallStackProfile_StackSample],
    range: Range<usize>,
) {
    let Some(range_samples) = samples.get_mut(range) else {
        return;
    };
    for sample in range_samples {
        sample
            .metadata
            .retain(|item| !matches_name_hash_index_and_key(item, name_hash_index, key));
    }
}

/// `SetMetadataItem`: sets the state of `item`. A `None` value leaves the value
/// unset, which denotes that the item was removed.
fn set_metadata_item(
    name_hash_index: i32,
    key: Option<i64>,
    value: Option<i64>,
    item: &mut CallStackProfile_MetadataItem,
) {
    item.name_hash_index = Some(name_hash_index);
    if let Some(key) = key {
        item.key = Some(key);
    }
    if let Some(value) = value {
        item.value = Some(value);
    }
}

/// `CreateMetadataMap`: the items of one sample, by key.
fn create_metadata_map(items: &[Item]) -> MetadataMap {
    items
        .iter()
        .map(|item| {
            (
                MetadataKey {
                    name_hash: item.name_hash,
                    key: item.key,
                },
                item.value,
            )
        })
        .collect()
}

/// `GetNewOrModifiedMetadataItems`: the items of `current` whose value is not
/// the same in `previous`.
fn get_new_or_modified_metadata_items(
    current_items: &MetadataMap,
    previous_items: &MetadataMap,
) -> MetadataMap {
    current_items
        .iter()
        .filter(|(key, value)| previous_items.get(key) != Some(value))
        .map(|(key, value)| (*key, *value))
        .collect()
}

/// `GetDeletedMetadataItems`: the items of `previous` whose key is not in
/// `current`, whatever their value.
fn get_deleted_metadata_items(
    current_items: &MetadataMap,
    previous_items: &MetadataMap,
) -> MetadataMap {
    previous_items
        .iter()
        .filter(|(key, _)| !current_items.contains_key(key))
        .map(|(key, value)| (*key, *value))
        .collect()
}

impl CallStackProfileMetadata {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the metadata for the next sample. Runs where the sampled thread
    /// is suspended in C++, so it only takes a copy of the items here.
    pub fn record_metadata(&mut self, metadata_provider: &dyn MetadataProvider) {
        self.metadata_items = metadata_provider.get_items();
    }

    /// Creates the items for the currently active metadata. A name hash that is
    /// new is appended to `metadata_name_hashes`. The same vector must be passed
    /// to each call, and must not be changed outside this function.
    pub fn create_sample_metadata(
        &mut self,
        metadata_name_hashes: &mut Vec<u64>,
    ) -> Vec<CallStackProfile_MetadataItem> {
        debug_assert_eq!(self.metadata_hashes_cache.len(), metadata_name_hashes.len());
        let mut metadata_items = Vec::new();

        let current_items = create_metadata_map(&self.metadata_items);
        for (key, value) in get_new_or_modified_metadata_items(&current_items, &self.previous_items)
        {
            let name_hash_index = self.maybe_append_name_hash(key.name_hash, metadata_name_hashes);
            metadata_items.push(CallStackProfile_MetadataItem {
                name_hash_index: Some(index_as_i32(name_hash_index)),
                key: key.key,
                value: Some(value),
                ..CallStackProfile_MetadataItem::default()
            });
        }
        for (key, _) in get_deleted_metadata_items(&current_items, &self.previous_items) {
            let name_hash_index = self.maybe_append_name_hash(key.name_hash, metadata_name_hashes);
            // The value stays unset, which denotes that the item was deleted.
            metadata_items.push(CallStackProfile_MetadataItem {
                name_hash_index: Some(index_as_i32(name_hash_index)),
                key: key.key,
                ..CallStackProfile_MetadataItem::default()
            });
        }

        self.previous_items = current_items;
        self.metadata_items.clear();
        metadata_items
    }

    /// Applies `item` to the samples in `range` of `stack_samples`. It
    /// overwrites the metadata items with the same name hash and key that are
    /// already applied to those samples.
    pub fn apply_metadata(
        &mut self,
        item: &Item,
        range: Range<usize>,
        stack_samples: &mut [CallStackProfile_StackSample],
        metadata_name_hashes: &mut Vec<u64>,
    ) {
        if range.is_empty() {
            return;
        }
        // The previously effective values at the start and at the end of the
        // range are found. The range is then cleared of the changes for this
        // name hash and key, and the application is recorded at its start and
        // its end.
        let name_hash_index = self.maybe_append_name_hash(item.name_hash, metadata_name_hashes);
        let name_hash_index = index_as_i32(name_hash_index);
        let begin = range.start;
        let end = range.end;

        let previous_value_before_begin =
            find_last_open_ended_metadata_value(name_hash_index, item.key, stack_samples, 0..begin);

        // The range ends at the last recorded sample, or before a later one.
        let range_terminates_at_last_sample = end == stack_samples.len();
        let clear_end = if range_terminates_at_last_sample {
            end
        } else {
            end + 1
        };
        let previous_value_at_end = find_last_open_ended_metadata_value(
            name_hash_index,
            item.key,
            stack_samples,
            0..clear_end,
        );

        clear_existing_metadata(name_hash_index, item.key, stack_samples, begin..clear_end);

        // Enable the metadata on the first sample if it differs from the state
        // before the range.
        if previous_value_before_begin.is_none() || previous_value_before_begin != Some(item.value)
        {
            if let Some(sample) = stack_samples.get_mut(begin) {
                let mut new_item = CallStackProfile_MetadataItem::default();
                set_metadata_item(name_hash_index, item.key, Some(item.value), &mut new_item);
                sample.metadata.push(new_item);
            }
        }

        if range_terminates_at_last_sample {
            // The last item stays in `previous_items`, so that the next sample
            // computes its deltas from it.
            self.previous_items.insert(
                MetadataKey {
                    name_hash: item.name_hash,
                    key: item.key,
                },
                item.value,
            );
        } else if previous_value_at_end.is_none() || previous_value_at_end != Some(item.value) {
            // A sample exists past the end, so it records the end of the
            // application. An unset value denotes a removal.
            if let Some(sample) = stack_samples.get_mut(end) {
                let mut new_item = CallStackProfile_MetadataItem::default();
                set_metadata_item(
                    name_hash_index,
                    item.key,
                    previous_value_at_end,
                    &mut new_item,
                );
                sample.metadata.push(new_item);
            }
        }
    }

    /// Sets the value of `src_item` on `dest_item`. Intended for profile-global
    /// metadata. Per-sample metadata goes through [`Self::apply_metadata`].
    pub fn set_metadata(
        &mut self,
        src_item: &Item,
        dest_item: &mut CallStackProfile_MetadataItem,
        metadata_name_hashes: &mut Vec<u64>,
    ) {
        let name_hash_index = self.maybe_append_name_hash(src_item.name_hash, metadata_name_hashes);
        set_metadata_item(
            index_as_i32(name_hash_index),
            src_item.key,
            Some(src_item.value),
            dest_item,
        );
    }

    /// `MaybeAppendNameHash`: the index of `name_hash`, appended to
    /// `metadata_name_hashes` if it is not there yet.
    fn maybe_append_name_hash(
        &mut self,
        name_hash: u64,
        metadata_name_hashes: &mut Vec<u64>,
    ) -> usize {
        if let Some(index) = self.metadata_hashes_cache.get(&name_hash) {
            return *index;
        }
        let index = metadata_name_hashes.len();
        metadata_name_hashes.push(name_hash);
        self.metadata_hashes_cache.insert(name_hash, index);
        index
    }
}

/// The index as the proto stores it. Saturates, since an index that large
/// cannot come from a real profile.
fn index_as_i32(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests;
