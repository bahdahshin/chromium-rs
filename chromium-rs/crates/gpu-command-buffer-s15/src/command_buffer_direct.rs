// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/command_buffer_direct.h` and `.cc`.
//!
//! `CommandBufferDirect` runs a command buffer in the same thread as its
//! client: `flush` runs the decoder at once.
//!
//! Differences from the C++ code:
//!
//! - The C++ service takes the `CommandBufferDirect` itself as its client, and
//!   the decoder holds a raw pointer to the handler. Here the service owns a
//!   small client, [`DirectServiceClient`], which does what the C++ methods do
//!   (nothing but continue). The handler is an `Rc<RefCell<dyn AsyncAPIInterface>>`
//!   that the caller shares. A handler that calls `flush` again while it runs
//!   panics, since the handler is still borrowed.
//! - The transfer buffer manager is created by the constructor with no memory
//!   tracker, as the C++ `service_(this, nullptr)` does.
//! - `NOTIMPLEMENTED()` in C++ prints a message once. Here those methods do
//!   nothing.
//! - `CreateTransferBuffer` ignores its allocation option, as the C++ does.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_services_s2::gpu::command_buffer::service::decoder_client::DecoderClient;
use chrome_services_s2::gpu::ipc::common::gpu_disk_cache_type::GpuDiskCacheType;
use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s1::command_buffer::{in_range, CommandBuffer, State};
use gpu_command_buffer_s1::constants::error::{ContextLostReason, Error};
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use gpu_command_buffer_s3::async_api_interface::AsyncAPIInterface;
use gpu_command_buffer_s9::gpu::command_buffer::service::command_buffer_service::{
    CommandBatchProcessedResult, CommandBufferService, CommandBufferServiceBase,
    CommandBufferServiceClient,
};

use crate::transfer_buffer_manager::TransferBufferManager;

/// The client of the service in a `CommandBufferDirect`. The C++ client is the
/// `CommandBufferDirect` itself, and its two methods only continue, and do
/// nothing.
struct DirectServiceClient;

impl CommandBufferServiceClient for DirectServiceClient {
    /// `CommandBufferDirect::OnCommandBatchProcessed()`.
    fn on_command_batch_processed(&mut self) -> CommandBatchProcessedResult {
        CommandBatchProcessedResult::ContinueExecution
    }

    /// `CommandBufferDirect::OnParseError()`.
    fn on_parse_error(&mut self) {}
}

/// `gpu::CommandBufferDirect`.
pub struct CommandBufferDirect {
    service: CommandBufferService,
    /// `handler_`: the decoder. It is `None` until `set_handler` is called.
    handler: Option<Rc<RefCell<dyn AsyncAPIInterface>>>,
}

impl CommandBufferDirect {
    /// `CommandBufferDirect()`.
    pub fn new() -> Self {
        Self {
            service: CommandBufferService::new(
                Box::new(DirectServiceClient),
                Box::new(TransferBufferManager::new(None)),
            ),
            handler: None,
        }
    }

    /// `set_handler(handler)`.
    pub fn set_handler(&mut self, handler: Option<Rc<RefCell<dyn AsyncAPIInterface>>>) {
        self.handler = handler;
    }

    /// `service()`: the command buffer service of this object.
    pub fn service(&self) -> &CommandBufferService {
        &self.service
    }

    /// `service()` with mutable access, for the code that drives the service.
    pub fn service_mut(&mut self) -> &mut CommandBufferService {
        &mut self.service
    }

    /// `CreateTransferBufferWithId(size, id)`.
    pub fn create_transfer_buffer_with_id(&mut self, size: u32, id: i32) -> Option<Rc<Buffer>> {
        self.service.create_transfer_buffer_with_id(size, id, 0)
    }

    /// `SetGetOffsetForTest(get_offset)`.
    pub fn set_get_offset_for_test(&mut self, get_offset: i32) {
        self.service.set_get_offset_for_test(get_offset);
    }

    /// `OnCommandBatchProcessed()`: the client of the service, as seen by the
    /// `CommandBufferDirect`. It always continues.
    pub fn on_command_batch_processed(&self) -> CommandBatchProcessedResult {
        CommandBatchProcessedResult::ContinueExecution
    }

    /// `OnParseError()`. The client does nothing.
    pub fn on_parse_error(&self) {}
}

impl Default for CommandBufferDirect {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandBuffer for CommandBufferDirect {
    /// `GetLastState()`.
    fn get_last_state(&mut self) -> State {
        self.service.update_state();
        self.service.get_state()
    }

    /// `Flush(put_offset)`. The decoder runs the commands at once, unless the
    /// state is already an error.
    fn flush(&mut self, put_offset: i32) {
        debug_assert!(self.handler.is_some(), "Flush needs a handler");
        if self.get_last_state().error != Error::NoError {
            return;
        }
        let Some(handler) = self.handler.clone() else {
            return;
        };
        let mut handler = handler.borrow_mut();
        self.service.flush(put_offset, &mut *handler);
    }

    /// `OrderingBarrier(put_offset)`: the same as `flush` here.
    fn ordering_barrier(&mut self, put_offset: i32) {
        self.flush(put_offset);
    }

    /// `WaitForTokenInRange(start, end)`. The commands run at once, so the state
    /// is the last one.
    fn wait_for_token_in_range(&mut self, start: i32, end: i32) -> State {
        let state = self.get_last_state();
        debug_assert!(state.error != Error::NoError || in_range(start, end, state.token));
        state
    }

    /// `WaitForGetOffsetInRange(set_get_buffer_count, start, end)`.
    fn wait_for_get_offset_in_range(
        &mut self,
        set_get_buffer_count: u32,
        start: i32,
        end: i32,
    ) -> State {
        let state = self.get_last_state();
        debug_assert!(
            state.error != Error::NoError
                || (in_range(start, end, state.get_offset)
                    && set_get_buffer_count == state.set_get_buffer_count)
        );
        state
    }

    /// `SetGetBuffer(transfer_buffer_id)`.
    fn set_get_buffer(&mut self, transfer_buffer_id: i32) {
        self.service.set_get_buffer(transfer_buffer_id);
    }

    /// `CreateTransferBuffer(size, id, alignment, option)`. The option is not
    /// used, as in the C++ code.
    fn create_transfer_buffer(
        &mut self,
        size: u32,
        alignment: u32,
        _option: TransferBufferAllocationOption,
    ) -> (Option<Rc<Buffer>>, i32) {
        self.service.create_transfer_buffer(size, alignment)
    }

    /// `DestroyTransferBuffer(id)`.
    fn destroy_transfer_buffer(&mut self, id: i32) {
        self.service.destroy_transfer_buffer(id);
    }

    /// `ForceLostContext(reason)`.
    fn force_lost_context(&mut self, reason: ContextLostReason) {
        self.service.set_context_lost_reason(reason);
        self.service.set_parse_error(Error::LostContext);
    }
}

impl DecoderClient for CommandBufferDirect {
    /// `OnConsoleMessage(id, message)`: the message is dropped.
    fn on_console_message(&self, _id: i32, _message: &[u8]) {}

    /// `CacheBlob(type, key, blob)`: the blob is dropped.
    fn cache_blob(&self, _cache_type: GpuDiskCacheType, _key: &[u8], _blob: &[u8]) {}

    /// `OnFenceSyncRelease(release)`: `NOTIMPLEMENTED()` in C++, so nothing
    /// happens here.
    fn on_fence_sync_release(&self, _release: u64) {}

    /// `OnDescheduleUntilFinished()`.
    fn on_deschedule_until_finished(&self) {
        self.service.set_scheduled(false);
    }

    /// `OnRescheduleAfterFinished()`.
    fn on_reschedule_after_finished(&self) {
        self.service.set_scheduled(true);
    }

    /// `ScheduleGrContextCleanup()`: an empty function in C++.
    fn schedule_gr_context_cleanup(&self) {}

    /// `HandleReturnData(data)`: `NOTIMPLEMENTED()` in C++, so nothing happens.
    fn handle_return_data(&self, _data: &[u8]) {}
}
