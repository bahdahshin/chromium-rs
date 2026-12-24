// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Client side tracking of GL queries.
//!
//! This ports `gpu/command_buffer/client/query_tracker.{h,cc}`. Each query has
//! a `QuerySync` slot in shared memory, where the GPU writes the result. The
//! client issues begin, end and counter commands through
//! [`QueryTrackerClient`], and it waits on the slot through
//! [`CommandBufferHelper`]. Shared memory allocation is supplied through
//! [`MappedMemory`].

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::gl::{
    GLenum, GLuint, GL_ANY_SAMPLES_PASSED, GL_ANY_SAMPLES_PASSED_CONSERVATIVE,
    GL_ASYNC_PIXEL_PACK_COMPLETED_CHROMIUM, GL_COMMANDS_COMPLETED_CHROMIUM,
    GL_COMMANDS_ISSUED_CHROMIUM, GL_GET_ERROR_QUERY_CHROMIUM, GL_INVALID_OPERATION, GL_NO_ERROR,
    GL_OUT_OF_MEMORY, GL_PROGRAM_COMPLETION_QUERY_CHROMIUM,
    GL_READBACK_SHADOW_COPIES_UPDATED_CHROMIUM, GL_SAMPLES_PASSED_ARB, GL_TIMESTAMP_EXT,
    GL_TIME_ELAPSED_EXT, GL_TRANSFORM_FEEDBACK_PRIMITIVES_WRITTEN,
};

mod sync_manager;

pub use sync_manager::{
    Bucket, PendingSync, QueryInfo, QuerySync, QuerySyncManager, SYNCS_PER_BUCKET,
};

/// `sizeof(QuerySync)` in the shared memory layout.
const QUERY_SYNC_SIZE: u32 = 12;

/// The subset of `CommandBufferHelper` that queries use.
pub trait CommandBufferHelper {
    /// Inserts a token. The GPU reaches it once it has run the commands
    /// before it.
    fn insert_token(&mut self) -> i32;
    /// Counts the flushes so far. Used to decide whether a query needs a flush.
    fn flush_generation(&self) -> u32;
    fn flush(&mut self);
    /// Adds `skip_count` no-op commands, so that the GPU sees more work.
    fn noop(&mut self, skip_count: u32);
    fn is_context_lost(&self) -> bool;
}

/// The commands and client state that the query tracker needs from its owner.
pub trait QueryTrackerClient {
    fn issue_begin_query(
        &mut self,
        target: GLenum,
        id: GLuint,
        sync_data_shm_id: u32,
        sync_data_shm_offset: u32,
    );
    fn issue_end_query(&mut self, target: GLenum, submit_count: GLuint);
    fn issue_query_counter(
        &mut self,
        id: GLuint,
        target: GLenum,
        sync_data_shm_id: u32,
        sync_data_shm_offset: u32,
        submit_count: GLuint,
    );
    fn issue_set_disjoint_value_sync(&mut self, sync_data_shm_id: u32, sync_data_shm_offset: u32);

    /// The pending client-side error, or `GL_NO_ERROR`.
    fn get_client_side_gl_error(&mut self) -> GLenum;
    fn set_gl_error(&mut self, error: GLenum, function_name: &str, msg: &str);
    fn cmd_buffer_helper(&mut self) -> &mut dyn CommandBufferHelper;
}

/// A block of `QuerySync` slots from the shared memory.
#[derive(Debug)]
pub struct QuerySyncBlock {
    /// Identifies the block in [`MappedMemory`] calls.
    pub id: u64,
    pub shm_id: i32,
    pub shm_offset: u32,
    pub syncs: Vec<Arc<QuerySync>>,
}

/// A block holding one [`DisjointValueSync`].
#[derive(Debug)]
pub struct DisjointBlock {
    pub id: u64,
    pub shm_id: i32,
    pub shm_offset: u32,
    pub sync: Arc<DisjointValueSync>,
}

/// The shared memory allocator for query data.
///
/// `block_id` names an allocation made by the same object. The C++ passes the
/// pointer back to `Free`, and the id plays that role here.
pub trait MappedMemory {
    /// Allocates `count` zeroed slots, or returns `None`.
    fn alloc_query_syncs(&mut self, count: usize) -> Option<QuerySyncBlock>;
    fn free_query_syncs(&mut self, block_id: u64);
    /// Frees the block once the GPU has reached `token`.
    fn free_pending_token_query_syncs(&mut self, block_id: u64, token: i32);
    fn alloc_disjoint_sync(&mut self) -> Option<DisjointBlock>;
    fn free_disjoint_sync(&mut self, block_id: u64);
}

/// The shared memory handle used by the tracker and its slot manager.
pub type SharedMappedMemory = Rc<RefCell<dyn MappedMemory>>;

/// `DisjointValueSync`: a counter that the GPU bumps when a timer query is
/// disjoint.
#[derive(Debug, Default)]
pub struct DisjointValueSync {
    disjoint_count: AtomicU32,
}

impl DisjointValueSync {
    pub fn reset(&self) {
        self.disjoint_count.store(0, Ordering::Release);
    }

    pub fn get_disjoint_count(&self) -> u32 {
        self.disjoint_count.load(Ordering::Acquire)
    }
}

/// Where a query is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueryState {
    /// Never used.
    Uninitialized,
    /// Between begin and end.
    Active,
    /// Not complete yet.
    Pending,
    /// Complete.
    Complete,
}

/// One query.
pub struct Query {
    id: GLuint,
    target: GLenum,
    info: QueryInfo,
    state: QueryState,
    token: i32,
    flush_count: u32,
    result: u64,
    on_completed_callback: Option<Box<dyn FnOnce()>>,
}

impl Query {
    fn new(id: GLuint, target: GLenum, info: QueryInfo) -> Self {
        Self {
            id,
            target,
            info,
            state: QueryState::Uninitialized,
            token: 0,
            flush_count: 0,
            result: 0,
            on_completed_callback: None,
        }
    }

    pub fn target(&self) -> GLenum {
        self.target
    }

    pub fn id(&self) -> GLuint {
        self.id
    }

    pub fn shm_id(&self) -> i32 {
        self.info.shm_id
    }

    /// Offset of this query's slot in the shared memory.
    pub fn shm_offset(&self) -> u32 {
        self.info
            .base_shm_offset
            .wrapping_add(QUERY_SYNC_SIZE.wrapping_mul(self.info.index as u32))
    }

    pub fn mark_as_active(&mut self) {
        self.state = QueryState::Active;
    }

    /// The count to use for the next submission. It wraps back to 1 before
    /// reaching `i32::MAX`, so it never equals `i32::MAX`.
    pub fn next_submit_count(&self) -> i32 {
        let submit_count = self.info.submit_count.wrapping_add(1);
        if submit_count == i32::MAX {
            1
        } else {
            submit_count
        }
    }

    pub fn mark_as_pending(&mut self, token: i32, submit_count: i32) {
        self.info.submit_count = submit_count;
        self.token = token;
        self.state = QueryState::Pending;
    }

    pub fn submit_count(&self) -> i32 {
        self.info.submit_count
    }

    pub fn token(&self) -> i32 {
        self.token
    }

    pub fn never_used(&self) -> bool {
        self.state == QueryState::Uninitialized
    }

    pub fn active(&self) -> bool {
        self.state == QueryState::Active
    }

    pub fn pending(&self) -> bool {
        self.state == QueryState::Pending
    }

    /// True when the result of this query is available.
    ///
    /// A pending result is checked against the GPU's count. When the result
    /// is not ready, this flushes if `flush_if_pending` is set and the last
    /// flush is old enough. Otherwise it adds a no-op, so the GPU gets more
    /// work to run. If the context is lost the query completes with whatever
    /// result it has.
    pub fn check_results_available(
        &mut self,
        helper: &mut dyn CommandBufferHelper,
        flush_if_pending: bool,
    ) -> bool {
        if self.pending() {
            let processed_all =
                self.info.sync.process_count.load(Ordering::Acquire) == self.submit_count();
            // The loss is checked on the helper and not on the client. The
            // client would only hear about it after this call returns, and the
            // query must still complete now.
            if processed_all || helper.is_context_lost() {
                match self.target {
                    GL_COMMANDS_ISSUED_CHROMIUM
                    | GL_ASYNC_PIXEL_PACK_COMPLETED_CHROMIUM
                    | GL_GET_ERROR_QUERY_CHROMIUM
                    | GL_PROGRAM_COMPLETION_QUERY_CHROMIUM
                    | GL_READBACK_SHADOW_COPIES_UPDATED_CHROMIUM
                    | GL_COMMANDS_COMPLETED_CHROMIUM
                    | GL_SAMPLES_PASSED_ARB
                    | GL_ANY_SAMPLES_PASSED
                    | GL_ANY_SAMPLES_PASSED_CONSERVATIVE
                    | GL_TIME_ELAPSED_EXT
                    | GL_TRANSFORM_FEEDBACK_PRIMITIVES_WRITTEN
                    | GL_TIMESTAMP_EXT => {
                        self.result = self.info.sync.result.load(Ordering::Relaxed);
                    }
                    // The C++ NOTREACHED()s for any other target. The result
                    // is left as it is.
                    _ => {}
                }
                if let Some(callback) = self.on_completed_callback.take() {
                    callback();
                }
                self.state = QueryState::Complete;
            } else if flush_if_pending
                && helper
                    .flush_generation()
                    .wrapping_sub(self.flush_count)
                    .wrapping_sub(1)
                    >= 0x8000_0000
            {
                helper.flush();
            } else {
                helper.noop(1);
            }
        }
        self.state == QueryState::Complete
    }

    /// The result. Only meaningful once the query is complete, or before it is
    /// first used.
    pub fn result(&self) -> u64 {
        self.result
    }

    /// Sets a callback that runs when the query completes. Only one can be set,
    /// and it must be set while the query is pending.
    pub fn set_completed_callback(&mut self, callback: impl FnOnce() + 'static) {
        self.on_completed_callback = Some(Box::new(callback));
    }

    fn begin(&mut self, client: &mut dyn QueryTrackerClient) {
        self.mark_as_active();
        match self.target {
            GL_GET_ERROR_QUERY_CHROMIUM => {
                // Nothing is sent on begin for error queries.
            }
            _ => {
                client.issue_begin_query(
                    self.target,
                    self.id,
                    self.shm_id() as u32,
                    self.shm_offset(),
                );
            }
        }
    }

    fn end(&mut self, client: &mut dyn QueryTrackerClient) {
        if self.target == GL_GET_ERROR_QUERY_CHROMIUM {
            let error = client.get_client_side_gl_error();
            if error == GL_NO_ERROR {
                // No client error, so start the query on the service. It ends
                // at once below.
                client.issue_begin_query(
                    self.target,
                    self.id,
                    self.shm_id() as u32,
                    self.shm_offset(),
                );
            } else {
                // A client error is returned as the result, and the service is
                // not asked.
                self.state = QueryState::Complete;
                self.result = u64::from(error);
                return;
            }
        }
        self.flush_count = client.cmd_buffer_helper().flush_generation();
        let submit_count = self.next_submit_count();
        client.issue_end_query(self.target, submit_count as GLuint);
        let token = client.cmd_buffer_helper().insert_token();
        self.mark_as_pending(token, submit_count);
    }

    fn query_counter(&mut self, client: &mut dyn QueryTrackerClient) {
        self.mark_as_active();
        self.flush_count = client.cmd_buffer_helper().flush_generation();
        let submit_count = self.next_submit_count();
        client.issue_query_counter(
            self.id,
            self.target,
            self.shm_id() as u32,
            self.shm_offset(),
            submit_count as GLuint,
        );
        let token = client.cmd_buffer_helper().insert_token();
        self.mark_as_pending(token, submit_count);
    }
}

/// Tracks queries for the client side of the command buffer.
pub struct QueryTracker {
    queries: HashMap<GLuint, Query>,
    /// The query that is active for each target, by its id. The C++ keeps a
    /// pointer, and the id names the same query.
    current_queries: BTreeMap<GLenum, GLuint>,
    query_sync_manager: QuerySyncManager,
    mapped_memory: SharedMappedMemory,
    disjoint: Option<DisjointSync>,
    disjoint_count_sync_shm_id: i32,
    disjoint_count_sync_shm_offset: u32,
    local_disjoint_count: u32,
}

/// The shared disjoint-count slot, and the block it came from.
struct DisjointSync {
    block_id: u64,
    sync: Arc<DisjointValueSync>,
}

impl QueryTracker {
    pub fn new(mapped_memory: SharedMappedMemory) -> Self {
        Self {
            queries: HashMap::new(),
            current_queries: BTreeMap::new(),
            query_sync_manager: QuerySyncManager::new(Rc::clone(&mapped_memory)),
            mapped_memory,
            disjoint: None,
            disjoint_count_sync_shm_id: -1,
            disjoint_count_sync_shm_offset: 0,
            local_disjoint_count: 0,
        }
    }

    /// Creates a query with `id` and `target`. Returns `None` when the shared
    /// memory is exhausted, or when `id` is already in use. The C++ DCHECKs
    /// the second case.
    pub fn create_query(&mut self, id: GLuint, target: GLenum) -> Option<&mut Query> {
        let info = self.query_sync_manager.alloc()?;
        if self.queries.contains_key(&id) {
            self.query_sync_manager.free(&info);
            return None;
        }
        self.queries.insert(id, Query::new(id, target, info));
        self.queries.get_mut(&id)
    }

    pub fn get_query(&mut self, id: GLuint) -> Option<&mut Query> {
        self.queries.get_mut(&id)
    }

    pub fn get_current_query(&mut self, target: GLenum) -> Option<&mut Query> {
        let id = *self.current_queries.get(&target)?;
        self.queries.get_mut(&id)
    }

    /// Removes a query. Its slot is freed now, or once the GPU is done with
    /// it.
    pub fn remove_query(&mut self, id: GLuint) {
        let Some(target) = self.queries.get(&id).map(Query::target) else {
            return;
        };
        if self.current_queries.get(&target) == Some(&id) {
            self.current_queries.remove(&target);
        }
        if let Some(query) = self.queries.remove(&id) {
            self.query_sync_manager.free(&query.info);
        }
    }

    pub fn shrink(&mut self, helper: &mut dyn CommandBufferHelper) {
        self.query_sync_manager.shrink(helper);
    }

    /// Starts query `id` for `target`, creating it if needed. Returns false
    /// and sets a GL error if the query cannot be created, or if `id` already
    /// exists with another target.
    pub fn begin_query(
        &mut self,
        id: GLuint,
        target: GLenum,
        client: &mut dyn QueryTrackerClient,
    ) -> bool {
        match self.queries.get(&id).map(Query::target) {
            None => {
                if self.create_query(id, target).is_none() {
                    client.set_gl_error(
                        GL_OUT_OF_MEMORY,
                        "glBeginQueryEXT",
                        "transfer buffer allocation failed",
                    );
                    return false;
                }
            }
            Some(existing) if existing != target => {
                client.set_gl_error(
                    GL_INVALID_OPERATION,
                    "glBeginQueryEXT",
                    "target does not match",
                );
                return false;
            }
            Some(_) => {}
        }
        // A new query has the requested target, and so does an existing one
        // here.
        self.current_queries.insert(target, id);
        if let Some(query) = self.queries.get_mut(&id) {
            query.begin(client);
        }
        true
    }

    /// Ends the active query for `target`. Sets a GL error if there is none.
    pub fn end_query(&mut self, target: GLenum, client: &mut dyn QueryTrackerClient) -> bool {
        let Some(id) = self.current_queries.get(&target).copied() else {
            client.set_gl_error(GL_INVALID_OPERATION, "glEndQueryEXT", "no active query");
            return false;
        };
        if let Some(query) = self.queries.get_mut(&id) {
            query.end(client);
        }
        self.current_queries.remove(&target);
        true
    }

    /// Records a counter query, creating the query if needed.
    pub fn query_counter(
        &mut self,
        id: GLuint,
        target: GLenum,
        client: &mut dyn QueryTrackerClient,
    ) -> bool {
        match self.queries.get(&id).map(Query::target) {
            None => {
                if self.create_query(id, target).is_none() {
                    client.set_gl_error(
                        GL_OUT_OF_MEMORY,
                        "glQueryCounterEXT",
                        "transfer buffer allocation failed",
                    );
                    return false;
                }
            }
            Some(existing) if existing != target => {
                client.set_gl_error(
                    GL_INVALID_OPERATION,
                    "glQueryCounterEXT",
                    "target does not match",
                );
                return false;
            }
            Some(_) => {}
        }
        if let Some(query) = self.queries.get_mut(&id) {
            query.query_counter(client);
        }
        true
    }

    /// Allocates the disjoint-count slot the first time, and tells the GPU
    /// where it is. Returns false if the slot cannot be allocated.
    pub fn set_disjoint_sync(&mut self, client: &mut dyn QueryTrackerClient) -> bool {
        if self.disjoint.is_none() {
            let block = self.mapped_memory.borrow_mut().alloc_disjoint_sync();
            if let Some(block) = block {
                block.sync.reset();
                self.disjoint_count_sync_shm_id = block.shm_id;
                self.disjoint_count_sync_shm_offset = block.shm_offset;
                client.issue_set_disjoint_value_sync(block.shm_id as u32, block.shm_offset);
                self.disjoint = Some(DisjointSync {
                    block_id: block.id,
                    sync: block.sync,
                });
            }
        }
        self.disjoint.is_some()
    }

    /// True once when the GPU's disjoint count has changed since the last
    /// call.
    pub fn check_and_reset_disjoint(&mut self) -> bool {
        if let Some(disjoint) = &self.disjoint {
            let disjoint_count = disjoint.sync.get_disjoint_count();
            if self.local_disjoint_count != disjoint_count {
                self.local_disjoint_count = disjoint_count;
                return true;
            }
        }
        false
    }

    pub fn disjoint_count_sync_shm_id(&self) -> i32 {
        self.disjoint_count_sync_shm_id
    }

    pub fn disjoint_count_sync_shm_offset(&self) -> u32 {
        self.disjoint_count_sync_shm_offset
    }
}

impl Drop for QueryTracker {
    fn drop(&mut self) {
        for query in self.queries.values() {
            self.query_sync_manager.free(&query.info);
        }
        if let Some(disjoint) = self.disjoint.take() {
            self.mapped_memory
                .borrow_mut()
                .free_disjoint_sync(disjoint.block_id);
        }
        // The slot manager is dropped after this, and frees its buckets.
    }
}

#[cfg(test)]
mod tests;
