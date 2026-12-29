// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/client/implementation_base.h` and `.cc`: the
//! functionality that GLES2Implementation and RasterImplementation share.
//!
//! The C++ class has two pure virtual methods, `IssueShallowFlush` and
//! `SetGLError`. They are the [`ImplementationBaseHooks`] trait, which the
//! derived client passes to the methods that need them.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpu_command_buffer_client_6::query_tracker::{
    CommandBufferHelper as QueryCommandBufferHelper, DisjointBlock, DisjointValueSync,
    MappedMemory as QueryMappedMemory, QuerySync, QuerySyncBlock, QueryTracker,
};
use gpu_command_buffer_client_s1::sync_token::{
    SyncPointClientId, SyncToken, GL_SYNC_TOKEN_SIZE_CHROMIUM,
};
use gpu_command_buffer_s1::buffer::get_buffer_guid_for_tracing;
use gpu_command_buffer_s1::context_result::ContextResult;
use gpu_command_buffer_s1::gpu_control_client::GpuControlClient;
use gpu_command_buffer_s1::shared_memory_limits::SharedMemoryLimits;
use gpu_command_buffer_s2::cmd_buffer_helper::CommandBufferHelper;
use gpu_command_buffer_s2::gpu_control::GpuControl;
use gpu_command_buffer_s2::mapped_memory::{MappedBlock, MappedMemoryManager};
use gpu_command_buffer_s2::memory_dump::{
    MemoryDumpArgs, MemoryDumpLevelOfDetail, ProcessMemoryDump,
};
use gpu_command_buffer_s3::capabilities::Capabilities;
use gpu_command_buffer_s4::transfer_buffer::{
    ScopedResultPtr, ScopedTransferBufferPtr, TransferBufferInterface,
};
use third_party_api::crypto::Digest;

/// `GL_INVALID_VALUE`.
const GL_INVALID_VALUE: u32 = 0x0501;

/// The bytes of one sync token, as the GL extension passes them.
pub type SyncTokenBytes = [u8; GL_SYNC_TOKEN_SIZE_CHROMIUM];

/// `ImplementationBase::kMaxSizeOfSimpleResult`.
pub const MAX_SIZE_OF_SIMPLE_RESULT: u32 = 16 * 4;

/// `ImplementationBase::kStartingOffset`. Used by tests only.
pub const STARTING_OFFSET: u32 = MAX_SIZE_OF_SIMPLE_RESULT;

/// `ImplementationBase::kAlignment`: the alignment of allocations.
pub const ALIGNMENT: u32 = 16;

/// `ImplementationBase::kResultBucketId`. Public for testing only.
pub const RESULT_BUCKET_ID: u32 = 1;

/// The pure virtual methods of `ImplementationBase`, which the derived client
/// implements.
pub trait ImplementationBaseHooks {
    /// `IssueShallowFlush()`.
    fn issue_shallow_flush(&mut self);

    /// `SetGLError(error, function_name, msg)`.
    fn set_gl_error(&mut self, error: u32, function_name: &str, msg: &str);
}

/// `RunIfContextNotLost(callback)`: runs the callback unless the lost context
/// callback has run. `lost_context_callback_run` is shared with the callbacks
/// that the GPU control makes.
fn run_if_context_not_lost(lost_context_callback_run: &Cell<bool>, callback: Box<dyn FnOnce()>) {
    if !lost_context_callback_run.get() {
        callback();
    }
}

/// `QuerySync` in the shared memory layout (`sizeof(QuerySync)`).
const QUERY_SYNC_SIZE: u32 = 12;

/// `sizeof(DisjointValueSync)`: one `uint32_t`.
const DISJOINT_VALUE_SYNC_SIZE: u32 = 4;

/// Gives the query tracker its allocations from the mapped memory manager.
/// Each block is kept by its id, so that it can be freed or freed after a
/// token. The query tracker's `QuerySync` objects are its own, as its
/// `QuerySync` type defines them, and the blocks give their shared memory
/// address.
pub struct QueryMappedMemoryAdapter {
    manager: Rc<MappedMemoryManager>,
    blocks: HashMap<u64, MappedBlock>,
    next_id: u64,
}

impl QueryMappedMemoryAdapter {
    fn new(manager: Rc<MappedMemoryManager>) -> Self {
        Self {
            manager,
            blocks: HashMap::new(),
            next_id: 0,
        }
    }

    /// Allocates `size` bytes, or returns `None` when the manager gives an
    /// empty block.
    fn allocate(&mut self, size: u32) -> Option<(u64, MappedBlock)> {
        let block = self.manager.alloc(size);
        if block.is_empty() {
            return None;
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.blocks.insert(id, block.clone());
        Some((id, block))
    }
}

impl QueryMappedMemory for QueryMappedMemoryAdapter {
    fn alloc_query_syncs(&mut self, count: usize) -> Option<QuerySyncBlock> {
        let size = u32::try_from(count).ok()?.checked_mul(QUERY_SYNC_SIZE)?;
        let (id, block) = self.allocate(size)?;
        Some(QuerySyncBlock {
            id,
            shm_id: block.shm_id(),
            shm_offset: block.offset(),
            syncs: (0..count).map(|_| Arc::new(QuerySync::default())).collect(),
        })
    }

    fn free_query_syncs(&mut self, block_id: u64) {
        if let Some(block) = self.blocks.remove(&block_id) {
            self.manager.free(&block);
        }
    }

    fn free_pending_token_query_syncs(&mut self, block_id: u64, token: i32) {
        if let Some(block) = self.blocks.remove(&block_id) {
            self.manager.free_pending_token(&block, token);
        }
    }

    fn alloc_disjoint_sync(&mut self) -> Option<DisjointBlock> {
        let (id, block) = self.allocate(DISJOINT_VALUE_SYNC_SIZE)?;
        Some(DisjointBlock {
            id,
            shm_id: block.shm_id(),
            shm_offset: block.offset(),
            sync: Arc::new(DisjointValueSync::default()),
        })
    }

    fn free_disjoint_sync(&mut self, block_id: u64) {
        if let Some(block) = self.blocks.remove(&block_id) {
            self.manager.free(&block);
        }
    }
}

/// Gives the query tracker the command buffer helper. The helper is borrowed
/// for each call only.
struct QueryHelperAdapter<'a>(&'a RefCell<CommandBufferHelper>);

impl QueryCommandBufferHelper for QueryHelperAdapter<'_> {
    fn insert_token(&mut self) -> i32 {
        self.0.borrow_mut().insert_token()
    }

    fn flush_generation(&self) -> u32 {
        self.0.borrow().flush_generation()
    }

    fn flush(&mut self) {
        self.0.borrow_mut().flush();
    }

    fn noop(&mut self, skip_count: u32) {
        self.0.borrow_mut().noop(skip_count);
    }

    fn is_context_lost(&self) -> bool {
        self.0.borrow_mut().is_context_lost()
    }
}

/// `ImplementationBase`: the state and logic shared by the GL and raster
/// clients.
///
/// The `ContextSupport` and `GpuControlClient` interfaces are left to the
/// owner, since they need the object to be shared. The owner passes its
/// `GpuControlClient` to [`ImplementationBase::initialize_with_client`].
pub struct ImplementationBase {
    helper: Rc<RefCell<CommandBufferHelper>>,
    transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
    gpu_control: Rc<RefCell<dyn GpuControl>>,
    capabilities: Capabilities,
    /// Shared with the query tracker's allocator, so it is an `Rc`.
    mapped_memory: Option<Rc<MappedMemoryManager>>,
    /// `query_tracker_`: created by `Initialize`.
    query_tracker: Option<QueryTracker>,
    lost_context_callback: Option<Box<dyn FnOnce()>>,
    // `lost_context_callback_run_`, shared with the callbacks that the GPU
    // control runs.
    lost_context_callback_run: Rc<Cell<bool>>,
}

impl Drop for ImplementationBase {
    /// `~ImplementationBase`. The GPU control outlives this object, so the
    /// client is cleared on it before this object goes. The borrow is not
    /// expected to be held here, as in the C++.
    fn drop(&mut self) {
        self.gpu_control.borrow_mut().set_gpu_control_client(None);
    }
}

impl ImplementationBase {
    /// `ImplementationBase(helper, transfer_buffer, gpu_control)`. The
    /// capabilities are read from the GPU control now.
    pub fn new(
        helper: Rc<RefCell<CommandBufferHelper>>,
        transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
        gpu_control: Rc<RefCell<dyn GpuControl>>,
    ) -> Self {
        let capabilities = gpu_control.borrow().get_capabilities().clone();
        Self {
            helper,
            transfer_buffer,
            gpu_control,
            capabilities,
            mapped_memory: None,
            query_tracker: None,
            lost_context_callback: None,
            lost_context_callback_run: Rc::new(Cell::new(false)),
        }
    }

    /// `capabilities()`.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// `FreeUnusedSharedMemory()`.
    pub fn free_unused_shared_memory(&self) {
        if let Some(mapped_memory) = &self.mapped_memory {
            mapped_memory.free_unused();
        }
    }

    /// `FreeEverything()`.
    pub fn free_everything(&mut self) {
        if let Some(query_tracker) = self.query_tracker.as_mut() {
            query_tracker.shrink(&mut QueryHelperAdapter(&self.helper));
        }
        self.free_unused_shared_memory();
        self.transfer_buffer.borrow_mut().free();
        self.helper.borrow_mut().free_ring_buffer();
    }

    /// `SetLostContextCallback(callback)`.
    pub fn set_lost_context_callback(&mut self, callback: Box<dyn FnOnce()>) {
        self.lost_context_callback = Some(callback);
    }

    /// Runs the lost context callback, as the GPU control reports a lost
    /// context. The callback runs once.
    pub fn run_lost_context_callback(&mut self) {
        self.lost_context_callback_run.set(true);
        if let Some(callback) = self.lost_context_callback.take() {
            callback();
        }
    }

    /// `FlushPendingWork()`.
    pub fn flush_pending_work(&self) {
        self.gpu_control.borrow_mut().flush_pending_work();
    }

    /// `SignalSyncToken(sync_token, callback)`. Only a verified sync token can
    /// go across IPC. An invalid one runs the callback at once.
    pub fn signal_sync_token(&mut self, sync_token: &SyncToken, callback: Box<dyn FnOnce()>) {
        let mut verified_sync_token = SyncToken::default();
        if sync_token.has_data()
            && self.get_verified_sync_token_for_ipc(sync_token, &mut verified_sync_token)
        {
            let run = Rc::clone(&self.lost_context_callback_run);
            self.gpu_control.borrow_mut().signal_sync_token(
                &verified_sync_token,
                Box::new(move || run_if_context_not_lost(&run, callback)),
            );
        } else {
            callback();
        }
    }

    /// `IsSyncTokenSignaled(sync_token)`.
    ///
    /// # Panics
    ///
    /// Panics if the sync token belongs to another context, as the C++ DCHECKs
    /// check in debug builds.
    pub fn is_sync_token_signaled(&mut self, sync_token: &SyncToken) -> bool {
        let mut gpu_control = self.gpu_control.borrow_mut();
        debug_assert_eq!(gpu_control.get_namespace_id(), sync_token.namespace_id());
        debug_assert_eq!(
            gpu_control.get_command_buffer_id(),
            sync_token.command_buffer_id()
        );
        gpu_control.is_fence_sync_released(sync_token.release_count())
    }

    /// `GetSyncPointClientId()`.
    pub fn get_sync_point_client_id(&self) -> SyncPointClientId {
        let gpu_control = self.gpu_control.borrow();
        SyncPointClientId {
            namespace_id: gpu_control.get_namespace_id(),
            command_buffer_id: gpu_control.get_command_buffer_id(),
        }
    }

    /// `GenSyncToken(sync_token)`: makes a verified sync token for the work
    /// that is issued so far.
    pub fn gen_sync_token(
        &mut self,
        hooks: &mut dyn ImplementationBaseHooks,
        sync_token: Option<&mut SyncTokenBytes>,
    ) {
        let Some(sync_token) = sync_token else {
            hooks.set_gl_error(
                GL_INVALID_VALUE,
                "glGenSyncTokenCHROMIUM",
                "empty sync_token",
            );
            return;
        };

        let fence_sync = self.insert_release_fence_sync();
        self.helper.borrow_mut().ordering_barrier();
        self.gpu_control.borrow_mut().ensure_work_visible();

        // Copy the data over after setting the data to ensure alignment.
        let mut sync_token_data = self.new_sync_token(fence_sync);
        sync_token_data.set_verify_flush();
        *sync_token = sync_token_data.get_const_data();
    }

    /// `GenUnverifiedSyncToken(sync_token)`.
    pub fn gen_unverified_sync_token(
        &mut self,
        hooks: &mut dyn ImplementationBaseHooks,
        sync_token: Option<&mut SyncTokenBytes>,
    ) {
        let Some(sync_token) = sync_token else {
            hooks.set_gl_error(
                GL_INVALID_VALUE,
                "glGenUnverifiedSyncTokenCHROMIUM",
                "empty sync_token",
            );
            return;
        };

        let fence_sync = self.insert_release_fence_sync();
        self.helper.borrow_mut().ordering_barrier();

        // Copy the data over after setting the data to ensure alignment.
        let sync_token_data = self.new_sync_token(fence_sync);
        *sync_token = sync_token_data.get_const_data();
    }

    /// `VerifySyncTokens(sync_tokens, count)`. Each present sync token that
    /// is not verified is verified, and written back. An entry that is not
    /// present (a null pointer in C++) is skipped.
    pub fn verify_sync_tokens(
        &mut self,
        hooks: &mut dyn ImplementationBaseHooks,
        sync_tokens: &mut [Option<&mut SyncTokenBytes>],
    ) {
        let mut requires_synchronization = false;
        for entry in sync_tokens.iter_mut() {
            let Some(bytes) = entry else {
                continue;
            };
            let mut sync_token = SyncToken::default();
            sync_token.set_data(bytes);

            if sync_token.has_data() && !sync_token.verified_flush() {
                let input = sync_token;
                if !self.get_verified_sync_token_for_ipc(&input, &mut sync_token) {
                    hooks.set_gl_error(
                        GL_INVALID_VALUE,
                        "glVerifySyncTokensCHROMIUM",
                        "Cannot verify sync token using this context.",
                    );
                    return;
                }
                requires_synchronization = true;
                debug_assert!(sync_token.verified_flush());
            }

            // Set the verify bit on empty sync tokens too.
            sync_token.set_verify_flush();
            **bytes = sync_token.get_const_data();
        }

        // Ensure all the fence syncs are visible on the GPU service.
        if requires_synchronization {
            self.gpu_control.borrow_mut().ensure_work_visible();
        }
    }

    /// `WaitSyncToken(sync_token)`. A null sync token does nothing.
    pub fn wait_sync_token(
        &mut self,
        hooks: &mut dyn ImplementationBaseHooks,
        sync_token_data: Option<&SyncTokenBytes>,
    ) {
        let Some(sync_token_data) = sync_token_data else {
            return;
        };

        let mut sync_token = SyncToken::default();
        sync_token.set_data(sync_token_data);
        if !sync_token.has_data() {
            return;
        }

        let mut verified_sync_token = SyncToken::default();
        if !self.get_verified_sync_token_for_ipc(&sync_token, &mut verified_sync_token) {
            hooks.set_gl_error(
                GL_INVALID_VALUE,
                "glWaitSyncTokenCHROMIUM",
                "Cannot wait on sync_token which has not been verified",
            );
            return;
        }

        // The sync token is enqueued after the command is inserted, so that it
        // is not included in an automatic flush.
        self.gpu_control
            .borrow_mut()
            .wait_sync_token(&verified_sync_token);
    }

    /// `SignalQuery(query, callback)`. The commands entered so far are flushed
    /// first, so that the query follows the `glBeginQueryEXT` calls.
    pub fn signal_query(
        &mut self,
        hooks: &mut dyn ImplementationBaseHooks,
        query: u32,
        callback: Box<dyn FnOnce()>,
    ) {
        hooks.issue_shallow_flush();
        let run = Rc::clone(&self.lost_context_callback_run);
        self.gpu_control.borrow_mut().signal_query(
            query,
            Box::new(move || run_if_context_not_lost(&run, callback)),
        );
    }

    /// `GetGpuFence(gpu_fence_id, callback)`. The shallow flush makes sure the
    /// fence is requested after the preceding `CreateGpuFenceCHROMIUM` call.
    pub fn get_gpu_fence(
        &mut self,
        hooks: &mut dyn ImplementationBaseHooks,
        gpu_fence_id: u32,
        callback: Box<dyn FnOnce(Option<Box<ui_gfx_s2::gpu_fence::GpuFence>>)>,
    ) {
        hooks.issue_shallow_flush();
        self.gpu_control
            .borrow_mut()
            .get_gpu_fence(gpu_fence_id, callback);
    }

    /// `Initialize(limits)` of the C++, with its `SetGpuControlClient(this)`
    /// call. `client` is the owner's `GpuControlClient`, which the GPU control
    /// gets. The C++ sets it first, before the transfer buffer is set up.
    pub fn initialize_with_client(
        &mut self,
        limits: &SharedMemoryLimits,
        client: Rc<dyn GpuControlClient>,
    ) -> ContextResult {
        self.gpu_control
            .borrow_mut()
            .set_gpu_control_client(Some(client));
        self.initialize(limits)
    }

    /// `Initialize(limits)` of the C++, for an owner that has already set its
    /// GPU control client. It sets up the transfer buffer, creates the mapped
    /// memory manager and the query tracker, and returns a fatal failure if
    /// the transfer buffer cannot be set up. The client is not set here: use
    /// [`ImplementationBase::initialize_with_client`] for that.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if the limits are not ordered as the C++
    /// DCHECKs require.
    pub fn initialize(&mut self, limits: &SharedMemoryLimits) -> ContextResult {
        debug_assert!(limits.start_transfer_buffer_size >= limits.min_transfer_buffer_size);
        debug_assert!(limits.start_transfer_buffer_size <= limits.max_transfer_buffer_size);
        debug_assert!(limits.min_transfer_buffer_size >= STARTING_OFFSET);

        let initialized = self.transfer_buffer.borrow_mut().initialize(
            limits.start_transfer_buffer_size,
            STARTING_OFFSET,
            limits.min_transfer_buffer_size,
            limits.max_transfer_buffer_size,
            ALIGNMENT,
        );
        if !initialized {
            // TransferBuffer::Initialize does not fail for transient reasons
            // such as a lost context.
            return ContextResult::FatalFailure;
        }

        let mapped_memory = Rc::new(MappedMemoryManager::new(
            Rc::clone(&self.helper),
            limits.mapped_memory_reclaim_limit as usize,
        ));
        mapped_memory.set_chunk_size_multiple(limits.mapped_memory_chunk_size);
        let query_mapped_memory = Rc::new(RefCell::new(QueryMappedMemoryAdapter::new(Rc::clone(
            &mapped_memory,
        ))));
        self.mapped_memory = Some(mapped_memory);
        self.query_tracker = Some(QueryTracker::new(query_mapped_memory));
        ContextResult::Success
    }

    /// `WaitForCmd()`: waits for all commands to execute.
    pub fn wait_for_cmd(&mut self) -> bool {
        self.helper.borrow_mut().finish()
    }

    /// `GetResultShmId()`.
    pub fn get_result_shm_id(&self) -> i32 {
        self.transfer_buffer.borrow_mut().get_shm_id()
    }

    /// `GetResultAs<T>()`: the result area of the transfer buffer, as a `T`.
    pub fn get_result_as<T>(&self) -> ScopedResultPtr<T> {
        ScopedResultPtr::new(Rc::clone(&self.transfer_buffer))
    }

    /// `GetBucketContents(bucket_id, data)`: reads the bucket. Returns false if
    /// the read fails. The data is bytes, which may not be UTF-8.
    pub fn get_bucket_contents(&mut self, bucket_id: u32, data: &mut Vec<u8>) -> bool {
        const START_SIZE: u32 = 32 * 1024;
        let mut buffer = ScopedTransferBufferPtr::new(
            START_SIZE,
            Rc::clone(&self.helper),
            Rc::clone(&self.transfer_buffer),
        );
        if !buffer.valid() {
            return false;
        }

        let mut size: u32;
        {
            // The result pointer is scoped to this block, because it can be
            // invalidated below when resizing the transfer buffer pointer
            // reallocates the buffer.
            let result = self.get_result_as::<u32>();
            if !result.is_valid() {
                return false;
            }
            let _ = result.write_bytes(0, &0u32.to_ne_bytes());
            let result_shm_id = self.get_result_shm_id();
            self.helper.borrow_mut().get_bucket_start(
                bucket_id,
                result_shm_id as u32,
                result.offset(),
                buffer.size(),
                buffer.shm_id() as u32,
                buffer.offset(),
            );
            self.wait_for_cmd();
            size = read_u32(result.read_bytes(0, 4).as_deref());
        }

        data.clear();
        data.resize(size as usize, 0);
        if size > 0 {
            let mut offset: u32 = 0;
            while size > 0 {
                if !buffer.valid() {
                    buffer.reset(size);
                    if !buffer.valid() {
                        return false;
                    }
                    self.helper.borrow_mut().get_bucket_data(
                        bucket_id,
                        offset,
                        buffer.size(),
                        buffer.shm_id() as u32,
                        buffer.offset(),
                    );
                    if !self.wait_for_cmd() {
                        data.clear();
                        return false;
                    }
                }
                let size_to_copy = size.min(buffer.size());
                let Some(bytes) = buffer.read_bytes(0, size_to_copy) else {
                    data.clear();
                    return false;
                };
                let start = offset as usize;
                let Some(dst) = data.get_mut(start..start + bytes.len()) else {
                    data.clear();
                    return false;
                };
                dst.copy_from_slice(&bytes);
                offset += size_to_copy;
                size -= size_to_copy;
                buffer.release();
            }
            // Free the bucket. This is not required, but it frees the memory,
            // and the client does not wait for the result.
            self.helper.borrow_mut().set_bucket_size(bucket_id, 0);
        }
        true
    }

    /// `SetBucketContents(bucket_id, data, size)`: writes the first `size`
    /// bytes of `data` into the bucket. A `size` of 0 only clears the bucket.
    pub fn set_bucket_contents(&mut self, bucket_id: u32, data: &[u8], size: u32) {
        self.helper.borrow_mut().set_bucket_size(bucket_id, size);
        let mut size = size;
        if size > 0 {
            let mut offset: u32 = 0;
            while size > 0 {
                let buffer = ScopedTransferBufferPtr::new(
                    size,
                    Rc::clone(&self.helper),
                    Rc::clone(&self.transfer_buffer),
                );
                if !buffer.valid() {
                    return;
                }
                let start = offset as usize;
                let Some(chunk) = data.get(start..start + buffer.size() as usize) else {
                    return;
                };
                if !buffer.write_bytes(0, chunk) {
                    return;
                }
                self.helper.borrow_mut().set_bucket_data(
                    bucket_id,
                    offset,
                    buffer.size(),
                    buffer.shm_id() as u32,
                    buffer.offset(),
                );
                offset += buffer.size();
                size -= buffer.size();
            }
        }
    }

    /// `SetBucketAsCString(bucket_id, str)`. The string ends at its first NUL
    /// byte, and the bucket holds it with the NUL. `None` clears the bucket.
    pub fn set_bucket_as_c_string(&mut self, bucket_id: u32, str: Option<&[u8]>) {
        match str {
            Some(str) => {
                let len = str.iter().position(|&byte| byte == 0).unwrap_or(str.len());
                let mut data = str[..len].to_vec();
                data.push(0);
                let size = u32::try_from(data.len()).unwrap_or(0);
                self.set_bucket_contents(bucket_id, &data, size);
            }
            None => self.helper.borrow_mut().set_bucket_size(bucket_id, 0),
        }
    }

    /// `GetBucketAsString(bucket_id, str)`. Returns false if there is no string
    /// in the bucket, which is a different case from the empty string.
    pub fn get_bucket_as_string(&mut self, bucket_id: u32, str: &mut Vec<u8>) -> bool {
        let mut data = Vec::new();
        // Strings are passed NUL terminated: the empty string is one byte, and
        // no string is zero bytes.
        if !self.get_bucket_contents(bucket_id, &mut data) {
            return false;
        }
        if data.is_empty() {
            return false;
        }
        data.pop();
        *str = data;
        true
    }

    /// `SetBucketAsString(bucket_id, str)`. The bucket holds the bytes with a
    /// NUL. If that length does not fit in 32 bits, the bucket is cleared.
    pub fn set_bucket_as_string(&mut self, bucket_id: u32, str: &[u8]) {
        let mut data = str.to_vec();
        data.push(0);
        let size = u32::try_from(data.len()).unwrap_or(0);
        self.set_bucket_contents(bucket_id, &data, size);
    }

    /// `GetVerifiedSyncTokenForIPC(sync_token, verified_sync_token)`. A sync
    /// token that is not verified can only be verified if the GPU control
    /// allows it.
    pub fn get_verified_sync_token_for_ipc(
        &mut self,
        sync_token: &SyncToken,
        verified_sync_token: &mut SyncToken,
    ) -> bool {
        debug_assert!(sync_token.has_data());
        if !sync_token.verified_flush()
            && !self
                .gpu_control
                .borrow_mut()
                .can_wait_unverified_sync_token(sync_token)
        {
            return false;
        }
        *verified_sync_token = *sync_token;
        verified_sync_token.set_verify_flush();
        true
    }

    /// `RunIfContextNotLost(callback)`.
    pub fn run_if_context_not_lost_callback(&self, callback: Box<dyn FnOnce()>) {
        run_if_context_not_lost(&self.lost_context_callback_run, callback);
    }

    /// `OnMemoryDump(args, pmd)`: dumps the transfer buffer. The mapped memory
    /// manager's dump is run first, with the digest that makes the buffer GUIDs.
    pub fn on_memory_dump(
        &mut self,
        args: &MemoryDumpArgs,
        digest: &dyn Digest,
        tracing_process_id: u64,
        pmd: &mut dyn ProcessMemoryDump,
    ) -> bool {
        // Dump the owned mapped memory as well.
        if let Some(mapped_memory) = &self.mapped_memory {
            mapped_memory.on_memory_dump(*args, digest, tracing_process_id, pmd);
        }

        let mut transfer_buffer = self.transfer_buffer.borrow_mut();
        if !transfer_buffer.have_buffer() {
            return true;
        }

        let shm_id = transfer_buffer.get_shm_id();
        let dump =
            pmd.create_allocator_dump(&format!("gpu/transfer_buffer_memory/buffer_0x{:x}", shm_id));
        pmd.add_scalar(dump, "size", "bytes", u64::from(transfer_buffer.get_size()));

        if args.level_of_detail != MemoryDumpLevelOfDetail::Background {
            pmd.add_scalar(
                dump,
                "free_size",
                "bytes",
                u64::from(transfer_buffer.get_fragmented_free_size()),
            );
            let shared_memory_guid = transfer_buffer.shared_memory_guid();
            const IMPORTANCE: i32 = 2;
            if !shared_memory_guid.is_zero() {
                pmd.create_shared_memory_ownership_edge(dump, shared_memory_guid, IMPORTANCE);
            } else {
                let guid = get_buffer_guid_for_tracing(digest, tracing_process_id, shm_id);
                pmd.create_shared_global_allocator_dump(guid);
                pmd.add_ownership_edge(dump, guid, IMPORTANCE);
            }
        }
        true
    }

    fn insert_release_fence_sync(&mut self) -> u64 {
        let gpu_control = Rc::clone(&self.gpu_control);
        self.helper
            .borrow_mut()
            .insert_fence_sync(|| gpu_control.borrow_mut().generate_fence_sync_release())
    }

    fn new_sync_token(&self, fence_sync: u64) -> SyncToken {
        let gpu_control = self.gpu_control.borrow();
        SyncToken::new(
            gpu_control.get_namespace_id(),
            gpu_control.get_command_buffer_id(),
            fence_sync,
        )
    }
}

/// Reads a `u32` from the bytes of a result. A short result is zero.
fn read_u32(bytes: Option<&[u8]>) -> u32 {
    match bytes.and_then(|bytes| <[u8; 4]>::try_from(bytes).ok()) {
        Some(bytes) => u32::from_ne_bytes(bytes),
        None => 0,
    }
}

/// `RelaxedAtomicWriteMemcpyImageRowsSkippingPadding(dst, src, row_bytes,
/// height, dst_stride, src_stride)`: copies the rows of an image, leaving the
/// padding between the rows untouched.
///
/// # Panics
///
/// Panics if the rows do not fit in `dst` or `src`, as the C++ subspan does.
pub fn relaxed_atomic_write_memcpy_image_rows_skipping_padding(
    dst: &mut [u8],
    src: &[u8],
    row_bytes: usize,
    height: usize,
    dst_stride: usize,
    src_stride: usize,
) {
    if row_bytes == dst_stride && row_bytes == src_stride {
        // The C++ copy takes spans of the same size.
        assert_eq!(dst.len(), src.len());
        let len = dst.len();
        dst[..len].copy_from_slice(&src[..len]);
    } else {
        // With padding between the rows, copy each row separately so the
        // padding is left untouched.
        for y in 0..height {
            let dst_start = y * dst_stride;
            let src_start = y * src_stride;
            let (Some(dst_row), Some(src_row)) = (
                dst.get_mut(dst_start..dst_start + row_bytes),
                src.get(src_start..src_start + row_bytes),
            ) else {
                panic!("the image rows do not fit in the buffers");
            };
            dst_row.copy_from_slice(src_row);
        }
    }
}
