// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/client/command_buffer_direct_locked.h` and `.cc`.
//!
//! `CommandBufferDirectLocked` is a `CommandBufferDirect` that waits to run the
//! decoder until the client needs the result. `Flush` only records the put
//! offset while the flush is locked, and the waits run the pending flush.
//!
//! Differences from the C++ code:
//!
//! - The C++ class inherits from `CommandBufferDirect`. Here it holds one, and
//!   `direct()` / `direct_mut()` reach the base class.
//! - The C++ `OrderingBarrier` calls the virtual `Flush`, so it runs this
//!   class's `Flush`. The Rust `ordering_barrier` below does the same.

use std::rc::Rc;

use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s1::command_buffer::{in_range, CommandBuffer, State};
use gpu_command_buffer_s1::constants::error::{ContextLostReason, Error};
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;

use crate::command_buffer_direct::CommandBufferDirect;

/// `gpu::CommandBufferDirectLocked`.
pub struct CommandBufferDirectLocked {
    /// The base class, `CommandBufferDirect`.
    direct: CommandBufferDirect,
    /// `fail_create_transfer_buffer_`: makes `create_transfer_buffer` fail.
    fail_create_transfer_buffer: bool,
    /// `flush_locked_`: while true, `flush` only records the put offset.
    flush_locked: bool,
    /// `client_put_offset_`: the last put offset that the client gave.
    client_put_offset: i32,
    /// `service_put_offset_`: the put offset that the service has.
    service_put_offset: i32,
    /// `flush_count_`: how many times `flush` was called.
    flush_count: i32,
}

impl CommandBufferDirectLocked {
    /// `CommandBufferDirectLocked()`.
    pub fn new() -> Self {
        Self {
            direct: CommandBufferDirect::new(),
            fail_create_transfer_buffer: false,
            flush_locked: false,
            client_put_offset: 0,
            service_put_offset: 0,
            flush_count: 0,
        }
    }

    /// The base class, `CommandBufferDirect`.
    pub fn direct(&self) -> &CommandBufferDirect {
        &self.direct
    }

    /// The base class, `CommandBufferDirect`, with mutable access.
    pub fn direct_mut(&mut self) -> &mut CommandBufferDirect {
        &mut self.direct
    }

    /// `LockFlush()`: `flush` only records the put offset from now on.
    pub fn lock_flush(&mut self) {
        self.flush_locked = true;
    }

    /// `UnlockFlush()`.
    pub fn unlock_flush(&mut self) {
        self.flush_locked = false;
    }

    /// `FlushCount()`.
    pub fn flush_count(&self) -> i32 {
        self.flush_count
    }

    /// `GetServicePutOffset()`.
    pub fn get_service_put_offset(&self) -> i32 {
        self.service_put_offset
    }

    /// `set_fail_create_transfer_buffer(fail)`.
    pub fn set_fail_create_transfer_buffer(&mut self, fail: bool) {
        self.fail_create_transfer_buffer = fail;
    }

    /// `DoFlush()`: runs the base class flush with the last put offset.
    fn do_flush(&mut self) {
        CommandBuffer::flush(&mut self.direct, self.client_put_offset);
        self.service_put_offset = self.client_put_offset;
    }
}

impl Default for CommandBufferDirectLocked {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandBuffer for CommandBufferDirectLocked {
    /// `GetLastState()`, which is not overridden in C++.
    fn get_last_state(&mut self) -> State {
        self.direct.get_last_state()
    }

    /// `Flush(put_offset)`.
    fn flush(&mut self, put_offset: i32) {
        self.flush_count += 1;
        self.client_put_offset = put_offset;
        if !self.flush_locked {
            self.do_flush();
        }
    }

    /// `OrderingBarrier(put_offset)`: calls this class's `flush`, as the C++
    /// virtual call does.
    fn ordering_barrier(&mut self, put_offset: i32) {
        self.flush(put_offset);
    }

    /// `WaitForTokenInRange(start, end)`.
    fn wait_for_token_in_range(&mut self, start: i32, end: i32) -> State {
        let state = self.get_last_state();
        if state.error != Error::NoError || in_range(start, end, state.token) {
            state
        } else {
            self.do_flush();
            CommandBuffer::wait_for_token_in_range(&mut self.direct, start, end)
        }
    }

    /// `WaitForGetOffsetInRange(set_get_buffer_count, start, end)`.
    fn wait_for_get_offset_in_range(
        &mut self,
        set_get_buffer_count: u32,
        start: i32,
        end: i32,
    ) -> State {
        let state = self.get_last_state();
        if state.error != Error::NoError
            || (in_range(start, end, state.get_offset)
                && set_get_buffer_count == state.set_get_buffer_count)
        {
            state
        } else {
            self.do_flush();
            CommandBuffer::wait_for_get_offset_in_range(
                &mut self.direct,
                set_get_buffer_count,
                start,
                end,
            )
        }
    }

    /// `SetGetBuffer(transfer_buffer_id)`, which is not overridden in C++.
    fn set_get_buffer(&mut self, transfer_buffer_id: i32) {
        self.direct.set_get_buffer(transfer_buffer_id);
    }

    /// `CreateTransferBuffer(size, id, alignment, option)`. With the failure
    /// flag set, the ID is -1 and there is no buffer.
    fn create_transfer_buffer(
        &mut self,
        size: u32,
        alignment: u32,
        option: TransferBufferAllocationOption,
    ) -> (Option<Rc<Buffer>>, i32) {
        if self.fail_create_transfer_buffer {
            (None, -1)
        } else {
            self.direct.create_transfer_buffer(size, alignment, option)
        }
    }

    /// `DestroyTransferBuffer(id)`, which is not overridden in C++.
    fn destroy_transfer_buffer(&mut self, id: i32) {
        self.direct.destroy_transfer_buffer(id);
    }

    /// `ForceLostContext(reason)`, which is not overridden in C++.
    fn force_lost_context(&mut self, reason: ContextLostReason) {
        self.direct.force_lost_context(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flush_is_deferred_while_locked() {
        let mut locked = CommandBufferDirectLocked::new();
        locked.lock_flush();
        locked.flush(8);
        assert_eq!(locked.flush_count(), 1);
        assert_eq!(locked.get_service_put_offset(), 0);
        assert_eq!(locked.flush_count(), 1);
    }

    #[test]
    fn failed_transfer_buffer_has_id_minus_one() {
        let mut locked = CommandBufferDirectLocked::new();
        locked.set_fail_create_transfer_buffer(true);
        let (buffer, id) =
            locked.create_transfer_buffer(64, 0, TransferBufferAllocationOption::ReturnNullOnOOM);
        assert!(buffer.is_none());
        assert_eq!(id, -1);
    }
}
