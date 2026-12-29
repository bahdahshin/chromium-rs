// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/command_buffer.h`.

use std::rc::Rc;

use crate::buffer::Buffer;
use crate::constants::error::{ContextLostReason, Error};
use crate::constants::TransferBufferAllocationOption;

/// `gpu::CommandBuffer`: the client side of a command buffer. The writer puts
/// commands in a buffer, and the reader on the service side takes them out.
pub trait CommandBuffer {
    /// `GetLastState()`: the last state, without waiting for the service.
    fn get_last_state(&mut self) -> State;

    /// `Flush(put_offset)`: lets the reader see the commands up to `put_offset`.
    /// The service processes them before later flushes on the same channel.
    fn flush(&mut self, put_offset: i32);

    /// `OrderingBarrier(put_offset)`: like `flush`, but the commands may be sent
    /// to the service later.
    fn ordering_barrier(&mut self, put_offset: i32);

    /// `WaitForTokenInRange(start, end)`: waits until the token is in the range,
    /// inclusive. It can return early if an error occurs.
    fn wait_for_token_in_range(&mut self, start: i32, end: i32) -> State;

    /// `WaitForGetOffsetInRange(set_get_buffer_count, start, end)`: waits until
    /// the get offset is in the range, after `SetGetBuffer` was called exactly
    /// `set_get_buffer_count` times. It can return early if an error occurs.
    fn wait_for_get_offset_in_range(
        &mut self,
        set_get_buffer_count: u32,
        start: i32,
        end: i32,
    ) -> State;

    /// `SetGetBuffer(transfer_buffer_id)`: sets the buffer that the commands are
    /// read from. It also resets the get and put offsets to 0, and increments
    /// `set_get_buffer_count`.
    fn set_get_buffer(&mut self, transfer_buffer_id: i32);

    /// `CreateTransferBuffer(size, &id, alignment, option)`: creates a transfer
    /// buffer. Returns the buffer and its ID. The ID is -1 on error, and the
    /// buffer is `None` if the allocation failed and `option` is
    /// `ReturnNullOnOOM`.
    fn create_transfer_buffer(
        &mut self,
        size: u32,
        alignment: u32,
        option: TransferBufferAllocationOption,
    ) -> (Option<Rc<Buffer>>, i32);

    /// `DestroyTransferBuffer(id)`. The ID must be positive. An ordering barrier
    /// must come after the last command that uses the buffer.
    fn destroy_transfer_buffer(&mut self, id: i32);

    /// `ForceLostContext(reason)`: loses this context, if it is not lost yet.
    fn force_lost_context(&mut self, reason: ContextLostReason);
}

/// `gpu::CommandBuffer::InRange`: true if `value` is between `start` and `end`,
/// inclusive. The range wraps if `start > end`. It is a function here, not a
/// trait method, because it does not depend on the command buffer.
pub fn in_range(start: i32, end: i32, value: i32) -> bool {
    if start <= end {
        start <= value && value <= end
    } else {
        start <= value || value <= end
    }
}

/// `gpu::CommandBuffer::State`: the state that the service reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// The offset, in entries, from which the reader is reading.
    pub get_offset: i32,
    /// The current token value. The writer uses it to defer changes to shared
    /// memory until the reader has reached a point in the command buffer. The
    /// reader updates it, for example in response to a `SetToken` command. The
    /// default is -1.
    pub token: i32,
    /// The fence sync release count. Incremented by `InsertFenceSync` commands.
    /// The client uses it to follow the progress of sync tokens.
    pub release_count: u64,
    /// The error status.
    pub error: Error,
    /// The details of why the context was lost.
    pub context_lost_reason: ContextLostReason,
    /// The generation of this state. It is incremented each time a new state is
    /// received from the command processor, so the state stays consistent even
    /// when messages arrive out of order.
    pub generation: u32,
    /// The number of times `SetGetBuffer` was called. It lets the client check
    /// whether `get_offset` belongs to the last buffer that it set.
    pub set_get_buffer_count: u32,
}

impl Default for State {
    /// `State::State()`.
    fn default() -> Self {
        Self {
            get_offset: 0,
            token: -1,
            release_count: 0,
            error: Error::NoError,
            context_lost_reason: ContextLostReason::Unknown,
            generation: 0,
            set_get_buffer_count: 0,
        }
    }
}

/// `gpu::CommandBuffer::ConsoleMessage`: a message from the service, for the
/// console. The text is what the service sent, which may not be UTF-8.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsoleMessage {
    /// A user supplied ID.
    pub id: i32,
    /// The message.
    pub message: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_range_wraps_when_start_is_after_end() {
        assert!(in_range(1, 3, 3));
        assert!(!in_range(1, 3, 4));
        assert!(in_range(5, 2, 9));
        assert!(in_range(5, 2, 1));
        assert!(!in_range(5, 2, 3));
    }

    #[test]
    fn default_state_has_token_minus_one() {
        let state = State::default();
        assert_eq!(state.token, -1);
        assert_eq!(state.error, Error::NoError);
        assert_eq!(state.context_lost_reason, ContextLostReason::Unknown);
        assert_eq!(state.get_offset, 0);
    }
}
