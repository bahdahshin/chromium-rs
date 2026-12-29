// Copyright 2011 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/fenced_allocator.h` and `.cc`: the allocator of
//! a fixed block of memory, which can free memory pending a token.
//!
//! The C++ allocator keeps a pointer to the command buffer helper, and its
//! methods that may wait for a token take the helper as a parameter here.
//! Offsets are byte offsets into the block, as in the C++. The C++ wrapper that
//! turns offsets into pointers is [`FencedAllocatorWrapper`], which returns
//! offsets, since Rust has no pointer into the memory.

use crate::cmd_buffer_helper::CommandBufferHelper;

/// `FencedAllocator::Offset`.
pub type Offset = u32;

/// `FencedAllocator::kInvalidOffset`: returned by [`FencedAllocator::alloc`]
/// when it fails.
pub const INVALID_OFFSET: Offset = 0xffff_ffff;

/// `FencedAllocator::kAllocAlignment`: the alignment of allocations. It is a
/// power of two.
pub const ALLOC_ALIGNMENT: u32 = 16;

/// `FencedAllocator::State`: the status of a block of memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// `IN_USE`.
    InUse,
    /// `FREE`.
    Free,
    /// `FREE_PENDING_TOKEN`: free once the token has passed.
    FreePendingToken,
}

/// Book-keeping for a block of memory.
#[derive(Clone, Copy, Debug)]
struct Block {
    state: State,
    offset: Offset,
    size: u32,
    /// The token to wait for in the `FreePendingToken` case.
    token: i32,
}

/// `FencedAllocator::kUnusedToken`.
const UNUSED_TOKEN: i32 = 0;

/// Rounds `size` down to a multiple of [`ALLOC_ALIGNMENT`].
fn round_down(size: u32) -> u32 {
    size & !(ALLOC_ALIGNMENT - 1)
}

/// Rounds `size` up to a multiple of [`ALLOC_ALIGNMENT`]. `None` when the
/// result does not fit in 32 bits.
fn round_up(size: u32) -> Option<u32> {
    size.checked_add(ALLOC_ALIGNMENT - 1)
        .map(|rounded| rounded & !(ALLOC_ALIGNMENT - 1))
}

/// `FencedAllocator`: manages allocations within a fixed block of memory. The
/// book-keeping is kept outside the memory. Memory freed "pending a token" is
/// not reused until the command buffer has processed the token.
///
/// It is not thread safe, but it is thread compatible.
pub struct FencedAllocator {
    blocks: Vec<Block>,
    bytes_in_use: u32,
}

impl FencedAllocator {
    /// `FencedAllocator(size, helper)`. Only the size of the block is given,
    /// not its address: everything is an offset into the block.
    pub fn new(size: u32) -> Self {
        let block = Block {
            state: State::Free,
            offset: 0,
            size: round_down(size),
            token: UNUSED_TOKEN,
        };
        Self {
            blocks: vec![block],
            bytes_in_use: 0,
        }
    }

    /// `Alloc(size)`: allocates a block. If the memory is out of free blocks,
    /// it may wait for memory that was freed pending a token. Returns the offset
    /// of the block, or [`INVALID_OFFSET`] when there is no room.
    pub fn alloc(&mut self, helper: &mut CommandBufferHelper, size: u32) -> Offset {
        // A size of 0 is not allowed: it would be inconsistent to succeed only
        // sometimes. Example: Alloc(SizeOfBuffer), Alloc(0).
        if size == 0 {
            return INVALID_OFFSET;
        }

        // Round up the allocation size to keep the alignment.
        let Some(aligned_size) = round_up(size) else {
            return INVALID_OFFSET;
        };

        // Try first to allocate in a free block.
        let free_block = self
            .blocks
            .iter()
            .position(|block| block.state == State::Free && block.size >= aligned_size);
        if let Some(index) = free_block {
            return self.alloc_in_block(index, aligned_size);
        }

        // No free block is available. Look for blocks pending tokens, and wait for
        // them to be reusable.
        let mut i = 0;
        while i < self.blocks.len() {
            if self.blocks[i].state != State::FreePendingToken {
                i += 1;
                continue;
            }
            i = self.wait_for_token_and_free_block(helper, i);
            if self.blocks[i].size >= aligned_size {
                return self.alloc_in_block(i, aligned_size);
            }
            i += 1;
        }

        INVALID_OFFSET
    }

    /// `Free(offset)`: marks the block free, and joins it with free neighbours.
    ///
    /// # Panics
    ///
    /// Panics if there is no block at `offset`, as the C++ CHECK does.
    pub fn free(&mut self, offset: Offset) {
        let index = self.get_block_by_offset(offset);
        let block = &mut self.blocks[index];
        debug_assert_ne!(block.state, State::Free);
        debug_assert_eq!(block.offset, offset);
        if block.state == State::InUse {
            self.bytes_in_use -= block.size;
        }
        block.state = State::Free;
        self.collapse_free_block(index);
    }

    /// `FreePendingToken(offset, token)`: marks the block free once the token
    /// has passed.
    ///
    /// # Panics
    ///
    /// Panics if there is no block at `offset`.
    pub fn free_pending_token(&mut self, offset: Offset, token: i32) {
        let index = self.get_block_by_offset(offset);
        let block = &mut self.blocks[index];
        debug_assert_eq!(block.offset, offset);
        if block.state == State::InUse {
            self.bytes_in_use -= block.size;
        }
        block.state = State::FreePendingToken;
        block.token = token;
    }

    /// `FreeUnused()`: frees the blocks whose token has passed.
    pub fn free_unused(&mut self, helper: &mut CommandBufferHelper) {
        helper.refresh_cached_token();
        let mut i = 0;
        while i < self.blocks.len() {
            let block = self.blocks[i];
            if block.state == State::FreePendingToken && helper.has_cached_token_passed(block.token)
            {
                self.blocks[i].state = State::Free;
                i = self.collapse_free_block(i);
            } else {
                i += 1;
            }
        }
    }

    /// `GetLargestFreeSize()`: the size of the largest free block that is
    /// available without waiting.
    pub fn get_largest_free_size(&mut self, helper: &mut CommandBufferHelper) -> u32 {
        self.free_unused(helper);
        let mut max_size = 0;
        for block in &self.blocks {
            if block.state == State::Free {
                max_size = max_size.max(block.size);
            }
        }
        max_size
    }

    /// `GetLargestFreeOrPendingSize()`: the size of the largest run of blocks
    /// that are free or pending a token. Allocating that size may wait.
    pub fn get_largest_free_or_pending_size(&self) -> u32 {
        let mut max_size = 0;
        let mut current_size = 0;
        for block in &self.blocks {
            if block.state == State::InUse {
                max_size = max_size.max(current_size);
                current_size = 0;
            } else {
                debug_assert!(block.state == State::Free || block.state == State::FreePendingToken);
                current_size += block.size;
            }
        }
        max_size.max(current_size)
    }

    /// `GetFreeSize()`: the total size of the free blocks.
    pub fn get_free_size(&mut self, helper: &mut CommandBufferHelper) -> u32 {
        self.free_unused(helper);
        let mut size = 0;
        for block in &self.blocks {
            if block.state == State::Free {
                size += block.size;
            }
        }
        size
    }

    /// `CheckConsistency()`: there is at least one block, the blocks are in
    /// offset order, they are contiguous, and no two free blocks are adjacent.
    pub fn check_consistency(&self) -> bool {
        if self.blocks.is_empty() {
            return false;
        }
        for pair in self.blocks.windows(2) {
            let (current, next) = (pair[0], pair[1]);
            // This test is not part of the next one, because the offset is
            // unsigned.
            if next.offset <= current.offset {
                return false;
            }
            if next.offset != current.offset.wrapping_add(current.size) {
                return false;
            }
            if current.state == State::Free && next.state == State::Free {
                return false;
            }
        }
        true
    }

    /// `InUseOrFreePending()`: false when all the memory is one free block.
    pub fn in_use_or_free_pending(&self) -> bool {
        self.blocks.len() != 1 || self.blocks[0].state != State::Free
    }

    /// `bytes_in_use()`: the bytes that are in use.
    pub fn bytes_in_use(&self) -> u32 {
        self.bytes_in_use
    }

    /// `GetBlockStatusForTest(offset, token_if_pending)`. The token is written
    /// when the block is pending a token and `token_if_pending` is given.
    ///
    /// # Panics
    ///
    /// Panics if there is no block at `offset`.
    pub fn get_block_status_for_test(
        &self,
        offset: Offset,
        token_if_pending: Option<&mut i32>,
    ) -> State {
        let index = self.get_block_by_offset(offset);
        let block = self.blocks[index];
        if let (State::FreePendingToken, Some(token)) = (block.state, token_if_pending) {
            *token = block.token;
        }
        block.state
    }

    /// `CollapseFreeBlock(index)`: joins the block with its next and previous
    /// neighbours if they are free. Returns the index of the joined block. The
    /// indices of the other blocks may change.
    fn collapse_free_block(&mut self, index: usize) -> usize {
        let mut index = index;
        if index + 1 < self.blocks.len() && self.blocks[index + 1].state == State::Free {
            let next_size = self.blocks[index + 1].size;
            self.blocks[index].size += next_size;
            self.blocks.remove(index + 1);
        }
        if index > 0 && self.blocks[index - 1].state == State::Free {
            let size = self.blocks[index].size;
            self.blocks[index - 1].size += size;
            self.blocks.remove(index);
            index -= 1;
        }
        index
    }

    /// `WaitForTokenAndFreeBlock(index)`: waits for the block's token, marks the
    /// block free, and joins it. Returns the new index of the block.
    fn wait_for_token_and_free_block(
        &mut self,
        helper: &mut CommandBufferHelper,
        index: usize,
    ) -> usize {
        let block = self.blocks[index];
        debug_assert_eq!(block.state, State::FreePendingToken);
        helper.wait_for_token(block.token);
        self.blocks[index].state = State::Free;
        self.collapse_free_block(index)
    }

    /// `AllocInBlock(index, size)`: allocates `size` at the start of a free
    /// block, splitting the block unless it has exactly that size.
    fn alloc_in_block(&mut self, index: usize, size: u32) -> Offset {
        let block = self.blocks[index];
        debug_assert!(block.size >= size);
        debug_assert_eq!(block.state, State::Free);
        let offset = block.offset;
        self.bytes_in_use += size;
        if block.size == size {
            self.blocks[index].state = State::InUse;
            return offset;
        }
        let new_block = Block {
            state: State::Free,
            offset: offset + size,
            size: block.size - size,
            token: UNUSED_TOKEN,
        };
        self.blocks[index].state = State::InUse;
        self.blocks[index].size = size;
        // This is last, because it changes the indices of the blocks after it.
        self.blocks.insert(index + 1, new_block);
        offset
    }

    /// `GetBlockByOffset(offset)`: the index of the block at `offset`. The
    /// blocks are in offset order, so this is a binary search.
    ///
    /// # Panics
    ///
    /// Panics if no block starts at or after `offset`, as the C++ CHECK does.
    fn get_block_by_offset(&self, offset: Offset) -> usize {
        let index = self.blocks.partition_point(|block| block.offset < offset);
        assert!(index < self.blocks.len(), "no block at offset {offset}");
        index
    }
}

impl Drop for FencedAllocator {
    /// `~FencedAllocator()`. All the in-use blocks are released by then. The
    /// blocks pending a token may remain: the memory is not reused without
    /// higher-level synchronization.
    fn drop(&mut self) {
        debug_assert_eq!(self.bytes_in_use, 0);
    }
}

/// `FencedAllocatorWrapper`: the allocator of a block whose memory is a span
/// of bytes. The C++ API takes pointers, and returns spans. Here the API takes
/// and returns the offsets into the block.
pub struct FencedAllocatorWrapper {
    allocator: FencedAllocator,
}

impl FencedAllocatorWrapper {
    /// `FencedAllocatorWrapper(size, helper, span)`. The span is the memory of
    /// the block, and the offsets are into it.
    pub fn new(size: u32) -> Self {
        Self {
            allocator: FencedAllocator::new(size),
        }
    }

    /// `Alloc(size)`: returns the offset of the block, or `None` when there is
    /// no room. The C++ returns an empty span.
    pub fn alloc(&mut self, helper: &mut CommandBufferHelper, size: u32) -> Option<Offset> {
        let offset = self.allocator.alloc(helper, size);
        (offset != INVALID_OFFSET).then_some(offset)
    }

    /// `GetOffset(pointer)`: a null pointer is [`INVALID_OFFSET`].
    pub fn get_offset(offset: Option<Offset>) -> Offset {
        offset.unwrap_or(INVALID_OFFSET)
    }

    /// `Free(pointer)`, with the offset of the block.
    pub fn free(&mut self, offset: Offset) {
        self.allocator.free(offset);
    }

    /// `FreePendingToken(pointer, token)`, with the offset of the block.
    pub fn free_pending_token(&mut self, offset: Offset, token: i32) {
        self.allocator.free_pending_token(offset, token);
    }

    /// `FreeUnused()`.
    pub fn free_unused(&mut self, helper: &mut CommandBufferHelper) {
        self.allocator.free_unused(helper);
    }

    /// `GetLargestFreeSize()`.
    pub fn get_largest_free_size(&mut self, helper: &mut CommandBufferHelper) -> u32 {
        self.allocator.get_largest_free_size(helper)
    }

    /// `GetLargestFreeOrPendingSize()`.
    pub fn get_largest_free_or_pending_size(&self) -> u32 {
        self.allocator.get_largest_free_or_pending_size()
    }

    /// `GetFreeSize()`.
    pub fn get_free_size(&mut self, helper: &mut CommandBufferHelper) -> u32 {
        self.allocator.get_free_size(helper)
    }

    /// `CheckConsistency()`.
    pub fn check_consistency(&self) -> bool {
        self.allocator.check_consistency()
    }

    /// `InUseOrFreePending()`.
    pub fn in_use_or_free_pending(&self) -> bool {
        self.allocator.in_use_or_free_pending()
    }

    /// `allocator()`.
    pub fn allocator(&mut self) -> &mut FencedAllocator {
        &mut self.allocator
    }

    /// `bytes_in_use()`.
    pub fn bytes_in_use(&self) -> u32 {
        self.allocator.bytes_in_use()
    }

    /// `GetPointerStatusForTest(pointer, token_if_pending)`, with the offset.
    pub fn get_pointer_status_for_test(
        &self,
        offset: Offset,
        token_if_pending: Option<&mut i32>,
    ) -> State {
        self.allocator
            .get_block_status_for_test(offset, token_if_pending)
    }
}
