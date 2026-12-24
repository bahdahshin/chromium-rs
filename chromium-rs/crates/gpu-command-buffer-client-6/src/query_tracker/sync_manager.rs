// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `QuerySyncManager`: buckets of `QuerySync` slots in shared memory.
//!
//! The GPU writes each query's result and its completion count into one of
//! these slots. A slot is only reused after the GPU has finished with it, and
//! the buckets are returned to the shared memory allocator when they are empty.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;

use super::{CommandBufferHelper, MappedMemory};

/// Slots in one bucket.
pub const SYNCS_PER_BUCKET: usize = 256;

/// `QuerySync`: one query's slot in shared memory.
///
/// The GPU writes `process_count` and `result`. The fields are atomics so that
/// the client can read them without a data race while the GPU writes them.
#[derive(Debug, Default)]
pub struct QuerySync {
    pub process_count: AtomicI32,
    pub result: AtomicU64,
}

impl QuerySync {
    pub fn reset(&self) {
        self.process_count.store(0, Ordering::Release);
        self.result.store(0, Ordering::Relaxed);
    }
}

/// A release that is waiting for the GPU to reach `submit_count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingSync {
    pub index: u32,
    pub submit_count: i32,
}

/// A fixed-size block of `QuerySync` slots from the shared memory.
#[derive(Debug)]
pub struct Bucket {
    /// Identifies this bucket in the manager. Ids are never reused.
    pub id: u64,
    /// The shared memory block this bucket was allocated as.
    pub block_id: u64,
    pub syncs: Vec<Arc<QuerySync>>,
    pub shm_id: i32,
    pub base_shm_offset: u32,
    pub in_use_query_syncs: [bool; SYNCS_PER_BUCKET],
    pub pending_syncs: Vec<PendingSync>,
}

impl Bucket {
    fn new(
        id: u64,
        block_id: u64,
        syncs: Vec<Arc<QuerySync>>,
        shm_id: i32,
        base_shm_offset: u32,
    ) -> Self {
        Self {
            id,
            block_id,
            syncs,
            shm_id,
            base_shm_offset,
            in_use_query_syncs: [false; SYNCS_PER_BUCKET],
            pending_syncs: Vec::new(),
        }
    }

    /// `bitset::count()`.
    pub fn in_use_count(&self) -> usize {
        self.in_use_query_syncs.iter().filter(|used| **used).count()
    }

    /// `bitset::any()`.
    pub fn in_use_any(&self) -> bool {
        self.in_use_query_syncs.iter().any(|used| *used)
    }

    /// `bitset::all()`.
    pub fn in_use_all(&self) -> bool {
        self.in_use_query_syncs.iter().all(|used| *used)
    }

    fn set_in_use(&mut self, index: usize, used: bool) {
        if let Some(slot) = self.in_use_query_syncs.get_mut(index) {
            *slot = used;
        }
    }

    /// Frees each pending slot whose query the GPU has now finished.
    pub fn free_pending_syncs(&mut self) {
        let syncs = &self.syncs;
        let in_use = &mut self.in_use_query_syncs;
        self.pending_syncs.retain(|pending| {
            let done = match usize::try_from(pending.index)
                .ok()
                .and_then(|i| syncs.get(i))
            {
                Some(sync) => sync.process_count.load(Ordering::Acquire) == pending.submit_count,
                None => false,
            };
            if done {
                if let Some(slot) = in_use.get_mut(pending.index as usize) {
                    *slot = false;
                }
            }
            !done
        });
    }
}

/// The slot that one query uses. Copied into each `Query`.
#[derive(Clone, Debug)]
pub struct QueryInfo {
    /// Id of the bucket that holds the slot.
    pub bucket_id: u64,
    /// Index of the slot in its bucket.
    pub index: usize,
    /// Count of the last submission, kept in the query.
    pub submit_count: i32,
    pub sync: Arc<QuerySync>,
    pub shm_id: i32,
    pub base_shm_offset: u32,
}

/// Allocates and frees `QuerySync` slots.
pub struct QuerySyncManager {
    mapped_memory: Rc<RefCell<dyn MappedMemory>>,
    pub(crate) buckets: VecDeque<Bucket>,
    next_bucket_id: u64,
}

impl QuerySyncManager {
    pub fn new(mapped_memory: Rc<RefCell<dyn MappedMemory>>) -> Self {
        Self {
            mapped_memory,
            buckets: VecDeque::new(),
            next_bucket_id: 0,
        }
    }

    /// Finds a bucket with a free slot, or adds one, and returns a free slot.
    /// Returns `None` when the shared memory is exhausted.
    pub fn alloc(&mut self) -> Option<QueryInfo> {
        let mut bucket_index = None;
        for (i, bucket) in self.buckets.iter_mut().enumerate() {
            bucket.free_pending_syncs();
            if !bucket.in_use_all() {
                bucket_index = Some(i);
                break;
            }
        }
        let bucket_index = match bucket_index {
            Some(i) => i,
            None => {
                let block = self
                    .mapped_memory
                    .borrow_mut()
                    .alloc_query_syncs(SYNCS_PER_BUCKET)?;
                if block.syncs.is_empty() {
                    return None;
                }
                let id = self.next_bucket_id;
                self.next_bucket_id = self.next_bucket_id.wrapping_add(1);
                self.buckets.push_back(Bucket::new(
                    id,
                    block.id,
                    block.syncs,
                    block.shm_id,
                    block.shm_offset,
                ));
                self.buckets.len() - 1
            }
        };

        let bucket = self.buckets.get_mut(bucket_index)?;
        // The first free slot. The bucket has at least one, so the default of
        // 0 is never used.
        let index = bucket
            .in_use_query_syncs
            .iter()
            .position(|used| !*used)
            .unwrap_or(0);
        let sync = bucket.syncs.get(index)?.clone();
        sync.reset();
        bucket.set_in_use(index, true);
        Some(QueryInfo {
            bucket_id: bucket.id,
            index,
            submit_count: 0,
            sync,
            shm_id: bucket.shm_id,
            base_shm_offset: bucket.base_shm_offset,
        })
    }

    /// Releases a slot. If the GPU has not finished with it yet, the slot
    /// stays in use until it has.
    pub fn free(&mut self, info: &QueryInfo) {
        let Some(bucket) = self.buckets.iter_mut().find(|b| b.id == info.bucket_id) else {
            return;
        };
        if info.sync.process_count.load(Ordering::Acquire) != info.submit_count {
            // Freeing a query can't mark its slot as unused until the GPU has
            // finished it.
            bucket.pending_syncs.push(PendingSync {
                index: info.index as u32,
                submit_count: info.submit_count,
            });
        } else {
            bucket.set_in_use(info.index, false);
        }
    }

    /// Returns empty buckets to the shared memory. A bucket whose slots are
    /// all pending is returned once a token passes, so the GPU is done with
    /// it first.
    pub fn shrink(&mut self, helper: &mut dyn CommandBufferHelper) {
        let mut new_buckets = VecDeque::new();
        while let Some(mut bucket) = self.buckets.pop_front() {
            bucket.free_pending_syncs();
            if bucket.in_use_any() {
                if bucket.in_use_count() == bucket.pending_syncs.len() {
                    // Every slot in use is pending completion, so the queries
                    // were deleted. The GPU will not touch the memory after the
                    // commands issued so far.
                    let token = helper.insert_token();
                    self.mapped_memory
                        .borrow_mut()
                        .free_pending_token_query_syncs(bucket.block_id, token);
                } else {
                    new_buckets.push_back(bucket);
                }
            } else {
                // Every slot is free or complete, so the GPU will not touch
                // the memory again and it can be freed now.
                self.mapped_memory
                    .borrow_mut()
                    .free_query_syncs(bucket.block_id);
            }
        }
        self.buckets = new_buckets;
    }
}

impl Drop for QuerySyncManager {
    fn drop(&mut self) {
        while let Some(bucket) = self.buckets.pop_front() {
            self.mapped_memory
                .borrow_mut()
                .free_query_syncs(bucket.block_id);
        }
    }
}
