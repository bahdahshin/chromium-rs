// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fake command buffer of the client tests, in the place of
//! `gpu/command_buffer/client/client_test_helper.h`, which no crate has.
//!
//! The fake makes transfer buffers. When its context is lost it fails to make
//! them, as `MockClientCommandBufferImpl` does in the C++ tests. The other
//! calls do nothing.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpu_command_buffer_s1::buffer::{make_memory_buffer, Buffer};
use gpu_command_buffer_s1::command_buffer::{CommandBuffer, State};
use gpu_command_buffer_s1::constants::error::ContextLostReason;
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use gpu_command_buffer_s1::context_result::ContextResult;
use gpu_command_buffer_s2::cmd_buffer_helper::CommandBufferHelper;

/// The fake command buffer. `context_lost` is shared with the test, which can
/// make the context lose.
pub struct FakeCommandBuffer {
    pub context_lost: Rc<Cell<bool>>,
    next_id: i32,
}

impl CommandBuffer for FakeCommandBuffer {
    fn get_last_state(&mut self) -> State {
        State::default()
    }

    fn flush(&mut self, _put_offset: i32) {}

    fn ordering_barrier(&mut self, _put_offset: i32) {}

    fn wait_for_token_in_range(&mut self, _start: i32, _end: i32) -> State {
        State::default()
    }

    fn wait_for_get_offset_in_range(
        &mut self,
        _set_get_buffer_count: u32,
        _start: i32,
        _end: i32,
    ) -> State {
        State::default()
    }

    fn set_get_buffer(&mut self, _transfer_buffer_id: i32) {}

    fn create_transfer_buffer(
        &mut self,
        size: u32,
        alignment: u32,
        _option: TransferBufferAllocationOption,
    ) -> (Option<Rc<Buffer>>, i32) {
        if self.context_lost.get() {
            return (None, -1);
        }
        self.next_id += 1;
        (Some(make_memory_buffer(size, alignment)), self.next_id)
    }

    fn destroy_transfer_buffer(&mut self, _id: i32) {}

    fn force_lost_context(&mut self, _reason: ContextLostReason) {}
}

/// A helper on the fake command buffer, initialized with a ring buffer of
/// `ring_buffer_size` bytes. Returns the flag that loses the context, and the
/// helper.
pub fn setup(ring_buffer_size: u32) -> (Rc<Cell<bool>>, Rc<RefCell<CommandBufferHelper>>) {
    let context_lost = Rc::new(Cell::new(false));
    let mut helper = CommandBufferHelper::new(Box::new(FakeCommandBuffer {
        context_lost: context_lost.clone(),
        next_id: 0,
    }));
    assert_eq!(helper.initialize(ring_buffer_size), ContextResult::Success);
    (context_lost, Rc::new(RefCell::new(helper)))
}
