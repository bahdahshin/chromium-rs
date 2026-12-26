// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/context_support.h`.

use gpu_command_buffer_client_s1::sync_token::{SyncPointClientId, SyncToken};
use ui_gfx_s2::gpu_fence::GpuFence;

/// `base::RepeatingCallback<void(const char*, int32_t)>`: receives an error
/// message and its ID.
pub type ErrorMessageCallback = Box<dyn Fn(&[u8], i32)>;

/// `gpu::ContextSupport`: the services of a context that the other parts of
/// the client use. Callbacks run when the work they wait for is done.
pub trait ContextSupport {
    /// `FlushPendingWork()`: flushes the ordering barriers of all contexts.
    fn flush_pending_work(&self);

    /// `SignalSyncToken(sync_token, callback)`: runs `callback` when the sync
    /// token is signaled. The token may belong to any context.
    fn signal_sync_token(&self, sync_token: &SyncToken, callback: Box<dyn FnOnce()>);

    /// `IsSyncTokenSignaled(sync_token)`. The token must belong to this context.
    /// It may be called from any thread.
    fn is_sync_token_signaled(&self, sync_token: &SyncToken) -> bool;

    /// `GetSyncPointClientId()`.
    fn get_sync_point_client_id(&self) -> SyncPointClientId;

    /// `SignalQuery(query, callback)`: runs `callback` when the query created by
    /// `glCreateQueryEXT` has passed its `glEndQueryEXT`.
    fn signal_query(&self, query: u32, callback: Box<dyn FnOnce()>);

    /// `GetGpuFence(gpu_fence_id, callback)`: gives the GpuFence that
    /// `glInsertGpuFenceCHROMIUM` created on this context. `callback` gets
    /// `None` if there is no such fence.
    fn get_gpu_fence(&self, gpu_fence_id: u32, callback: Box<dyn FnOnce(Option<Box<GpuFence>>)>);

    /// `SetAggressivelyFreeResources(aggressively_free_resources)`: when true, the
    /// context purges its temporary resources at each flush.
    fn set_aggressively_free_resources(&self, aggressively_free_resources: bool);

    /// `SetErrorMessageCallback(callback)`: `callback` runs with the message and
    /// its ID when an error occurs. The message may not be UTF-8.
    fn set_error_message_callback(&self, callback: ErrorMessageCallback);

    /// `MapTransferCacheEntry(serialized_size)`: maps a buffer that receives the
    /// serialized data of an entry. The slice is empty on failure. A success
    /// must be paired with `unmap_and_create_transfer_cache_entry`.
    fn map_transfer_cache_entry(&mut self, serialized_size: u32) -> &mut [u8];

    /// `UnmapAndCreateTransferCacheEntry(type, id)`: unmaps the buffer and creates
    /// the entry with the data that was written into it.
    fn unmap_and_create_transfer_cache_entry(&self, entry_type: u32, id: u32);

    /// `ThreadsafeLockTransferCacheEntry(type, id)`. May be called on any thread.
    fn threadsafe_lock_transfer_cache_entry(&self, entry_type: u32, id: u32) -> bool;

    /// `UnlockTransferCacheEntries(entries)`: unlocks the entries, given as
    /// (type, ID) pairs.
    fn unlock_transfer_cache_entries(&self, entries: &[(u32, u32)]);

    /// `DeleteTransferCacheEntry(type, id)`.
    fn delete_transfer_cache_entry(&self, entry_type: u32, id: u32);

    /// `GetTransferBufferFreeSize()`.
    fn get_transfer_buffer_free_size(&self) -> u32;
}
