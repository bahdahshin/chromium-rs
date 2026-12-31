// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `call_stack_profile_metadata_unittest.cc`.
//!
//! `base::MetadataRecorder` is not in any crate, so [`FakeRecorder`] stands in
//! for it: `set` and `remove` keep one entry per name hash, key and thread, and
//! the provider returns the entries of all threads and of the sampled thread.

use super::metadata_recorder::{Item, MetadataProvider};
use super::CallStackProfileMetadata;
use chromium_proto::third_party::metrics_proto::call_stack_profile::{
    CallStackProfile_MetadataItem, CallStackProfile_StackSample,
};
use std::cell::RefCell;

/// The thread that the tests sample, as `PlatformThread::CurrentId()`.
const CURRENT_THREAD: u64 = 1;
/// `base::kInvalidThreadId`: items of this thread are never sampled.
const INVALID_THREAD: u64 = 0;

struct RecorderEntry {
    name_hash: u64,
    key: Option<i64>,
    /// `None` applies to all threads.
    thread: Option<u64>,
    value: i64,
}

/// Stands in for `base::MetadataRecorder`.
#[derive(Default)]
struct FakeRecorder {
    entries: RefCell<Vec<RecorderEntry>>,
}

impl FakeRecorder {
    fn set(&self, name_hash: u64, key: Option<i64>, thread: Option<u64>, value: i64) {
        let mut entries = self.entries.borrow_mut();
        match entries.iter_mut().find(|entry| {
            entry.name_hash == name_hash && entry.key == key && entry.thread == thread
        }) {
            Some(entry) => entry.value = value,
            None => entries.push(RecorderEntry {
                name_hash,
                key,
                thread,
                value,
            }),
        }
    }

    fn remove(&self, name_hash: u64, key: Option<i64>, thread: Option<u64>) {
        self.entries.borrow_mut().retain(|entry| {
            !(entry.name_hash == name_hash && entry.key == key && entry.thread == thread)
        });
    }

    fn provider(&self, thread: u64) -> FakeProvider<'_> {
        FakeProvider {
            recorder: self,
            thread,
        }
    }
}

/// `base::MetadataRecorder::MetadataProvider` for one thread.
struct FakeProvider<'a> {
    recorder: &'a FakeRecorder,
    thread: u64,
}

impl MetadataProvider for FakeProvider<'_> {
    fn get_items(&self) -> Vec<Item> {
        self.recorder
            .entries
            .borrow()
            .iter()
            .filter(|entry| entry.thread.is_none() || entry.thread == Some(self.thread))
            .map(|entry| Item {
                name_hash: entry.name_hash,
                key: entry.key,
                value: entry.value,
            })
            .collect()
    }
}

fn item(name_hash: u64, key: Option<i64>, value: i64) -> Item {
    Item {
        name_hash,
        key,
        value,
    }
}

fn samples(count: usize) -> Vec<CallStackProfile_StackSample> {
    (0..count)
        .map(|_| CallStackProfile_StackSample::default())
        .collect()
}

/// Expects that `expected_item` was applied to `samples` at `sample_index` and
/// `metadata_index`. The encoding is edge-triggered, so this holds for the first
/// sample that has the item only.
fn expect_metadata_applied(
    expected_item: &Item,
    samples: &[CallStackProfile_StackSample],
    sample_index: usize,
    metadata_index: usize,
    name_hashes: &[u64],
) {
    let name_hash_index = name_hashes
        .iter()
        .position(|hash| *hash == expected_item.name_hash)
        .expect("name hash is recorded");
    let sample = &samples[sample_index];
    let proto_item = &sample.metadata[metadata_index];
    assert_eq!(name_hash_index as i32, proto_item.name_hash_index());
    assert_eq!(expected_item.key, proto_item.key);
    assert_eq!(Some(expected_item.value), proto_item.value);
}

/// Expects that `expected_item` was unapplied at `sample_index`. The sample
/// after the last one with the item has it, without a value.
fn expect_metadata_unapplied(
    expected_item: &Item,
    samples: &[CallStackProfile_StackSample],
    sample_index: usize,
    metadata_index: usize,
    name_hashes: &[u64],
) {
    let name_hash_index = name_hashes
        .iter()
        .position(|hash| *hash == expected_item.name_hash)
        .expect("name hash is recorded");
    let sample = &samples[sample_index];
    let proto_item = &sample.metadata[metadata_index];
    assert_eq!(name_hash_index as i32, proto_item.name_hash_index());
    assert_eq!(expected_item.key, proto_item.key);
    assert_eq!(None, proto_item.value);
}

/// Records what the recorder holds, as the tests of the sampled thread do.
fn sample_metadata(
    metadata: &mut CallStackProfileMetadata,
    recorder: &FakeRecorder,
    name_hashes: &mut Vec<u64>,
) -> Vec<CallStackProfile_MetadataItem> {
    metadata.record_metadata(&recorder.provider(CURRENT_THREAD));
    metadata.create_sample_metadata(name_hashes)
}

#[test]
fn metadata_recorder_no_items() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    metadata.record_metadata(&recorder.provider(CURRENT_THREAD));
    let items = metadata.create_sample_metadata(&mut name_hashes);
    assert_eq!(0, name_hashes.len());
    assert_eq!(0, items.len());
}

#[test]
fn metadata_recorder_set_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, None, 10);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(100, name_hashes[0]);
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(Some(10), items[0].value);
}

#[test]
fn metadata_recorder_set_keyed_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, Some(50), None, 10);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(100, name_hashes[0]);
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(Some(50), items[0].key);
    assert_eq!(Some(10), items[0].value);
}

#[test]
fn metadata_recorder_set_thread_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, Some(CURRENT_THREAD), 10);
    recorder.set(100, None, Some(INVALID_THREAD), 20);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(100, name_hashes[0]);
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(Some(10), items[0].value);
}

#[test]
fn metadata_recorder_repeat_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    // The second sample has no metadata, since it is the same as the last one.
    assert_eq!(1, name_hashes.len());
    assert!(items.is_empty());
}

#[test]
fn metadata_recorder_repeat_keyed_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, Some(50), None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert!(items.is_empty());
}

#[test]
fn metadata_recorder_modified_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.set(100, None, None, 11);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(Some(11), items[0].value);
}

#[test]
fn metadata_recorder_modified_keyed_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, Some(50), None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.set(100, Some(50), None, 11);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(Some(50), items[0].key);
    assert_eq!(Some(11), items[0].value);
}

#[test]
fn metadata_recorder_new_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.set(101, None, None, 11);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(2, name_hashes.len());
    assert_eq!(101, name_hashes[1]);
    assert_eq!(1, items.len());
    assert_eq!(1, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(Some(11), items[0].value);
}

#[test]
fn metadata_recorder_new_keyed_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, Some(50), None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.set(101, Some(50), None, 11);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(2, name_hashes.len());
    assert_eq!(101, name_hashes[1]);
    assert_eq!(1, items.len());
    assert_eq!(1, items[0].name_hash_index());
    assert_eq!(Some(50), items[0].key);
    assert_eq!(Some(11), items[0].value);
}

#[test]
fn metadata_recorder_removed_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.remove(100, None, None);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(None, items[0].value);
}

#[test]
fn metadata_recorder_removed_keyed_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, Some(50), None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.remove(100, Some(50), None);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(Some(50), items[0].key);
    assert_eq!(None, items[0].value);
}

#[test]
fn metadata_recorder_removed_thread_item() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, Some(CURRENT_THREAD), 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.remove(100, None, Some(CURRENT_THREAD));
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, name_hashes.len());
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(None, items[0].value);
}

#[test]
fn metadata_recorder_set_mixed_unkeyed_and_keyed_items() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, None, 20);
    recorder.set(100, Some(50), None, 10);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(2, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(Some(20), items[0].value);
    assert_eq!(0, items[1].name_hash_index());
    assert_eq!(Some(50), items[1].key);
    assert_eq!(Some(10), items[1].value);
}

#[test]
fn metadata_recorder_remove_mixed_unkeyed_and_keyed_items() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut name_hashes = Vec::new();
    recorder.set(100, None, None, 20);
    recorder.set(100, Some(50), None, 10);
    let _ = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    recorder.remove(100, None, None);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    assert_eq!(1, items.len());
    assert_eq!(0, items[0].name_hash_index());
    assert_eq!(None, items[0].key);
    assert_eq!(None, items[0].value);
}

/// Samples with five entries, and no metadata.
fn five_samples() -> Vec<CallStackProfile_StackSample> {
    samples(5)
}

#[test]
fn apply_metadata_basic() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(0, stack_samples[0].metadata.len());
    // One item is recorded when the metadata starts.
    assert_eq!(1, stack_samples[1].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 1, 0, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    // And one item without value is recorded after the metadata ends.
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 4, 0, &name_hashes);
}

/// Checks that metadata items with different name hashes are applied
/// independently.
#[test]
fn apply_metadata_different_name_hashes() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(4, Some(30), 300);
    metadata.apply_metadata(&item1, 1..4, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3, 4], name_hashes);
    assert_eq!(0, stack_samples[0].metadata.len());
    assert_eq!(2, stack_samples[1].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 1, 0, &name_hashes);
    expect_metadata_applied(&item2, &stack_samples, 1, 1, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(2, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item1, &stack_samples, 4, 0, &name_hashes);
    expect_metadata_unapplied(&item2, &stack_samples, 4, 1, &name_hashes);
}

/// Checks that metadata items with different keys are applied independently.
#[test]
fn apply_metadata_different_keys() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(40), 300);
    let item3 = item(3, None, 300);
    metadata.apply_metadata(&item1, 1..4, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 1..4, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item3, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(0, stack_samples[0].metadata.len());
    assert_eq!(3, stack_samples[1].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 1, 0, &name_hashes);
    expect_metadata_applied(&item2, &stack_samples, 1, 1, &name_hashes);
    expect_metadata_applied(&item3, &stack_samples, 1, 2, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(3, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item1, &stack_samples, 4, 0, &name_hashes);
    expect_metadata_unapplied(&item2, &stack_samples, 4, 1, &name_hashes);
    expect_metadata_unapplied(&item3, &stack_samples, 4, 2, &name_hashes);
}

/// Checks that applying to an empty range has no effect.
#[test]
fn apply_metadata_empty_range() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 1..1, &mut stack_samples, &mut name_hashes);
    assert_eq!(0, name_hashes.len());
    for sample in &stack_samples {
        assert_eq!(0, sample.metadata.len());
    }
}

/// Checks that applying metadata through the end is recorded as unapplied on
/// the next sample taken.
#[test]
fn apply_metadata_through_end() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 1..5, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(0, stack_samples[0].metadata.len());
    // One item is recorded when the metadata starts.
    assert_eq!(1, stack_samples[1].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 1, 0, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(0, stack_samples[4].metadata.len());

    let recorder = FakeRecorder::default();
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    // The following sample has the metadata unapplied.
    expect_metadata_unapplied(&item, &stack_samples, 5, 0, &name_hashes);
}

/// Checks that metadata is properly applied when mixing RecordMetadata and
/// ApplyMetadata over the same samples.
#[test]
fn apply_metadata_with_record_metadata() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples: Vec<CallStackProfile_StackSample> = Vec::new();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(5, Some(50), 500);

    stack_samples.push(CallStackProfile_StackSample::default());

    // Apply, then remove, item1.
    recorder.set(item1.name_hash, item1.key, None, item1.value);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    recorder.remove(item1.name_hash, item1.key, None);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    stack_samples.push(CallStackProfile_StackSample::default());
    assert_eq!(5, stack_samples.len());

    // Apply item2.
    metadata.apply_metadata(&item2, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3, 5], name_hashes);
    assert_eq!(0, stack_samples[0].metadata.len());
    // Each of the two items is recorded when its metadata starts.
    assert_eq!(2, stack_samples[1].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 1, 0, &name_hashes);
    expect_metadata_applied(&item2, &stack_samples, 1, 1, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    // The original item is still present.
    assert_eq!(1, stack_samples[3].metadata.len());
    expect_metadata_unapplied(&item1, &stack_samples, 3, 0, &name_hashes);
    // And one item without value is recorded after the metadata ends.
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item2, &stack_samples, 4, 0, &name_hashes);
}

/// Checks that metadata is properly applied when using ApplyMetadata while a
/// RecordMetadata-applied value is active.
#[test]
fn apply_metadata_with_active_metadata() {
    let recorder = FakeRecorder::default();
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples: Vec<CallStackProfile_StackSample> = Vec::new();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(30), 400);

    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    // Record item1 on an ongoing basis via RecordMetadata.
    recorder.set(item1.name_hash, item1.key, None, item1.value);
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    assert_eq!(3, stack_samples.len());

    // Apply item2 up to the last sample.
    metadata.apply_metadata(&item2, 0..3, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item2, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(0, stack_samples[2].metadata.len());

    // The next recorded sample has item1 applied, since it is still active.
    let items = sample_metadata(&mut metadata, &recorder, &mut name_hashes);
    stack_samples.push(CallStackProfile_StackSample {
        metadata: items,
        ..CallStackProfile_StackSample::default()
    });
    assert_eq!(1, stack_samples[3].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 3, 0, &name_hashes);
}

/// Checks application of the same item across non-overlapping ranges.
#[test]
fn apply_metadata_independent_ranges() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 0..2, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item, 3..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(1, stack_samples[2].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 2, 0, &name_hashes);
    assert_eq!(1, stack_samples[3].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 3, 0, &name_hashes);
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of the same item across back-to-back ranges. The common
/// sample does not get a metadata item, since it is unnecessary.
#[test]
fn apply_metadata_back_to_back_ranges() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 0..2, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item, 2..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of different values across back-to-back ranges. The
/// common sample must have the second metadata value set.
#[test]
fn apply_metadata_back_to_back_ranges_with_different_values() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(30), 400);
    metadata.apply_metadata(&item1, 0..2, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 2..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(1, stack_samples[2].metadata.len());
    expect_metadata_applied(&item2, &stack_samples, 2, 0, &name_hashes);
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item2, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of the same item over a range within a range where the
/// item was already set. No metadata changes are recorded on the interior range,
/// since they are unnecessary.
#[test]
fn apply_metadata_update_within_existing_range() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 0..4, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item, 1..3, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of a second value over a range within a range where the
/// first value was already set. Metadata changes for the second value must be
/// recorded on the interior range.
#[test]
fn apply_metadata_update_within_existing_range_with_different_values() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(30), 400);
    metadata.apply_metadata(&item1, 0..4, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 1..3, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(1, stack_samples[1].metadata.len());
    expect_metadata_applied(&item2, &stack_samples, 1, 0, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(1, stack_samples[3].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 3, 0, &name_hashes);
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item1, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of the same item over a range enclosing a range where the
/// item was already set. No metadata changes are recorded on the interior range,
/// since they are unnecessary.
#[test]
fn apply_metadata_update_encloses_existing_range() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 1..3, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item, 0..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of a second value over a range enclosing a range where the
/// first value was already set. Metadata changes for both values must be
/// recorded.
#[test]
fn apply_metadata_update_encloses_existing_range_with_different_values() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(30), 400);
    metadata.apply_metadata(&item1, 1..3, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 0..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item2, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item2, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of an item over a range overlapping the start (but not
/// the end) of a range where the item was already set. No metadata changes are
/// recorded on the interior application, since it is unnecessary.
#[test]
fn apply_metadata_update_overlaps_begin() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 1..3, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item, 0..2, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(1, stack_samples[3].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 3, 0, &name_hashes);
    assert_eq!(0, stack_samples[4].metadata.len());
}

/// Checks application of a second different value over a range overlapping the
/// start (but not end) of a range where the first value was already set. The
/// metadata changes must be recorded on the interior application.
#[test]
fn apply_metadata_update_overlaps_begin_with_different_values() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(30), 400);
    metadata.apply_metadata(&item1, 1..3, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 0..2, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item2, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(1, stack_samples[2].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 2, 0, &name_hashes);
    assert_eq!(1, stack_samples[3].metadata.len());
    expect_metadata_unapplied(&item1, &stack_samples, 3, 0, &name_hashes);
    assert_eq!(0, stack_samples[4].metadata.len());
}

/// Checks application of an item over a range overlapping the end (but not the
/// start) of a range where the item was already set. No metadata changes are
/// recorded on the interior application, since it is unnecessary.
#[test]
fn apply_metadata_update_overlaps_end() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 0..2, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(0, stack_samples[1].metadata.len());
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 4, 0, &name_hashes);
}

/// Checks application of a second different value over a range overlapping the
/// end (but not start) of a range where the first value was already set. The
/// metadata changes must be recorded on the interior application.
#[test]
fn apply_metadata_update_overlaps_end_with_different_values() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(30), 400);
    metadata.apply_metadata(&item1, 0..2, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(1, stack_samples[0].metadata.len());
    expect_metadata_applied(&item1, &stack_samples, 0, 0, &name_hashes);
    assert_eq!(1, stack_samples[1].metadata.len());
    expect_metadata_applied(&item2, &stack_samples, 1, 0, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item2, &stack_samples, 4, 0, &name_hashes);
}

/// Checks that updating the same range several times with the same item gives
/// the same result as one update.
#[test]
fn apply_metadata_update() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item = item(3, Some(30), 300);
    metadata.apply_metadata(&item, 1..4, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(0, stack_samples[0].metadata.len());
    assert_eq!(1, stack_samples[1].metadata.len());
    expect_metadata_applied(&item, &stack_samples, 1, 0, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item, &stack_samples, 4, 0, &name_hashes);
}

/// Checks that applying to the same range with a different value overwrites the
/// initial value.
#[test]
fn apply_metadata_update_with_different_values() {
    let mut metadata = CallStackProfileMetadata::new();
    let mut stack_samples = five_samples();
    let mut name_hashes = Vec::new();
    let item1 = item(3, Some(30), 300);
    let item2 = item(3, Some(30), 400);
    metadata.apply_metadata(&item1, 1..4, &mut stack_samples, &mut name_hashes);
    metadata.apply_metadata(&item2, 1..4, &mut stack_samples, &mut name_hashes);
    assert_eq!(vec![3], name_hashes);
    assert_eq!(0, stack_samples[0].metadata.len());
    assert_eq!(1, stack_samples[1].metadata.len());
    expect_metadata_applied(&item2, &stack_samples, 1, 0, &name_hashes);
    assert_eq!(0, stack_samples[2].metadata.len());
    assert_eq!(0, stack_samples[3].metadata.len());
    assert_eq!(1, stack_samples[4].metadata.len());
    expect_metadata_unapplied(&item2, &stack_samples, 4, 0, &name_hashes);
}
