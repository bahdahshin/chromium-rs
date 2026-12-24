// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `query_tracker_unittest.cc`.
//!
//! The C++ fixtures use a real `GLES2CmdHelper` and `MappedMemoryManager`. The
//! fakes below keep the same observable state: each shared memory block is
//! in use, free, or free pending a token, and the helper hands out increasing
//! tokens and counts flushes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::*;
use crate::gl::{GLuint, GL_ANY_SAMPLES_PASSED};

/// The state that `MappedMemoryManager::GetPointerStatusForTest` reports.
#[derive(Clone, Debug, PartialEq, Eq)]
enum BlockState {
    InUse,
    Free,
    FreePendingToken(i32),
}

/// Shared memory for query syncs, keyed by block id.
#[derive(Default)]
struct FakeMemory {
    next_id: u64,
    states: HashMap<u64, BlockState>,
}

impl FakeMemory {
    /// A block that was never allocated reads as free, as in the C++.
    fn status(&self, block_id: u64) -> BlockState {
        self.states
            .get(&block_id)
            .cloned()
            .unwrap_or(BlockState::Free)
    }

    fn allocate_id(&mut self) -> u64 {
        self.next_id += 1;
        self.states.insert(self.next_id, BlockState::InUse);
        self.next_id
    }
}

impl MappedMemory for FakeMemory {
    fn alloc_query_syncs(&mut self, count: usize) -> Option<QuerySyncBlock> {
        let id = self.allocate_id();
        Some(QuerySyncBlock {
            id,
            shm_id: 1,
            shm_offset: 0,
            syncs: (0..count).map(|_| Arc::new(QuerySync::default())).collect(),
        })
    }

    fn free_query_syncs(&mut self, block_id: u64) {
        self.states.insert(block_id, BlockState::Free);
    }

    fn free_pending_token_query_syncs(&mut self, block_id: u64, token: i32) {
        self.states
            .insert(block_id, BlockState::FreePendingToken(token));
    }

    fn alloc_disjoint_sync(&mut self) -> Option<DisjointBlock> {
        let id = self.allocate_id();
        Some(DisjointBlock {
            id,
            shm_id: 1,
            shm_offset: 0,
            sync: Arc::new(DisjointValueSync::default()),
        })
    }

    fn free_disjoint_sync(&mut self, block_id: u64) {
        self.states.insert(block_id, BlockState::Free);
    }
}

/// The command buffer helper that the queries use: tokens count up, and each
/// flush advances the flush generation.
#[derive(Default)]
struct FakeHelper {
    token: i32,
    flush_generation: u32,
}

impl CommandBufferHelper for FakeHelper {
    fn insert_token(&mut self) -> i32 {
        self.token += 1;
        self.token
    }

    fn flush_generation(&self) -> u32 {
        self.flush_generation
    }

    fn flush(&mut self) {
        self.flush_generation = self.flush_generation.wrapping_add(1);
    }

    fn noop(&mut self, _skip_count: u32) {}

    fn is_context_lost(&self) -> bool {
        false
    }
}

/// Shared memory, as both the concrete fake (for inspection) and the trait
/// object (for the code under test).
fn new_memory() -> (Rc<RefCell<FakeMemory>>, SharedMappedMemory) {
    let memory = Rc::new(RefCell::new(FakeMemory::default()));
    let shared: SharedMappedMemory = memory.clone();
    (memory, shared)
}

/// The bucket with `id` in the tracker's slot manager.
fn bucket_of(tracker: &mut QueryTracker, id: u64) -> &mut Bucket {
    tracker
        .query_sync_manager
        .buckets
        .iter_mut()
        .find(|bucket| bucket.id == id)
        .expect("bucket exists")
}

/// The bucket with `id` in a slot manager.
fn sync_bucket_of(manager: &mut QuerySyncManager, id: u64) -> &mut Bucket {
    manager
        .buckets
        .iter_mut()
        .find(|bucket| bucket.id == id)
        .expect("bucket exists")
}

const ID1: GLuint = 123;
const ID2: GLuint = 124;
const TOKEN: i32 = 46;
const RESULT: u64 = 456;

#[test]
fn query_sync_manager_basic() {
    let (_memory, shared) = new_memory();
    let mut manager = QuerySyncManager::new(shared);

    let mut infos = Vec::new();
    for _ in 0..4 {
        let info = manager.alloc().expect("alloc");
        assert_eq!(0, info.sync.process_count.load(Ordering::Acquire));
        assert_eq!(0, info.sync.result.load(Ordering::Relaxed));
        assert_eq!(0, info.submit_count);
        infos.push(info);
    }

    for info in &infos {
        manager.free(info);
    }
}

#[test]
fn query_sync_manager_dont_free() {
    let (_memory, shared) = new_memory();
    let mut manager = QuerySyncManager::new(shared);

    for _ in 0..4 {
        assert!(manager.alloc().is_some());
    }
}

#[test]
fn query_sync_manager_free_pending_syncs() {
    let (_memory, shared) = new_memory();
    let mut manager = QuerySyncManager::new(shared);

    let mut info = manager.alloc().expect("alloc");
    let bucket_id = info.bucket_id;

    // Mark the query as in-use.
    info.submit_count += 1;

    // Freeing the QueryInfo keeps the QuerySync busy, tracked in pending_syncs.
    manager.free(&info);
    assert!(!sync_bucket_of(&mut manager, bucket_id)
        .pending_syncs
        .is_empty());
    assert!(sync_bucket_of(&mut manager, bucket_id).in_use_any());

    // FreePendingSyncs must not free an in-use QuerySync.
    sync_bucket_of(&mut manager, bucket_id).free_pending_syncs();
    assert!(!sync_bucket_of(&mut manager, bucket_id)
        .pending_syncs
        .is_empty());
    assert!(sync_bucket_of(&mut manager, bucket_id).in_use_any());

    // Mark the query as completed.
    info.sync
        .process_count
        .store(info.submit_count, Ordering::Release);

    // FreePendingSyncs frees the QuerySync.
    sync_bucket_of(&mut manager, bucket_id).free_pending_syncs();
    assert!(sync_bucket_of(&mut manager, bucket_id)
        .pending_syncs
        .is_empty());
    assert!(!sync_bucket_of(&mut manager, bucket_id).in_use_any());

    // Allocate a new Query and mark it in-use.
    info = manager.alloc().expect("alloc");
    let bucket_id = info.bucket_id;
    info.submit_count += 1;

    // Mark the query as completed.
    info.sync
        .process_count
        .store(info.submit_count, Ordering::Release);

    // FreePendingSyncs must not free the QuerySync: the query is completed but
    // has not been deleted yet.
    sync_bucket_of(&mut manager, bucket_id).free_pending_syncs();
    assert!(sync_bucket_of(&mut manager, bucket_id).in_use_any());

    // Freeing the QueryInfo frees it immediately.
    manager.free(&info);
    assert!(sync_bucket_of(&mut manager, bucket_id)
        .pending_syncs
        .is_empty());
    assert!(!sync_bucket_of(&mut manager, bucket_id).in_use_any());
}

#[test]
fn query_sync_manager_shrink() {
    let (memory, shared) = new_memory();
    let mut manager = QuerySyncManager::new(shared);
    let mut helper = FakeHelper::default();

    let mut info = manager.alloc().expect("alloc");
    let block = sync_bucket_of(&mut manager, info.bucket_id).block_id;
    assert_eq!(BlockState::InUse, memory.borrow().status(block));

    // Shrink while a query is allocated: nothing is released.
    manager.shrink(&mut helper);
    assert_eq!(BlockState::InUse, memory.borrow().status(block));

    // Free a query that was never submitted.
    manager.free(&info);
    assert!(sync_bucket_of(&mut manager, info.bucket_id)
        .pending_syncs
        .is_empty());
    assert!(!sync_bucket_of(&mut manager, info.bucket_id).in_use_any());

    // Shrink releases the memory immediately.
    manager.shrink(&mut helper);
    assert!(manager.buckets.is_empty());
    assert_eq!(BlockState::Free, memory.borrow().status(block));

    info = manager.alloc().expect("alloc");
    let block = sync_bucket_of(&mut manager, info.bucket_id).block_id;
    assert_eq!(BlockState::InUse, memory.borrow().status(block));

    // Free a query that was submitted, but not completed.
    info.submit_count += 1;
    manager.free(&info);
    assert!(!sync_bucket_of(&mut manager, info.bucket_id)
        .pending_syncs
        .is_empty());
    assert!(sync_bucket_of(&mut manager, info.bucket_id).in_use_any());

    let last_token = helper.insert_token();

    // Shrink releases the memory, pending a new token.
    manager.shrink(&mut helper);
    assert!(manager.buckets.is_empty());
    assert_eq!(
        BlockState::FreePendingToken(last_token + 1),
        memory.borrow().status(block)
    );

    info = manager.alloc().expect("alloc");
    let block = sync_bucket_of(&mut manager, info.bucket_id).block_id;
    assert_eq!(BlockState::InUse, memory.borrow().status(block));

    // Free a query that was submitted, but not completed yet.
    info.submit_count += 1;
    let submit_count = info.submit_count;
    let sync = info.sync.clone();
    manager.free(&info);
    assert!(!sync_bucket_of(&mut manager, info.bucket_id)
        .pending_syncs
        .is_empty());
    assert!(sync_bucket_of(&mut manager, info.bucket_id).in_use_any());

    // Complete the query after Free.
    sync.process_count.store(submit_count, Ordering::Release);

    // Shrink frees the memory immediately, since the query is completed.
    manager.shrink(&mut helper);
    assert!(manager.buckets.is_empty());
    assert_eq!(BlockState::Free, memory.borrow().status(block));
}

#[test]
fn query_tracker_basic() {
    let (_memory, shared) = new_memory();
    let mut tracker = QueryTracker::new(shared);

    // Create a query.
    assert!(tracker.create_query(ID1, GL_ANY_SAMPLES_PASSED).is_some());
    // The same query is returned by id.
    assert!(tracker.get_query(ID1).is_some());
    // Nothing for a non-existent query.
    assert!(tracker.get_query(ID2).is_none());
    // Delete the query.
    tracker.remove_query(ID1);
    // Nothing once it is deleted.
    assert!(tracker.get_query(ID1).is_none());
}

#[test]
fn query_tracker_query() {
    let (_memory, shared) = new_memory();
    let mut tracker = QueryTracker::new(shared);
    let mut helper = FakeHelper::default();

    // Create a query.
    let query = tracker
        .create_query(ID1, GL_ANY_SAMPLES_PASSED)
        .expect("query");
    assert!(query.never_used());
    assert!(!query.pending());
    assert_eq!(0, query.token());
    assert_eq!(0, query.submit_count());

    // MarkAsActive.
    query.mark_as_active();
    assert!(!query.never_used());
    assert!(!query.pending());
    assert_eq!(0, query.token());
    assert_eq!(0, query.submit_count());
    assert_eq!(1, query.next_submit_count());

    // MarkAsPending.
    let submit = query.next_submit_count();
    query.mark_as_pending(TOKEN, submit);
    assert!(!query.never_used());
    assert!(query.pending());
    assert_eq!(TOKEN, query.token());
    assert_eq!(1, query.submit_count());

    // Flush only once if no more flushes happen between the end-query command
    // and CheckResultsAvailable. Noop advances put, so the flush in
    // CheckResultsAvailable goes through and updates the flush generation.
    helper.noop(1);

    // Store the flush generation after the end query.
    let mut gen1 = helper.flush_generation();

    let mut flush_if_pending = false;
    assert!(!query.check_results_available(&mut helper, flush_if_pending));
    assert!(!query.never_used());
    assert!(query.pending());

    // No flush happens when flush_if_pending is false.
    let mut gen2 = helper.flush_generation();
    assert_eq!(gen1, gen2);

    flush_if_pending = true;

    // CheckResultsAvailable with a flush.
    assert!(!query.check_results_available(&mut helper, flush_if_pending));
    assert!(!query.never_used());
    assert!(query.pending());

    gen2 = helper.flush_generation();
    assert_ne!(gen1, gen2);

    // Repeated calls do not flush unnecessarily.
    assert!(!query.check_results_available(&mut helper, flush_if_pending));
    gen1 = helper.flush_generation();
    assert_eq!(gen1, gen2);
    assert!(!query.check_results_available(&mut helper, flush_if_pending));
    gen1 = helper.flush_generation();
    assert_eq!(gen1, gen2);

    // Simulate the GPU process marking the query as available.
    let sync = query.info.sync.clone();
    sync.process_count
        .store(query.submit_count(), Ordering::Release);
    sync.result.store(RESULT, Ordering::Relaxed);

    // CheckResultsAvailable now reports the result.
    assert!(query.check_results_available(&mut helper, flush_if_pending));
    assert_eq!(RESULT, query.result());
    assert!(!query.never_used());
    assert!(!query.pending());
}

#[test]
fn query_tracker_remove() {
    let (_memory, shared) = new_memory();
    let mut tracker = QueryTracker::new(shared);

    // Create a query.
    let bucket_id = {
        let query = tracker
            .create_query(ID1, GL_ANY_SAMPLES_PASSED)
            .expect("query");
        query.info.bucket_id
    };
    assert_eq!(1, bucket_of(&mut tracker, bucket_id).in_use_count());

    let query = tracker.get_query(ID1).expect("query");
    query.mark_as_active();
    let submit_count = query.next_submit_count();
    query.mark_as_pending(TOKEN, submit_count);
    let sync = query.info.sync.clone();

    tracker.remove_query(ID1);
    // Nothing for a non-existent query.
    assert!(tracker.get_query(ID1).is_none());

    // The memory was not freed.
    assert_eq!(1, bucket_of(&mut tracker, bucket_id).in_use_count());
    assert_eq!(1, bucket_of(&mut tracker, bucket_id).pending_syncs.len());

    // Simulate the GPU process marking the query as available.
    sync.result.store(RESULT, Ordering::Relaxed);
    sync.process_count.store(submit_count, Ordering::Release);

    // FreePendingSyncs releases the slot.
    bucket_of(&mut tracker, bucket_id).free_pending_syncs();
    assert_eq!(0, bucket_of(&mut tracker, bucket_id).in_use_count());
}

#[test]
fn query_tracker_remove_active() {
    let (_memory, shared) = new_memory();
    let mut tracker = QueryTracker::new(shared);

    // Create a query.
    let bucket_id = {
        let query = tracker
            .create_query(ID1, GL_ANY_SAMPLES_PASSED)
            .expect("query");
        query.info.bucket_id
    };
    assert_eq!(1, bucket_of(&mut tracker, bucket_id).in_use_count());

    tracker.get_query(ID1).expect("query").mark_as_active();

    tracker.remove_query(ID1);
    // Nothing for a non-existent query.
    assert!(tracker.get_query(ID1).is_none());

    // The memory was freed.
    assert_eq!(0, bucket_of(&mut tracker, bucket_id).in_use_count());
    assert_eq!(0, bucket_of(&mut tracker, bucket_id).pending_syncs.len());
}

#[test]
fn query_tracker_many_queries() {
    const TEST_SIZE: usize = 4000;
    const _: () = assert!(TEST_SIZE > SYNCS_PER_BUCKET);

    let (_memory, shared) = new_memory();
    let mut tracker = QueryTracker::new(shared);

    // Create lots of queries.
    let mut ids: Vec<GLuint> = Vec::new();
    for i in 0..TEST_SIZE {
        let id = ID1 + i as GLuint;
        let bucket_id = {
            let query = tracker
                .create_query(id, GL_ANY_SAMPLES_PASSED)
                .expect("query");
            query.info.bucket_id
        };
        ids.push(id);
        assert!(bucket_of(&mut tracker, bucket_id).in_use_count() >= 1);
    }

    let first_bucket_id = tracker.get_query(ID1).expect("query").info.bucket_id;
    assert_eq!(
        SYNCS_PER_BUCKET,
        bucket_of(&mut tracker, first_bucket_id).in_use_count()
    );

    while let Some(id) = ids.pop() {
        let query = tracker.get_query(id).expect("query");
        assert_eq!(id, query.id());
        query.mark_as_active();
        let submit_count = query.next_submit_count();
        query.mark_as_pending(TOKEN, submit_count);
        let sync = query.info.sync.clone();
        let bucket_id = query.info.bucket_id;

        let use_count_before_remove = bucket_of(&mut tracker, bucket_id).in_use_count();
        bucket_of(&mut tracker, bucket_id).free_pending_syncs();
        assert_eq!(
            use_count_before_remove,
            bucket_of(&mut tracker, bucket_id).in_use_count()
        );
        tracker.remove_query(id);
        // Nothing for a non-existent query.
        assert!(tracker.get_query(id).is_none());

        // The memory is not freed, since the query is not completed.
        assert_eq!(
            use_count_before_remove,
            bucket_of(&mut tracker, bucket_id).in_use_count()
        );

        // Simulate the GPU process marking the query as available.
        sync.process_count.store(submit_count, Ordering::Release);
        sync.result.store(RESULT, Ordering::Relaxed);

        // FreePendingSyncs releases exactly this query's slot.
        bucket_of(&mut tracker, bucket_id).free_pending_syncs();
        assert_eq!(
            use_count_before_remove - 1,
            bucket_of(&mut tracker, bucket_id).in_use_count()
        );
    }
}
