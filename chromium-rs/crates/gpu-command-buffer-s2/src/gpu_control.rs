// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/gpu_control.h`: the interface between the GPU
//! client and the implementation of the command buffer, in process or out of
//! process.
//!
//! The header has only pure virtual methods, so it is a trait. The
//! `ui/gfx/overlay_transform.h` include is not used by any method, so it is not
//! ported.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpu_command_buffer_client_s1::sync_token::{CommandBufferId, SyncToken};
use gpu_command_buffer_s1::constants::CommandBufferNamespace;
use gpu_command_buffer_s3::capabilities::{Capabilities, GLCapabilities};
use ui_gfx_s2::gpu_fence::GpuFence;

use gpu_command_buffer_s1::gpu_control_client::GpuControlClient;

/// `ClientBuffer`: an opaque handle to a client buffer. The C header declares
/// it as a pointer to an incomplete struct. Zero is the null handle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClientBuffer(pub usize);

/// `ClientGpuFence`: an opaque handle to a GPU fence of the client. Zero is the
/// null handle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClientGpuFence(pub usize);

/// `gpu::GpuControl`.
pub trait GpuControl {
    /// `SetGpuControlClient(client)`. `None` removes the client.
    fn set_gpu_control_client(&mut self, gpu_control_client: Option<Rc<dyn GpuControlClient>>);

    /// `GetCapabilities()`.
    fn get_capabilities(&self) -> &Capabilities;

    /// `GetGLCapabilities()`.
    fn get_gl_capabilities(&self) -> &GLCapabilities;

    /// `SignalQuery(query, callback)`: runs `callback` when the query created by
    /// `glCreateQueryEXT()` has passed the `glEndQueryEXT()` point.
    fn signal_query(&mut self, query: u32, callback: Box<dyn FnOnce()>);

    /// `CancelAllQueries()`: cancels the queries that have not been signaled.
    fn cancel_all_queries(&mut self);

    /// `CreateGpuFence(gpu_fence_id, source)`.
    fn create_gpu_fence(&mut self, gpu_fence_id: u32, source: ClientGpuFence);

    /// `GetGpuFence(gpu_fence_id, callback)`. The callback gets the fence, or
    /// None when there is none.
    fn get_gpu_fence(
        &mut self,
        gpu_fence_id: u32,
        callback: Box<dyn FnOnce(Option<Box<GpuFence>>)>,
    );

    /// `SetLock(lock)`: the lock is held on every callback from the GPU
    /// implementation. It must be held on every call into the implementation
    /// when it is used from several threads. Not all implementations support it.
    fn set_lock(&mut self, lock: Option<Arc<Mutex<()>>>);

    /// `EnsureWorkVisible()`: when this returns, the previously flushed work is
    /// visible to the service. It is a no-op for in-process command buffers.
    fn ensure_work_visible(&mut self);

    /// `GetNamespaceID()`. The namespace and the command buffer ID name a
    /// command buffer for the whole server process.
    fn get_namespace_id(&self) -> CommandBufferNamespace;

    /// `GetCommandBufferID()`.
    fn get_command_buffer_id(&self) -> CommandBufferId;

    /// `FlushPendingWork()`: flushes the ordering barriers of all contexts.
    fn flush_pending_work(&mut self);

    /// `GenerateFenceSyncRelease()`: a release count for a fence sync. The
    /// service releases it when it executes the fence sync.
    fn generate_fence_sync_release(&mut self) -> u64;

    /// `IsFenceSyncReleased(release)`: true once the service has executed the
    /// fence sync.
    fn is_fence_sync_released(&mut self, release: u64) -> bool;

    /// `SignalSyncToken(sync_token, callback)`: runs `callback` when the sync
    /// token is signaled.
    fn signal_sync_token(&mut self, sync_token: &SyncToken, callback: Box<dyn FnOnce()>);

    /// `WaitSyncToken(sync_token)`: lets the next flush carry the sync token as a
    /// dependency. Android WebView may block here instead.
    fn wait_sync_token(&mut self, sync_token: &SyncToken);

    /// `CanWaitUnverifiedSyncToken(sync_token)`: true when the sync token may be
    /// waited on without having been verified as flushed.
    fn can_wait_unverified_sync_token(&mut self, sync_token: &SyncToken) -> bool;
}
