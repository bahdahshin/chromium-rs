// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/ring_buffer.h` and `.cc`: a piece of a transfer
//! buffer that is used as a ring. Memory is allocated with [`RingBuffer::alloc`]
//! and freed pending a token with [`RingBuffer::free_pending_token`]. A block
//! that is freed out of order leaves a hole, which counts as used.
//!
//! The C++ hands out pointers into the buffer. Here an allocation is a
//! [`Span`]: an absolute byte offset in the buffer and a size. Freeing takes
//! the offset of the span, which is what `GetOffset(pointer)` gives in C++.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use gpu_command_buffer_s1::buffer::Buffer;

use gpu_command_buffer_s2::cmd_buffer_helper::CommandBufferHelper;

/// `RingBuffer::Offset`: a byte offset in the buffer.
pub type Offset = u32;

/// A block of the buffer: the `base::span<uint8_t>` of the C++ API. `offset` is
/// the absolute byte offset in the buffer, including the base offset of the
/// ring, and `size` is the number of bytes the caller asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// The absolute byte offset of the first byte of the block.
    pub offset: Offset,
    /// The number of bytes of the block.
    pub size: u32,
}

impl Span {
    /// `empty()`: true when the block has no bytes.
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    InUse,
    Padding,
    FreePendingToken,
}

/// Book-keeping for a block of memory, relative to the base offset.
#[derive(Clone, Copy, Debug)]
struct Block {
    offset: Offset,
    size: u32,
    /// Token to wait for.
    token: u32,
    state: State,
}

/// `gpu::RingBuffer`.
pub struct RingBuffer {
    helper: Rc<RefCell<CommandBufferHelper>>,
    /// Used blocks are added to the back, and freed from the front.
    blocks: VecDeque<Block>,
    /// The buffer that this ring buffer's data backing is based on. It keeps
    /// the memory alive, as the C++ `scoped_refptr` does.
    buffer: Rc<Buffer>,
    /// The base offset of the ring buffer.
    base_offset: Offset,
    /// The size of the ring buffer.
    size: Offset,
    /// Offset of the first free byte.
    free_offset: Offset,
    /// Offset of the first used byte. The range between `in_use_offset` and
    /// `free_offset` is in use.
    in_use_offset: Offset,
    /// Alignment for allocations. It must not be zero.
    alignment: u32,
    /// Number of blocks in `blocks` that are in the `InUse` state.
    num_used_blocks: u32,
}

impl RingBuffer {
    /// `RingBuffer(buffer, alignment, base_offset, helper)`. The size of the
    /// ring is the size of the buffer after the base offset, and wraps as the
    /// C++ `uint32_t` subtraction does when the base offset is larger.
    pub fn new(
        buffer: Rc<Buffer>,
        alignment: u32,
        base_offset: Offset,
        helper: Rc<RefCell<CommandBufferHelper>>,
    ) -> Self {
        debug_assert!(alignment != 0, "the alignment must not be zero");
        let size = buffer.size().wrapping_sub(base_offset);
        Self {
            helper,
            blocks: VecDeque::new(),
            buffer,
            base_offset,
            size,
            free_offset: 0,
            in_use_offset: 0,
            alignment,
            num_used_blocks: 0,
        }
    }

    /// The buffer that the ring is in.
    pub fn buffer(&self) -> &Rc<Buffer> {
        &self.buffer
    }

    /// `GetLargestFreeOrPendingSize()`. If the size is not a multiple of the
    /// alignment, the size is rounded down, since an allocation of the full size
    /// would round up past the end.
    pub fn get_largest_free_or_pending_size(&self) -> u32 {
        self.size - self.size % self.alignment
    }

    /// `GetUsedSize()`: the total size minus the usable size.
    pub fn get_used_size(&mut self) -> u32 {
        self.size - self.get_largest_free_size_no_waiting()
    }

    /// `NumUsedBlocks()`.
    pub fn num_used_blocks(&self) -> u32 {
        self.num_used_blocks
    }

    /// `RoundToAlignment(size)`. The addition wraps, as the C++ does.
    pub fn round_to_alignment(&self, size: u32) -> u32 {
        size.wrapping_add(self.alignment - 1) & !(self.alignment - 1)
    }

    /// `Alloc(size)`: allocates a block of `size` bytes. If the buffer has no
    /// free memory, it waits for the memory that was freed pending a token. The
    /// safest pattern is to have only one allocation in use, since allocating
    /// while `num_used_blocks() > 0` can deadlock when the buffer is full.
    ///
    /// # Panics
    ///
    /// Panics in debug builds when `size` is larger than the ring, or larger
    /// than the ring after rounding to the alignment.
    pub fn alloc(&mut self, size: u32) -> Span {
        debug_assert!(
            size <= self.size,
            "attempt to allocate more than maximum memory"
        );
        // Like malloc, an allocation of 0 allocates at least 1 byte, so that
        // each allocation has a different offset.
        let aligned_size = self.round_to_alignment(size.max(1));
        debug_assert!(
            aligned_size <= self.size,
            "attempt to allocate more than maximum memory after rounding"
        );

        // Wait until there is enough room.
        while aligned_size > self.get_largest_free_size_no_waiting_internal() {
            self.free_oldest_block();
        }

        if aligned_size.wrapping_add(self.free_offset) > self.size {
            // Add padding to fill the space before wrapping around.
            self.blocks.push_back(Block {
                offset: self.free_offset,
                size: self.size - self.free_offset,
                token: 0,
                state: State::Padding,
            });
            self.free_offset = 0;
        }

        let offset = self.free_offset;
        self.blocks.push_back(Block {
            offset,
            size: aligned_size,
            token: 0,
            state: State::InUse,
        });
        self.num_used_blocks += 1;

        self.free_offset = self.free_offset.wrapping_add(aligned_size);
        if self.free_offset == self.size {
            self.free_offset = 0;
        }
        Span {
            offset: offset.wrapping_add(self.base_offset),
            size,
        }
    }

    /// `FreePendingToken(pointer, token)`: frees the block at `offset` (the
    /// absolute offset of the block, as [`Span::offset`]). The memory is not
    /// reused until `token` has passed.
    pub fn free_pending_token(&mut self, offset: Offset, token: u32) {
        let offset = offset.wrapping_sub(self.base_offset);
        debug_assert!(!self.blocks.is_empty(), "no allocations to free");
        for block in self.blocks.iter_mut().rev() {
            if block.offset == offset {
                debug_assert!(
                    block.state == State::InUse,
                    "block that corresponds to offset already freed"
                );
                block.token = token;
                block.state = State::FreePendingToken;
                self.num_used_blocks -= 1;
                return;
            }
        }
        debug_assert!(false, "attempt to free non-existant block");
    }

    /// `DiscardBlock(pointer)`: discards the block at `offset`, with no token.
    /// The space is free at once, and padding that is now at either end is
    /// removed.
    pub fn discard_block(&mut self, offset: Offset) {
        let offset = offset.wrapping_sub(self.base_offset);
        debug_assert!(!self.blocks.is_empty(), "no allocations to discard");
        for index in (0..self.blocks.len()).rev() {
            if self.blocks[index].offset != offset {
                continue;
            }
            debug_assert!(
                self.blocks[index].state != State::Padding,
                "block that corresponds to offset already discarded"
            );
            if self.blocks[index].state == State::InUse {
                self.num_used_blocks -= 1;
            }
            self.blocks[index].state = State::Padding;

            // Remove the block if it was at the back, with any extra padding.
            while let Some(back) = self.blocks.back() {
                if back.state != State::Padding {
                    break;
                }
                self.free_offset = back.offset;
                self.blocks.pop_back();
            }

            // Remove blocks at the front, with any extra padding.
            while let Some(front) = self.blocks.front() {
                if front.state != State::Padding {
                    break;
                }
                self.blocks.pop_front();
                match self.blocks.front() {
                    None => break,
                    Some(next) => self.in_use_offset = next.offset,
                }
            }

            // With no blocks left, the ring is reset.
            if self.blocks.is_empty() {
                self.in_use_offset = 0;
                self.free_offset = 0;
            }
            return;
        }
        debug_assert!(false, "attempt to discard non-existant block");
    }

    /// `GetLargestFreeSizeNoWaiting()`: the size of the largest free block that
    /// is available without waiting.
    pub fn get_largest_free_size_no_waiting(&mut self) -> u32 {
        let size = self.get_largest_free_size_no_waiting_internal();
        debug_assert_eq!(size, self.round_to_alignment(size));
        size
    }

    /// `GetTotalFreeSizeNoWaiting()`: the total size of all the free blocks that
    /// are available without waiting.
    pub fn get_total_free_size_no_waiting(&mut self) -> u32 {
        let largest_free_size = self.get_largest_free_size_no_waiting_internal();
        if self.free_offset > self.in_use_offset {
            // Free from free_offset to size, and from 0 to in_use_offset.
            self.size - self.free_offset + self.in_use_offset
        } else {
            largest_free_size
        }
    }

    /// `ShrinkLastBlock(new_size)`: shrinks the last block, which must be in
    /// use. The new size is at least one alignment unit.
    pub fn shrink_last_block(&mut self, new_size: u32) {
        let alignment = self.alignment;
        let Some(block) = self.blocks.back_mut() else {
            return;
        };
        debug_assert!(new_size < block.size);
        debug_assert!(block.state == State::InUse);
        // Can't shrink to size 0, see the comments in `alloc`.
        let new_size = new_size.max(1);
        let new_size = new_size.wrapping_add(alignment - 1) & !(alignment - 1);
        if new_size == block.size {
            return;
        }
        let block_offset = block.offset;
        block.size = new_size;
        self.free_offset = block_offset.wrapping_add(new_size);
    }

    /// `FreeOldestBlock()`: frees the block at the front, waiting for its token
    /// first if it is pending.
    fn free_oldest_block(&mut self) {
        debug_assert!(!self.blocks.is_empty(), "no free blocks");
        let block = self.blocks.front().copied();
        let Some(block) = block else {
            return;
        };
        debug_assert!(
            block.state != State::InUse,
            "attempt to allocate more than maximum memory"
        );
        if block.state == State::FreePendingToken {
            self.helper.borrow_mut().wait_for_token(block.token as i32);
        }
        self.in_use_offset = self.in_use_offset.wrapping_add(block.size);
        if self.in_use_offset == self.size {
            self.in_use_offset = 0;
        }
        // If they match, the entire buffer is free.
        if self.in_use_offset == self.free_offset {
            self.in_use_offset = 0;
            self.free_offset = 0;
        }
        self.blocks.pop_front();
    }

    /// `GetLargestFreeSizeNoWaitingInternal()`.
    fn get_largest_free_size_no_waiting_internal(&mut self) -> u32 {
        while let Some(block) = self.blocks.front().copied() {
            let passed = self
                .helper
                .borrow_mut()
                .has_token_passed(block.token as i32);
            if !passed || block.state == State::InUse {
                break;
            }
            self.free_oldest_block();
        }

        if self.free_offset == self.in_use_offset {
            if self.blocks.is_empty() {
                // The entire buffer is free.
                debug_assert_eq!(self.free_offset, 0);
                self.size
            } else {
                // The entire buffer is in use.
                0
            }
        } else if self.free_offset > self.in_use_offset {
            // Free from free_offset to size, and from 0 to in_use_offset.
            (self.size - self.free_offset).max(self.in_use_offset)
        } else {
            // Free from free_offset to in_use_offset.
            self.in_use_offset - self.free_offset
        }
    }
}

impl Drop for RingBuffer {
    /// `~RingBuffer()`: no block may be in use.
    fn drop(&mut self) {
        // A test that fails while blocks are in use must not abort on this check,
        // so the check is skipped while the thread is panicking.
        if std::thread::panicking() {
            return;
        }
        debug_assert_eq!(self.num_used_blocks, 0);
        debug_assert!(self.blocks.iter().all(|block| block.state != State::InUse));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::helper_with_ring;

    const RING_SIZE: u32 = 1024;
    const ALIGNMENT: u32 = 4;

    /// A ring over the helper's own buffer, with the service at `token`. The
    /// tests never write to the memory, so sharing it with the helper is
    /// harmless.
    fn ring_with_token(token: i32) -> (RingBuffer, Rc<RefCell<CommandBufferHelper>>) {
        let (helper, shared) = helper_with_ring(RING_SIZE, token);
        let buffer = shared
            .borrow()
            .buffers
            .first()
            .map(|(_, buffer)| buffer.clone())
            .expect("the helper ring buffer");
        let ring = RingBuffer::new(buffer, ALIGNMENT, 0, helper.clone());
        (ring, helper)
    }

    /// A ring whose service has passed every token that the tests insert.
    fn ring() -> (RingBuffer, Rc<RefCell<CommandBufferHelper>>) {
        ring_with_token(10000)
    }

    #[test]
    fn new_ring_is_all_free() {
        let (mut ring, _helper) = ring();
        assert_eq!(ring.num_used_blocks(), 0);
        assert_eq!(ring.get_used_size(), 0);
        assert_eq!(ring.get_largest_free_size_no_waiting(), RING_SIZE);
        assert_eq!(ring.get_total_free_size_no_waiting(), RING_SIZE);
        assert_eq!(ring.get_largest_free_or_pending_size(), RING_SIZE);
    }

    #[test]
    fn alloc_rounds_each_block_to_the_alignment() {
        let (mut ring, _helper) = ring();
        let first = ring.alloc(10);
        assert_eq!(
            first,
            Span {
                offset: 0,
                size: 10
            }
        );
        let second = ring.alloc(4);
        // The first block takes 12 bytes, since 10 rounds up to 12.
        assert_eq!(
            second,
            Span {
                offset: 12,
                size: 4
            }
        );
        assert_eq!(ring.num_used_blocks(), 2);
        assert_eq!(ring.get_largest_free_size_no_waiting(), RING_SIZE - 16);
        ring.discard_block(first.offset);
        ring.discard_block(second.offset);
        assert_eq!(ring.num_used_blocks(), 0);
    }

    #[test]
    fn freed_block_with_a_passed_token_is_reusable() {
        let (mut ring, helper) = ring();
        let span = ring.alloc(100);
        let token = helper.borrow_mut().insert_token() as u32;
        ring.free_pending_token(span.offset, token);
        assert_eq!(ring.num_used_blocks(), 0);
        assert_eq!(ring.get_largest_free_size_no_waiting(), RING_SIZE);
        assert_eq!(ring.get_total_free_size_no_waiting(), RING_SIZE);
    }

    #[test]
    fn block_with_a_pending_token_is_not_free_yet() {
        // The service is at token 0, so a token that is inserted now is pending.
        let (mut ring, helper) = ring_with_token(0);
        let span = ring.alloc(100);
        let token = helper.borrow_mut().insert_token() as u32;
        ring.free_pending_token(span.offset, token);
        assert_eq!(ring.num_used_blocks(), 0);
        // The free offset has moved past the block, but the block is still
        // waiting for its token, so the free size is the rest of the buffer.
        assert_eq!(ring.get_largest_free_size_no_waiting(), RING_SIZE - 100);
        // The pending size counts the whole buffer, with the rounding.
        assert_eq!(ring.get_largest_free_or_pending_size(), RING_SIZE);
    }

    #[test]
    fn discard_frees_the_block_at_once() {
        let (mut ring, _helper) = ring();
        let span = ring.alloc(64);
        assert_eq!(ring.num_used_blocks(), 1);
        ring.discard_block(span.offset);
        assert_eq!(ring.num_used_blocks(), 0);
        assert_eq!(ring.get_largest_free_size_no_waiting(), RING_SIZE);
    }

    #[test]
    fn empty_ring_restarts_at_the_beginning() {
        let (mut ring, helper) = ring();
        let big = ring.alloc(1000);
        let token = helper.borrow_mut().insert_token() as u32;
        ring.free_pending_token(big.offset, token);
        // Everything is free again, so the next block starts at the beginning
        // of the buffer, not after the old block.
        let next = ring.alloc(600);
        assert_eq!(next.offset, 0);
        ring.discard_block(next.offset);
    }

    #[test]
    fn round_to_alignment_rounds_up() {
        let (ring, _helper) = ring();
        assert_eq!(ring.round_to_alignment(0), 0);
        assert_eq!(ring.round_to_alignment(1), 4);
        assert_eq!(ring.round_to_alignment(4), 4);
        assert_eq!(ring.round_to_alignment(5), 8);
    }
}
