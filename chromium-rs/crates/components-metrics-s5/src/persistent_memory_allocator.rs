// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::PersistentMemoryAllocator` that the system profile
//! needs, as a trait.
//!
//! The allocator is in `base/metrics/persistent_memory_allocator.{h,cc}`, which
//! is in no slice, so the calls that [`crate::persistent_system_profile`] makes
//! are a trait here. The caller supplies the allocator. Its blocks are
//! addressed by a [`Reference`] and a byte offset, and the 32-bit word
//! accesses of the record headers are atomic in C++, so they are
//! `load_u32` and `store_u32` here.
//!
//! The implementation must follow these rules of the C++ allocator:
//! - [`PersistentMemoryAllocator::allocate`] returns a usable size that is a
//!   multiple of [`ALLOC_ALIGNMENT`]. A new block is not visible to iteration
//!   until [`PersistentMemoryAllocator::make_iterable`] is called.
//! - [`PersistentMemoryAllocator::block_size`] refuses a block whose type does
//!   not match, unless `type_id` is `None` (kTypeIdAny), and a block that is
//!   smaller than the `min_bytes` asked for.
//! - Memory of a block that is allocated is zero at first.

/// `base::PersistentMemoryAllocator::Reference`: the address of a block. Zero is
/// no block.
pub type Reference = u32;

/// `kAllocAlignment`: the usable size of a block is a multiple of this.
pub const ALLOC_ALIGNMENT: usize = 8;

/// `kTypeIdAny`: matches any block type in [`PersistentMemoryAllocator::block_size`].
pub const TYPE_ID_ANY: u32 = 0;

/// The `base::PersistentMemoryAllocator` calls of the system profile.
pub trait PersistentMemoryAllocator {
    /// `Allocate(size, type_id, &alloc_size)`. Returns the reference and the
    /// usable size of the new block, or `None` when the allocator is full.
    fn allocate(&self, size: usize, type_id: u32) -> Option<(Reference, usize)>;

    /// `MakeIterable(ref)`: makes the block visible to [`Self::next_iterable`].
    fn make_iterable(&self, reference: Reference);

    /// `ChangeType(ref, to_type_id, from_type_id, clear)`. Returns false when
    /// the block does not have `from_type_id`. With `clear`, the data is zeroed.
    fn change_type(&self, reference: Reference, to_type: u32, from_type: u32, clear: bool) -> bool;

    /// `GetType(ref)`: the type of the block, or 0 when there is no block.
    fn get_type(&self, reference: Reference) -> u32;

    /// The iteration of `base::PersistentMemoryAllocator::Iterator`: the first
    /// iterable block after `after` (zero is the start) whose type is
    /// `type_match`, or any type when `None`. Returns the reference, the type
    /// and the usable size.
    fn next_iterable(
        &self,
        after: Reference,
        type_match: Option<u32>,
    ) -> Option<(Reference, u32, usize)>;

    /// `GetAsArray(ref, type_id, count, &alloc_size)` as a check: returns the
    /// usable size of the block when the block exists, has `type_id` (or any
    /// type when `None`) and has at least `min_bytes` usable bytes.
    fn block_size(
        &self,
        reference: Reference,
        type_id: Option<u32>,
        min_bytes: usize,
    ) -> Option<usize>;

    /// Reads `len` bytes at `offset` within the block. `None` when the range is
    /// not inside the block.
    fn read_bytes(&self, reference: Reference, offset: usize, len: usize) -> Option<Vec<u8>>;

    /// Writes `data` at `offset` within the block. Returns false when the range
    /// is not inside the block.
    fn write_bytes(&self, reference: Reference, offset: usize, data: &[u8]) -> bool;

    /// Reads the 32-bit word at `offset` with acquire ordering.
    fn load_u32(&self, reference: Reference, offset: usize) -> Option<u32>;

    /// Stores the 32-bit word at `offset` with release ordering. Returns false
    /// when the word is not inside the block.
    fn store_u32(&self, reference: Reference, offset: usize, value: u32) -> bool;
}
