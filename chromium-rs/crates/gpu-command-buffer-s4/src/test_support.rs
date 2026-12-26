// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A fake command buffer for the tests of this crate. It is the Rust form of
//! the `MockClientCommandBuffer` of `gpu/command_buffer/client/client_test_helper`,
//! which is not in this slice. It records the calls that the tests check, and
//! it fails the creation of transfer buffers of chosen sizes.

use std::cell::RefCell;
use std::rc::Rc;

use std::sync::atomic::AtomicI32;

use chromium_base::token::Token;
use gpu_command_buffer_s1::buffer::{Buffer, BufferBacking};
use gpu_command_buffer_s1::command_buffer::{CommandBuffer, State};
use gpu_command_buffer_s1::constants::error::ContextLostReason;
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use gpu_command_buffer_s1::context_result::ContextResult;
use gpu_command_buffer_s2::cmd_buffer_helper::CommandBufferHelper;

/// One call to `CreateTransferBuffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Created {
    pub size: u32,
    pub alignment: u32,
    pub option: TransferBufferAllocationOption,
}

/// The state that the tests read while the helper owns the fake.
#[derive(Default)]
pub struct Shared {
    /// The token that `SetGetBuffer` sets, the C++ `SetTokenForSetGetBuffer`.
    pub token_for_set_get: i32,
    /// The number of `Flush` calls.
    pub flushes: u32,
    /// The number of `OrderingBarrier` calls.
    pub ordering_barriers: u32,
    /// The token that the service has reached.
    pub token: i32,
    /// The get offset that the service has reached.
    pub get: i32,
    /// The put offset of the last flush.
    pub put: i32,
    /// The number of `SetGetBuffer` calls.
    pub set_get_buffer_count: u32,
    /// Every `CreateTransferBuffer` call, in order.
    pub created: Vec<Created>,
    /// The IDs of the transfer buffers that were destroyed, in order.
    pub destroyed: Vec<i32>,
    /// The sizes whose creation fails, with an ID of -1.
    pub fail_sizes: Vec<u32>,
    /// The buffers that exist, by ID.
    pub buffers: Vec<(i32, Rc<Buffer>)>,
}

/// `FakeCommandBufferServiceBase::kTransferBufferBaseId`.
pub const TRANSFER_BUFFER_BASE_ID: i32 = 0x123;
/// `FakeCommandBufferServiceBase::kMaxTransferBuffers`.
pub const MAX_TRANSFER_BUFFERS: i32 = 32;
/// The token that the mock starts at, so that every token check passes. The
/// C++ `MockClientCommandBuffer::token_`.
pub const MOCK_TOKEN: i32 = 10000;

impl Shared {
    /// `GetNextFreeTransferBufferId()`: the lowest ID that no buffer uses, or -1
    /// when they are all used.
    pub fn next_free_transfer_buffer_id(&self) -> i32 {
        (0..MAX_TRANSFER_BUFFERS)
            .map(|ndx| TRANSFER_BUFFER_BASE_ID + ndx)
            .find(|id| !self.buffers.iter().any(|(used, _)| used == id))
            .unwrap_or(-1)
    }
}

/// Memory that has a GUID, like the shared memory of the C++ mock. It is
/// zeroed, and the words are atomic, as in `gpu_command_buffer_s1::buffer`.
struct GuidBacking {
    guid: Token,
    size: u32,
    memory: Box<[AtomicI32]>,
}

impl GuidBacking {
    fn new(size: u32, guid: Token) -> Self {
        let words = size.div_ceil(4) as usize;
        Self {
            guid,
            size,
            memory: (0..words).map(|_| AtomicI32::new(0)).collect(),
        }
    }
}

impl BufferBacking for GuidBacking {
    fn get_guid(&self) -> Token {
        self.guid
    }

    fn get_memory(&self) -> &[AtomicI32] {
        &self.memory
    }

    fn get_size(&self) -> u32 {
        self.size
    }
}

/// The fake command buffer. It shares its state with the test.
pub struct FakeCommandBuffer(pub Rc<RefCell<Shared>>);

impl CommandBuffer for FakeCommandBuffer {
    fn get_last_state(&mut self) -> State {
        self.state()
    }

    fn flush(&mut self, put_offset: i32) {
        let mut shared = self.0.borrow_mut();
        shared.flushes += 1;
        shared.put = put_offset;
        shared.get = put_offset;
    }

    fn ordering_barrier(&mut self, put_offset: i32) {
        let mut shared = self.0.borrow_mut();
        shared.ordering_barriers += 1;
        shared.put = put_offset;
    }

    fn wait_for_token_in_range(&mut self, _start: i32, _end: i32) -> State {
        // The C++ mock only reports the state, and the token does not move.
        self.state()
    }

    fn wait_for_get_offset_in_range(
        &mut self,
        _set_get_buffer_count: u32,
        _start: i32,
        end: i32,
    ) -> State {
        self.0.borrow_mut().get = end;
        self.state()
    }

    fn set_get_buffer(&mut self, _transfer_buffer_id: i32) {
        let mut shared = self.0.borrow_mut();
        shared.set_get_buffer_count += 1;
        shared.get = 0;
        shared.put = 0;
        // The C++ `SetGetBufferHelper` sets the token to the mock's `token_`.
        shared.token = shared.token_for_set_get;
    }

    fn create_transfer_buffer(
        &mut self,
        size: u32,
        alignment: u32,
        option: TransferBufferAllocationOption,
    ) -> (Option<Rc<Buffer>>, i32) {
        let mut shared = self.0.borrow_mut();
        shared.created.push(Created {
            size,
            alignment,
            option,
        });
        if shared.fail_sizes.contains(&size) {
            return (None, -1);
        }
        let id = shared.next_free_transfer_buffer_id();
        if id < 0 {
            return (None, -1);
        }
        // The C++ mock makes shared memory, which has a GUID. Each buffer gets
        // its own, so that the tests can see that it is not the empty token.
        let backing = GuidBacking::new(
            size,
            Token {
                high: 1,
                low: id as u64,
            },
        );
        let buffer = Rc::new(Buffer::new(Box::new(backing)));
        shared.buffers.push((id, buffer.clone()));
        (Some(buffer), id)
    }

    fn destroy_transfer_buffer(&mut self, id: i32) {
        let mut shared = self.0.borrow_mut();
        shared.destroyed.push(id);
        shared.buffers.retain(|(buffer_id, _)| *buffer_id != id);
    }

    fn force_lost_context(&mut self, _reason: ContextLostReason) {}
}

impl FakeCommandBuffer {
    fn state(&self) -> State {
        let shared = self.0.borrow();
        State {
            get_offset: shared.get,
            token: shared.token,
            ..State::default()
        }
    }
}

/// A helper over a fresh fake, with a ring of `ring_size` bytes. The token that
/// `SetGetBuffer` sets is `token_for_set_get`.
pub fn helper_with_ring(
    ring_size: u32,
    token_for_set_get: i32,
) -> (Rc<RefCell<CommandBufferHelper>>, Rc<RefCell<Shared>>) {
    let shared = Rc::new(RefCell::new(Shared {
        token_for_set_get,
        ..Shared::default()
    }));
    let mut helper = CommandBufferHelper::new(Box::new(FakeCommandBuffer(shared.clone())));
    assert_eq!(helper.initialize(ring_size), ContextResult::Success);
    (Rc::new(RefCell::new(helper)), shared)
}
