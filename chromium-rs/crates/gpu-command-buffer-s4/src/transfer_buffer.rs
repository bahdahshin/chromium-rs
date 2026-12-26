// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/transfer_buffer.h` and `.cc`: the transfer
//! buffer, which is shared memory that the client uses to send data to the
//! service. It grows and shrinks with the amount of data that is in use, and it
//! is a [`RingBuffer`] over the buffer that the command buffer created.
//!
//! The C++ returns pointers into the shared memory. Here an allocation is a
//! [`Span`]: the absolute offset and the size in the buffer. The memory is read
//! and written through [`ScopedTransferBufferPtr::write_bytes`] and
//! [`ScopedTransferBufferPtr::read_bytes`], because the buffer is made of atomic
//! words that cannot be viewed as bytes without `unsafe` code.
//!
//! The C++ `TRACE_EVENT0` calls are left out.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::token::Token;
use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s1::constants::TransferBufferAllocationOption;
use gpu_command_buffer_s2::cmd_buffer_helper::CommandBufferHelper;

use crate::ring_buffer::{Offset, RingBuffer, Span};

/// `kRetrySmallerTransferBufferOnOOM`, which is enabled by default.
pub const RETRY_SMALLER_TRANSFER_BUFFER_ON_OOM: Feature = Feature {
    name: "RetrySmallerTransferBufferOnOOM",
    enabled_by_default: true,
};

/// `base::bits::AlignUp`. The arithmetic wraps, as the C++ does.
fn align_up(value: u32, alignment: u32) -> u32 {
    debug_assert!(alignment == 0 || alignment.is_power_of_two());
    value.wrapping_add(alignment).wrapping_sub(1) & !alignment.wrapping_sub(1)
}

/// `base::ClampAdd` for `unsigned int`.
fn clamp_add(a: u32, b: u32) -> u32 {
    a.saturating_add(b)
}

/// `ComputePOTSize`: the smallest power of two that is at least `dimension`,
/// capped at the largest power of two that fits in 32 bits.
fn compute_pot_size(dimension: u32) -> u32 {
    if dimension == 0 {
        return 0;
    }
    dimension.min(1 << 31).next_power_of_two()
}

/// An element type that can be written to a transfer buffer. The C++ code
/// copies the bytes of arrays of `T`, which is what `SIZE`, `ALIGN` and
/// [`Element::push_ne_bytes`] give here, in native byte order.
pub trait Element: Copy {
    /// `sizeof(T)`.
    const SIZE: usize;
    /// `alignof(T)`.
    const ALIGN: usize;
    /// Appends the bytes of the value, in native byte order.
    fn push_ne_bytes(&self, out: &mut Vec<u8>);
}

macro_rules! impl_element {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Element for $ty {
                const SIZE: usize = std::mem::size_of::<$ty>();
                const ALIGN: usize = std::mem::align_of::<$ty>();
                fn push_ne_bytes(&self, out: &mut Vec<u8>) {
                    out.extend_from_slice(&self.to_ne_bytes());
                }
            }
        )*
    };
}

impl_element!(u8, i8, u16, i16, u32, i32, u64, i64, usize, isize, f32, f64);

/// `gpu::TransferBufferInterface`. The C++ virtual methods are the methods
/// here. The memory is read and written through [`Self::buffer`], which the C++
/// code does not need, because it has pointers.
pub trait TransferBufferInterface {
    /// `shared_memory_guid()`: the GUID of the shared memory. It is the empty
    /// token when there is no buffer.
    fn shared_memory_guid(&self) -> Token;
    /// `Initialize(...)`: returns true if the buffer is usable.
    fn initialize(
        &mut self,
        buffer_size: u32,
        result_size: u32,
        min_buffer_size: u32,
        max_buffer_size: u32,
        alignment: u32,
    ) -> bool;
    /// `GetShmId()`: the ID of the buffer, which is -1 when there is none.
    fn get_shm_id(&mut self) -> i32;
    /// `Free()`.
    fn free(&mut self);
    /// `HaveBuffer()`.
    fn have_buffer(&self) -> bool;
    /// `AllocUpTo(size)`: allocates up to `size` bytes. `None` is the empty
    /// span of the C++ API. Otherwise the span has the size that was allocated.
    fn alloc_up_to(&mut self, size: u32) -> Option<Span>;
    /// `Alloc(size)`: allocates exactly `size` bytes, or returns `None`.
    fn alloc(&mut self, size: u32) -> Option<Span>;
    /// `GetOffset(pointer)`: the offset of a block, which is its span offset.
    fn get_offset(&self, span: Span) -> Offset;
    /// `DiscardBlock(p)`.
    fn discard_block(&mut self, span: Span);
    /// `FreePendingToken(p, token)`.
    fn free_pending_token(&mut self, span: Span, token: u32);
    /// `GetSize()`.
    fn get_size(&self) -> u32;
    /// `GetFreeSize()`.
    fn get_free_size(&mut self) -> u32;
    /// `GetFragmentedFreeSize()`.
    fn get_fragmented_free_size(&mut self) -> u32;
    /// `ShrinkLastBlock(new_size)`.
    fn shrink_last_block(&mut self, new_size: u32);
    /// `GetMaxSize()`.
    fn get_max_size(&self) -> u32;
    /// `AcquireResultBuffer()`: returns true if there is a result buffer, which
    /// is the first `result_size` bytes of the buffer.
    fn acquire_result_buffer(&mut self) -> bool;
    /// `ReleaseResultBuffer()`.
    fn release_result_buffer(&mut self);
    /// `GetResultOffset()`.
    fn get_result_offset(&self) -> u32;
    /// The buffer that the memory is in, or `None` when there is none.
    fn buffer(&self) -> Option<Rc<Buffer>>;
}

/// `gpu::TransferBuffer`.
pub struct TransferBuffer {
    helper: Rc<RefCell<CommandBufferHelper>>,
    /// Ring buffer over the current buffer.
    ring_buffer: Option<RingBuffer>,
    /// Ring buffers that were freed, and may still have blocks in use.
    previous_ring_buffers: VecDeque<RingBuffer>,
    /// Size reserved for results.
    result_size: u32,
    /// Default size. The size wanted when starting or re-allocating.
    default_buffer_size: u32,
    /// Smallest size that is considered a success.
    min_buffer_size: u32,
    /// Largest size that the buffer grows to.
    max_buffer_size: u32,
    /// Size of the currently allocated ring buffer.
    last_allocated_size: u32,
    /// The size to shrink the ring buffer to next time shrinking happens.
    high_water_mark: u32,
    /// Alignment for allocations.
    alignment: u32,
    /// Number of bytes since the last attempt to shrink the ring buffer.
    bytes_since_last_shrink: u64,
    /// The current buffer.
    buffer: Option<Rc<Buffer>>,
    /// ID of the buffer. -1 means no buffer.
    buffer_id: i32,
    /// Offset of the result area.
    result_shm_offset: u32,
    /// False if the minimum buffer size could not be allocated.
    usable: bool,
    /// While a result pointer exists, the buffer cannot be resized. Only one
    /// result pointer exists at a time.
    outstanding_result_pointer: bool,
    /// The features, which are read when the buffer is allocated.
    feature_list: FeatureList,
}

impl TransferBuffer {
    /// `TransferBuffer(helper)`, with the default features.
    pub fn new(helper: Rc<RefCell<CommandBufferHelper>>) -> Self {
        Self {
            helper,
            ring_buffer: None,
            previous_ring_buffers: VecDeque::new(),
            result_size: 0,
            default_buffer_size: 0,
            min_buffer_size: 0,
            max_buffer_size: 0,
            last_allocated_size: 0,
            high_water_mark: 0,
            alignment: 0,
            bytes_since_last_shrink: 0,
            buffer: None,
            buffer_id: -1,
            result_shm_offset: 0,
            usable: true,
            outstanding_result_pointer: false,
            feature_list: FeatureList::default(),
        }
    }

    /// Sets the features that the buffer reads. The C++ reads the global feature
    /// list, which is passed here instead.
    pub fn with_feature_list(mut self, feature_list: FeatureList) -> Self {
        self.feature_list = feature_list;
        self
    }

    /// `GetCurrentMaxAllocationWithoutRealloc()`.
    pub fn get_current_max_allocation_without_realloc(&self) -> u32 {
        match (&self.ring_buffer, self.have_buffer()) {
            (Some(ring), true) => ring.get_largest_free_or_pending_size(),
            _ => 0,
        }
    }

    /// `ReallocateRingBuffer(size, shrink)`: changes the buffer if it is not
    /// large enough for `size`, or when `shrink` is set and it is too large.
    fn reallocate_ring_buffer(&mut self, size: u32, shrink: bool) {
        // The buffer must not be resized while a result pointer is out.
        debug_assert!(
            !shrink || !self.outstanding_result_pointer,
            "outstanding_result_pointer: the buffer shrinks while a result is out"
        );

        // What size would be asked for if a new buffer were needed?
        let mut needed_buffer_size = compute_pot_size(clamp_add(size, self.result_size));
        debug_assert_eq!(
            needed_buffer_size % self.alignment.max(1),
            0,
            "Buffer size is not a multiple of alignment_"
        );
        needed_buffer_size = needed_buffer_size.max(self.min_buffer_size);
        if !self.have_buffer() {
            needed_buffer_size = needed_buffer_size.max(self.default_buffer_size);
        }
        needed_buffer_size = needed_buffer_size.min(self.max_buffer_size);

        let current_size = match (&self.buffer, self.have_buffer()) {
            (Some(buffer), true) => buffer.size(),
            _ => 0,
        };
        if current_size == needed_buffer_size {
            return;
        }

        if self.usable && (shrink || needed_buffer_size > current_size) {
            // The buffer must not be resized while a result pointer is out, since
            // that would be a use after free.
            debug_assert!(
                !self.outstanding_result_pointer,
                "outstanding_result_pointer: the buffer is resized while a result is out"
            );
            if self.have_buffer() {
                self.free();
            }
            self.allocate_ring_buffer(needed_buffer_size);
        }
    }

    /// `AllocateRingBuffer(size)`: creates a buffer of `size` bytes, or of a
    /// smaller size when the command buffer runs out of memory.
    fn allocate_ring_buffer(&mut self, size: u32) {
        let retry_on_oom = self
            .feature_list
            .is_enabled(&RETRY_SMALLER_TRANSFER_BUFFER_ON_OOM);
        let mut size = size;
        while size >= self.min_buffer_size {
            let option = if retry_on_oom && size / 2 >= self.min_buffer_size {
                TransferBufferAllocationOption::ReturnNullOnOOM
            } else {
                TransferBufferAllocationOption::LoseContextOnOOM
            };
            let (buffer, id) = self
                .helper
                .borrow_mut()
                .command_buffer()
                .create_transfer_buffer(size, self.alignment, option);
            if id != -1 {
                self.last_allocated_size = size;
                if let Some(buffer) = buffer {
                    self.ring_buffer = Some(RingBuffer::new(
                        buffer.clone(),
                        self.alignment,
                        self.result_size,
                        self.helper.clone(),
                    ));
                    self.buffer = Some(buffer);
                    self.buffer_id = id;
                    self.result_shm_offset = 0;
                    self.bytes_since_last_shrink = 0;
                    return;
                }
                debug_assert!(false, "a buffer ID was given without a buffer");
            }
            // The allocation failed, so no larger size is tried.
            self.max_buffer_size = align_up(size / 2, self.alignment);
            size /= 2;
        }
        self.usable = false;
    }

    /// `ShrinkOrExpandRingBufferIfNecessary(size)`.
    fn shrink_or_expand_ring_buffer_if_necessary(&mut self, size_to_allocate: u32) {
        debug_assert!(
            !self.outstanding_result_pointer,
            "outstanding_result_pointer: the buffer is resized while a result is out"
        );

        // Blocks are in use, so the buffer must not be resized, since that would
        // throw away live allocations.
        if self.have_buffer()
            && self
                .ring_buffer
                .as_ref()
                .is_some_and(|ring| ring.num_used_blocks() > 0)
        {
            return;
        }

        let available_size = self.get_free_size();
        let previous_used = self.get_previous_ring_buffer_used_bytes();
        let new_high_water_mark = clamp_add(
            self.last_allocated_size.wrapping_sub(available_size),
            clamp_add(size_to_allocate, previous_used),
        );
        self.high_water_mark = self
            .max_buffer_size
            .min(self.high_water_mark.max(new_high_water_mark));

        if size_to_allocate > available_size {
            // Try to expand the ring buffer.
            self.reallocate_ring_buffer(self.high_water_mark, false);
        } else if self.bytes_since_last_shrink
            > u64::from(self.high_water_mark) * u64::from(TransferBuffer::SHRINK_THRESHOLD)
        {
            // This limits how often shrinking is attempted. A large upload
            // followed by small ones takes a long time to shrink, and it never
            // does when nothing else is uploaded. The C++ notes that a heuristic
            // based on the frame number, with a shrink at the end of each frame,
            // would be better.
            self.bytes_since_last_shrink = 0;
            let hwm = self.high_water_mark;
            self.reallocate_ring_buffer(clamp_add(hwm, hwm / 4), true);
            let previous_used = self.get_previous_ring_buffer_used_bytes();
            self.high_water_mark = self
                .max_buffer_size
                .min(clamp_add(size_to_allocate, previous_used));
        }
    }

    /// `GetPreviousRingBufferUsedBytes()`: the bytes that are still in use in
    /// the ring buffers that were freed.
    fn get_previous_ring_buffer_used_bytes(&mut self) -> u32 {
        while self
            .previous_ring_buffers
            .front_mut()
            .is_some_and(|ring| ring.get_used_size() == 0)
        {
            self.previous_ring_buffers.pop_front();
        }
        let mut total: u32 = 0;
        for ring in self.previous_ring_buffers.iter_mut() {
            total = total.wrapping_add(ring.get_used_size());
        }
        total
    }

    /// `kShrinkThreshold`: the buffer is shrunk when the bytes allocated reach
    /// this multiple of the high water mark.
    pub const SHRINK_THRESHOLD: u32 = 120;
}

impl Drop for TransferBuffer {
    /// `~TransferBuffer()`: frees the buffer. It is skipped while the thread is
    /// panicking, so that the check in `free` does not abort the process.
    fn drop(&mut self) {
        if !std::thread::panicking() {
            TransferBufferInterface::free(self);
        }
    }
}

impl TransferBufferInterface for TransferBuffer {
    fn shared_memory_guid(&self) -> Token {
        match (&self.buffer, self.have_buffer()) {
            (Some(buffer), true) => buffer.backing().get_guid(),
            _ => Token::default(),
        }
    }

    fn initialize(
        &mut self,
        default_buffer_size: u32,
        result_size: u32,
        min_buffer_size: u32,
        max_buffer_size: u32,
        alignment: u32,
    ) -> bool {
        self.result_size = result_size;
        self.alignment = alignment;
        self.default_buffer_size = align_up(default_buffer_size, alignment);
        self.min_buffer_size = align_up(min_buffer_size, alignment);
        self.max_buffer_size = align_up(max_buffer_size, alignment);
        self.reallocate_ring_buffer(self.default_buffer_size.wrapping_sub(result_size), false);
        self.have_buffer()
    }

    fn get_shm_id(&mut self) -> i32 {
        self.reallocate_ring_buffer(self.result_size, false);
        self.buffer_id
    }

    fn free(&mut self) {
        debug_assert!(
            !self.outstanding_result_pointer,
            "outstanding_result_pointer: the buffer is freed while a result is out"
        );
        if !self.have_buffer() {
            return;
        }
        self.helper.borrow_mut().ordering_barrier();
        let id = self.buffer_id;
        self.helper
            .borrow_mut()
            .command_buffer()
            .destroy_transfer_buffer(id);
        if !self.have_buffer() {
            // Destroying the buffer may have called this function again, and
            // then the work is done.
            return;
        }
        self.buffer_id = -1;
        self.result_shm_offset = 0;
        if let Some(ring) = self.ring_buffer.take() {
            debug_assert_eq!(ring.num_used_blocks(), 0);
            self.previous_ring_buffers.push_back(ring);
        }
        self.last_allocated_size = 0;
        self.high_water_mark = self.get_previous_ring_buffer_used_bytes();
        self.bytes_since_last_shrink = 0;
        self.buffer = None;
    }

    fn have_buffer(&self) -> bool {
        debug_assert!(self.buffer_id == -1 || self.buffer.is_some());
        self.buffer_id != -1
    }

    fn alloc_up_to(&mut self, size: u32) -> Option<Span> {
        self.shrink_or_expand_ring_buffer_if_necessary(size);
        if !self.have_buffer() {
            return None;
        }
        let ring = self.ring_buffer.as_mut()?;
        let max_size = ring.get_largest_free_or_pending_size();
        let size_allocated = max_size.min(size);
        self.bytes_since_last_shrink = self
            .bytes_since_last_shrink
            .wrapping_add(u64::from(size_allocated));
        Some(ring.alloc(size_allocated))
    }

    fn alloc(&mut self, size: u32) -> Option<Span> {
        self.shrink_or_expand_ring_buffer_if_necessary(size);
        if !self.have_buffer() {
            return None;
        }
        let ring = self.ring_buffer.as_mut()?;
        let max_size = ring.get_largest_free_or_pending_size();
        if size > max_size {
            return None;
        }
        self.bytes_since_last_shrink = self.bytes_since_last_shrink.wrapping_add(u64::from(size));
        Some(ring.alloc(size))
    }

    fn get_offset(&self, span: Span) -> Offset {
        span.offset
    }

    fn discard_block(&mut self, span: Span) {
        if let Some(ring) = self.ring_buffer.as_mut() {
            ring.discard_block(span.offset);
        }
    }

    fn free_pending_token(&mut self, span: Span, token: u32) {
        if let Some(ring) = self.ring_buffer.as_mut() {
            ring.free_pending_token(span.offset, token);
        }
    }

    fn get_size(&self) -> u32 {
        match (&self.ring_buffer, self.have_buffer()) {
            (Some(ring), true) => ring.get_largest_free_or_pending_size(),
            _ => 0,
        }
    }

    fn get_free_size(&mut self) -> u32 {
        if !self.have_buffer() {
            return 0;
        }
        self.ring_buffer
            .as_mut()
            .map_or(0, |ring| ring.get_largest_free_size_no_waiting())
    }

    fn get_fragmented_free_size(&mut self) -> u32 {
        if !self.have_buffer() {
            return 0;
        }
        self.ring_buffer
            .as_mut()
            .map_or(0, |ring| ring.get_total_free_size_no_waiting())
    }

    fn shrink_last_block(&mut self, new_size: u32) {
        if let Some(ring) = self.ring_buffer.as_mut() {
            ring.shrink_last_block(new_size);
        }
    }

    fn get_max_size(&self) -> u32 {
        self.max_buffer_size.wrapping_sub(self.result_size)
    }

    fn acquire_result_buffer(&mut self) -> bool {
        // Only one result pointer may be active at a time.
        debug_assert!(
            !self.outstanding_result_pointer,
            "outstanding_result_pointer: two result pointers exist at once"
        );
        let result_size = self.result_size;
        self.reallocate_ring_buffer(result_size, false);
        self.outstanding_result_pointer = true;
        self.have_buffer()
    }

    fn release_result_buffer(&mut self) {
        debug_assert!(
            self.outstanding_result_pointer,
            "outstanding_result_pointer: no result pointer is out"
        );
        self.outstanding_result_pointer = false;
    }

    fn get_result_offset(&self) -> u32 {
        debug_assert!(
            self.outstanding_result_pointer,
            "outstanding_result_pointer: no result pointer is out"
        );
        self.result_shm_offset
    }

    fn buffer(&self) -> Option<Rc<Buffer>> {
        if self.have_buffer() {
            self.buffer.clone()
        } else {
            None
        }
    }
}

/// `gpu::ScopedTransferBufferPtr`: a block of a transfer buffer, which is freed
/// pending a token when it is released or dropped.
///
/// The C++ keeps pointers to the helper and the transfer buffer. Here they are
/// shared handles, and the block is a [`Span`].
pub struct ScopedTransferBufferPtr {
    /// The block. `None` is the invalid pointer of the C++ API.
    span: Option<Span>,
    helper: Rc<RefCell<CommandBufferHelper>>,
    transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
}

impl ScopedTransferBufferPtr {
    /// `ScopedTransferBufferPtr(size, helper, transfer_buffer)`: allocates `size`
    /// bytes, or fewer if the buffer cannot hold them.
    pub fn new(
        size: u32,
        helper: Rc<RefCell<CommandBufferHelper>>,
        transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
    ) -> Self {
        let mut ptr = Self::empty(helper, transfer_buffer);
        ptr.reset(size);
        ptr
    }

    /// `ScopedTransferBufferPtr(helper, transfer_buffer)`: an invalid pointer,
    /// which [`Self::reset`] can later set.
    pub fn empty(
        helper: Rc<RefCell<CommandBufferHelper>>,
        transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
    ) -> Self {
        Self {
            span: None,
            helper,
            transfer_buffer,
        }
    }

    /// `valid()`.
    pub fn valid(&self) -> bool {
        self.span.is_some()
    }

    /// `size()`: the size of the block, or 0 when it is invalid.
    pub fn size(&self) -> u32 {
        self.span.map_or(0, |span| span.size)
    }

    /// `shm_id()`.
    pub fn shm_id(&self) -> i32 {
        self.transfer_buffer.borrow_mut().get_shm_id()
    }

    /// `offset()`: the offset of the block in the buffer. An invalid pointer
    /// has offset 0 here.
    pub fn offset(&self) -> Offset {
        match self.span {
            Some(span) => self.transfer_buffer.borrow().get_offset(span),
            None => 0,
        }
    }

    /// The block, as the `span` of the C++ API. `None` when invalid.
    pub fn as_byte_span(&self) -> Option<Span> {
        self.span
    }

    /// `BelongsToBuffer(memory)`: true if the byte at `offset` in the buffer is
    /// in this block. The C++ checks pointers in the range from the first to the
    /// last byte.
    pub fn belongs_to_buffer(&self, offset: Offset) -> bool {
        match self.span {
            Some(span) if span.size > 0 => {
                let last = span.offset.wrapping_add(span.size - 1);
                span.offset <= offset && offset <= last
            }
            _ => false,
        }
    }

    /// `Release()`: frees the block pending a new token.
    pub fn release(&mut self) {
        if let Some(span) = self.span.take() {
            let token = self.helper.borrow_mut().insert_token();
            self.transfer_buffer
                .borrow_mut()
                .free_pending_token(span, token as u32);
        }
    }

    /// `Discard()`: frees the block at once, with no token.
    pub fn discard(&mut self) {
        if let Some(span) = self.span.take() {
            self.transfer_buffer.borrow_mut().discard_block(span);
        }
    }

    /// `Reset(new_size)`: releases the block, and allocates up to `new_size`
    /// bytes.
    pub fn reset(&mut self, new_size: u32) {
        self.release();
        // A block of size 0 is allocated too, so that the block is valid and has
        // a shm ID. On release, a token is then inserted, as in the C++.
        self.span = self.transfer_buffer.borrow_mut().alloc_up_to(new_size);
    }

    /// `Shrink(new_size)`: shrinks the block, which must be the last one.
    pub fn shrink(&mut self, new_size: u32) {
        let Some(span) = self.span else {
            return;
        };
        if !self.transfer_buffer.borrow().have_buffer() || new_size >= span.size {
            return;
        }
        self.transfer_buffer
            .borrow_mut()
            .shrink_last_block(new_size);
        self.span = Some(Span {
            offset: span.offset,
            size: new_size,
        });
    }

    /// Writes `bytes` at `offset` in the block. Returns false, and writes
    /// nothing, when the bytes do not fit in the block.
    pub fn write_bytes(&self, offset: u32, bytes: &[u8]) -> bool {
        let Some(span) = self.span else {
            return false;
        };
        let Ok(len) = u32::try_from(bytes.len()) else {
            return false;
        };
        if offset.checked_add(len).is_none_or(|end| end > span.size) {
            return false;
        }
        let Some(buffer) = self.transfer_buffer.borrow().buffer() else {
            return false;
        };
        buffer.write_bytes(span.offset.wrapping_add(offset), bytes)
    }

    /// Reads `len` bytes at `offset` in the block. Returns `None` when they are
    /// not all in the block.
    pub fn read_bytes(&self, offset: u32, len: u32) -> Option<Vec<u8>> {
        let span = self.span?;
        if offset.checked_add(len).is_none_or(|end| end > span.size) {
            return None;
        }
        let buffer = self.transfer_buffer.borrow().buffer()?;
        buffer.read_bytes(span.offset.wrapping_add(offset), len)
    }
}

impl Drop for ScopedTransferBufferPtr {
    /// `~ScopedTransferBufferPtr()`: releases the block.
    fn drop(&mut self) {
        self.release();
    }
}

/// `gpu::ScopedTransferBufferArray<T>`: a transfer buffer block for
/// `num_elements` elements of `T`.
pub struct ScopedTransferBufferArray<T: Element> {
    ptr: ScopedTransferBufferPtr,
    _marker: PhantomData<T>,
}

impl<T: Element> ScopedTransferBufferArray<T> {
    /// `ScopedTransferBufferArray(num_elements, helper, transfer_buffer)`. The
    /// size in bytes is truncated to 32 bits, as in the C++ conversion.
    pub fn new(
        num_elements: u32,
        helper: Rc<RefCell<CommandBufferHelper>>,
        transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
    ) -> Self {
        let bytes = ((num_elements as usize) * T::SIZE) as u32;
        Self {
            ptr: ScopedTransferBufferPtr::new(bytes, helper, transfer_buffer),
            _marker: PhantomData,
        }
    }

    /// `num_elements()`.
    pub fn num_elements(&self) -> u32 {
        self.ptr.size() / T::SIZE as u32
    }

    /// The block of bytes, which the element accessors use.
    pub fn ptr(&self) -> &ScopedTransferBufferPtr {
        &self.ptr
    }

    /// Writes `elements` starting at element `index`. Returns false when they
    /// do not fit.
    pub fn write_elements(&self, index: u32, elements: &[T]) -> bool {
        let mut bytes = Vec::with_capacity(elements.len() * T::SIZE);
        for element in elements {
            element.push_ne_bytes(&mut bytes);
        }
        let offset = match index.checked_mul(T::SIZE as u32) {
            Some(offset) => offset,
            None => return false,
        };
        self.ptr.write_bytes(offset, &bytes)
    }
}

/// `gpu::ScopedResultPtr<T>`: the result area at the start of the transfer
/// buffer, held while the result is read. Only one may exist at a time.
pub struct ScopedResultPtr<T> {
    result: bool,
    transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
    _marker: PhantomData<T>,
}

impl<T> ScopedResultPtr<T> {
    /// `ScopedResultPtr(tb)`: acquires the result area.
    pub fn new(transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>) -> Self {
        let result = transfer_buffer.borrow_mut().acquire_result_buffer();
        Self {
            result,
            transfer_buffer,
            _marker: PhantomData,
        }
    }

    /// `offset()`: the offset of the result area in the buffer.
    pub fn offset(&self) -> u32 {
        self.transfer_buffer.borrow().get_result_offset()
    }

    /// `explicit operator bool`: true when there is a result area.
    pub fn is_valid(&self) -> bool {
        self.result
    }

    /// Writes `bytes` at `offset` in the result area. Returns false if they do
    /// not fit in the buffer.
    pub fn write_bytes(&self, offset: u32, bytes: &[u8]) -> bool {
        if !self.result {
            return false;
        }
        let Some(buffer) = self.transfer_buffer.borrow().buffer() else {
            return false;
        };
        buffer.write_bytes(offset, bytes)
    }

    /// Reads `len` bytes at `offset` in the result area.
    pub fn read_bytes(&self, offset: u32, len: u32) -> Option<Vec<u8>> {
        if !self.result {
            return None;
        }
        let buffer = self.transfer_buffer.borrow().buffer()?;
        buffer.read_bytes(offset, len)
    }
}

impl<T> Drop for ScopedResultPtr<T> {
    /// `~ScopedResultPtr()`: releases the result area.
    fn drop(&mut self) {
        self.transfer_buffer.borrow_mut().release_result_buffer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        helper_with_ring, Created, Shared, MOCK_TOKEN, TRANSFER_BUFFER_BASE_ID,
    };

    const NUM_COMMAND_ENTRIES: u32 = 400;
    const COMMAND_BUFFER_SIZE_BYTES: u32 = NUM_COMMAND_ENTRIES * 4;
    const STARTING_OFFSET: u32 = 64;
    const ALIGNMENT: u32 = 4;
    const TRANSFER_BUFFER_SIZE: u32 = 256;
    const START_SIZE: u32 = 256;
    const MAX_SIZE: u32 = 1024;
    const MIN_SIZE: u32 = 128;
    /// The ID of the first transfer buffer. The helper's ring buffer takes
    /// the base ID, as in the C++ fixture.
    const FIRST_TRANSFER_ID: i32 = TRANSFER_BUFFER_BASE_ID + 1;

    /// A helper and a transfer buffer over it. The buffer is not initialized.
    struct Fixture {
        helper: Rc<RefCell<CommandBufferHelper>>,
        shared: Rc<RefCell<Shared>>,
        transfer: Rc<RefCell<TransferBuffer>>,
    }

    impl Fixture {
        fn new() -> Self {
            let (helper, shared) = helper_with_ring(COMMAND_BUFFER_SIZE_BYTES, MOCK_TOKEN);
            let transfer = Rc::new(RefCell::new(TransferBuffer::new(helper.clone())));
            Self {
                helper,
                shared,
                transfer,
            }
        }

        fn dyn_transfer(&self) -> Rc<RefCell<dyn TransferBufferInterface>> {
            self.transfer.clone()
        }

        fn initialize(&self, default: u32, result: u32, min: u32, max: u32) -> bool {
            self.transfer
                .borrow_mut()
                .initialize(default, result, min, max, ALIGNMENT)
        }

        fn alloc_up_to(&self, size: u32) -> Option<Span> {
            self.transfer.borrow_mut().alloc_up_to(size)
        }

        fn alloc(&self, size: u32) -> Option<Span> {
            self.transfer.borrow_mut().alloc(size)
        }

        fn free_pending(&self, span: Span, token: u32) {
            self.transfer.borrow_mut().free_pending_token(span, token);
        }

        fn insert_token(&self) -> u32 {
            self.helper.borrow_mut().insert_token() as u32
        }

        fn current_max(&self) -> u32 {
            self.transfer
                .borrow()
                .get_current_max_allocation_without_realloc()
        }

        fn created(&self) -> Vec<Created> {
            self.shared.borrow().created.clone()
        }

        fn destroyed_count(&self) -> usize {
            self.shared.borrow().destroyed.len()
        }

        fn free(&self) {
            self.transfer.borrow_mut().free();
        }

        fn free_size(&self) -> u32 {
            self.transfer.borrow_mut().get_free_size()
        }
    }

    /// The fixture of `TransferBufferTest`: a 256 byte buffer with a 64 byte
    /// result area, and a maximum of 256 bytes.
    fn basic_fixture() -> Fixture {
        let fixture = Fixture::new();
        assert!(fixture.initialize(
            TRANSFER_BUFFER_SIZE,
            STARTING_OFFSET,
            TRANSFER_BUFFER_SIZE,
            TRANSFER_BUFFER_SIZE
        ));
        fixture
    }

    /// The fixture of `TransferBufferExpandContractTest`: starts at 256 bytes,
    /// and grows to at most 1024.
    fn expand_fixture() -> Fixture {
        // The C++ `TransferBufferExpandContractTest::SetUp` sets the token for
        // `SetGetBuffer` to zero, so that tokens inserted by the tests are
        // still pending.
        let (helper, shared) = helper_with_ring(COMMAND_BUFFER_SIZE_BYTES, 0);
        let transfer = Rc::new(RefCell::new(TransferBuffer::new(helper.clone())));
        let fixture = Fixture {
            helper,
            shared,
            transfer,
        };
        assert!(fixture.initialize(START_SIZE, STARTING_OFFSET, MIN_SIZE, MAX_SIZE));
        fixture
    }

    #[test]
    fn basic() {
        let fixture = basic_fixture();
        assert!(fixture.transfer.borrow().have_buffer());
        assert_eq!(
            fixture.transfer.borrow_mut().get_shm_id(),
            FIRST_TRANSFER_ID
        );
        assert_eq!(
            fixture.current_max(),
            TRANSFER_BUFFER_SIZE - STARTING_OFFSET
        );
        assert_ne!(
            fixture.transfer.borrow().shared_memory_guid(),
            Token::default()
        );
    }

    #[test]
    fn free_and_reallocate() {
        let fixture = basic_fixture();
        assert_eq!(
            fixture.transfer.borrow_mut().get_shm_id(),
            FIRST_TRANSFER_ID
        );
        let destroyed_before = fixture.destroyed_count();

        // Free the buffer. The buffer is recreated on the next use.
        fixture.free();
        assert!(!fixture.transfer.borrow().have_buffer());
        assert_eq!(
            fixture.transfer.borrow().shared_memory_guid(),
            Token::default()
        );
        assert_eq!(fixture.destroyed_count(), destroyed_before + 1);
        assert_eq!(
            fixture.transfer.borrow_mut().get_shm_id(),
            FIRST_TRANSFER_ID
        );
        assert!(fixture.transfer.borrow().have_buffer());
        assert_ne!(
            fixture.transfer.borrow().shared_memory_guid(),
            Token::default()
        );

        // A result pointer reallocates the buffer too.
        fixture.free();
        {
            let ptr: ScopedResultPtr<i32> = ScopedResultPtr::new(fixture.dyn_transfer());
            assert!(ptr.is_valid());
        }
        assert!(fixture.transfer.borrow().have_buffer());

        // Freeing with a token: the free issues an ordering barrier, not a
        // finish, so the get offset does not reach the put offset.
        fixture.free();
        let data = fixture.alloc_up_to(1).expect("one byte");
        assert!(data.size > 0);
        assert!(fixture.transfer.borrow().have_buffer());
        let token = fixture.insert_token();
        fixture.free_pending(data, token);
        fixture.free();
        assert!(!fixture.transfer.borrow().have_buffer());
        assert_eq!(
            fixture.transfer.borrow_mut().get_shm_id(),
            FIRST_TRANSFER_ID
        );
        assert_eq!(
            fixture.current_max(),
            TRANSFER_BUFFER_SIZE - STARTING_OFFSET
        );

        // Freeing twice is harmless.
        fixture.free();
        let destroyed = fixture.destroyed_count();
        fixture.free();
        assert_eq!(fixture.destroyed_count(), destroyed);
    }

    #[test]
    fn too_large_allocation() {
        let fixture = basic_fixture();
        // An allocation larger than the maximum fails.
        assert!(fixture.alloc(TRANSFER_BUFFER_SIZE + 1).is_none());
        // AllocUpTo gives the maximum.
        let data = fixture
            .alloc_up_to(TRANSFER_BUFFER_SIZE + 1)
            .expect("allocation");
        assert_eq!(TRANSFER_BUFFER_SIZE - STARTING_OFFSET, data.size);
        fixture.free_pending(data, 1);
    }

    #[test]
    fn memory_alignment_after_zero_allocation() {
        let fixture = basic_fixture();
        let data = fixture.alloc(0).expect("zero-size block");
        assert_eq!(data.size, 0);
        assert_eq!(data.offset % ALIGNMENT, 0);
        let token = fixture.insert_token();
        fixture.free_pending(data, token);

        // The next block is aligned too.
        let data = fixture.alloc(4).expect("four bytes");
        assert_eq!(data.offset % ALIGNMENT, 0);
        let token = fixture.insert_token();
        fixture.free_pending(data, token);
    }

    #[test]
    fn scoped_transfer_buffer() {
        let fixture = basic_fixture();
        let scoped =
            ScopedTransferBufferPtr::new(1, fixture.helper.clone(), fixture.dyn_transfer());
        assert_eq!(scoped.size(), 1);
        let c = scoped.offset();
        assert!(!scoped.belongs_to_buffer(c.wrapping_sub(1)));
        assert!(scoped.belongs_to_buffer(c));
        assert!(!scoped.belongs_to_buffer(c + 1));
    }

    #[test]
    fn multiple_allocs_and_frees() {
        // An arbitrary size, which is aligned so that no padding is needed.
        const ARBITRARY_SIZE: u32 = 16;
        let fixture = basic_fixture();
        let original_free_size = fixture.free_size();
        let tb = fixture.transfer.clone();
        assert_eq!(tb.borrow().get_size(), original_free_size);
        assert_eq!(
            tb.borrow_mut().get_fragmented_free_size(),
            original_free_size
        );

        let data1 = fixture.alloc(ARBITRARY_SIZE).expect("block 1");
        assert_eq!(tb.borrow().get_size(), original_free_size);
        assert_eq!(fixture.free_size(), original_free_size - ARBITRARY_SIZE);
        assert_eq!(
            tb.borrow_mut().get_fragmented_free_size(),
            original_free_size - ARBITRARY_SIZE
        );

        let data2 = fixture.alloc(ARBITRARY_SIZE).expect("block 2");
        assert_eq!(fixture.free_size(), original_free_size - ARBITRARY_SIZE * 2);
        let data3 = fixture.alloc(ARBITRARY_SIZE).expect("block 3");
        assert_eq!(fixture.free_size(), original_free_size - ARBITRARY_SIZE * 3);
        assert_eq!(
            tb.borrow_mut().get_fragmented_free_size(),
            original_free_size - ARBITRARY_SIZE * 3
        );

        // Generate tokens in order, but submit them out of order.
        let token1 = fixture.insert_token();
        let token2 = fixture.insert_token();
        let token3 = fixture.insert_token();
        let token4 = fixture.insert_token();

        // Freeing the last block leaves a hole, which is not visible.
        fixture.free_pending(data3, token3);
        assert_eq!(tb.borrow().get_size(), original_free_size);
        assert_eq!(fixture.free_size(), original_free_size - ARBITRARY_SIZE * 3);
        assert_eq!(
            tb.borrow_mut().get_fragmented_free_size(),
            original_free_size - ARBITRARY_SIZE * 3
        );

        // Freeing the first block: the free size is unchanged, but the fragmented
        // free size grows, since the in-use offset has moved past it.
        fixture.free_pending(data1, token1);
        assert_eq!(fixture.free_size(), original_free_size - ARBITRARY_SIZE * 3);
        assert_eq!(
            tb.borrow_mut().get_fragmented_free_size(),
            original_free_size - ARBITRARY_SIZE * 2
        );

        // A fourth block leaves the state: Freed, Used, Freed, Used.
        let data4 = fixture.alloc(ARBITRARY_SIZE).expect("block 4");
        assert_eq!(tb.borrow().get_size(), original_free_size);
        assert_eq!(fixture.free_size(), original_free_size - ARBITRARY_SIZE * 4);
        assert_eq!(
            tb.borrow_mut().get_fragmented_free_size(),
            original_free_size - ARBITRARY_SIZE * 3
        );

        // Freeing the second and fourth blocks makes everything free.
        fixture.free_pending(data4, token4);
        fixture.free_pending(data2, token2);
        assert_eq!(tb.borrow().get_size(), original_free_size);
        assert_eq!(fixture.free_size(), original_free_size);
        assert_eq!(
            tb.borrow_mut().get_fragmented_free_size(),
            original_free_size
        );
    }

    #[test]
    fn expand_with_small_allocations() {
        let fixture = expand_fixture();
        let token = fixture.insert_token();
        assert!(!fixture.helper.borrow_mut().has_token_passed(token as i32));

        // It starts at the starting size.
        assert_eq!(fixture.current_max(), START_SIZE - STARTING_OFFSET);

        // Fill the free space.
        let free = fixture.free_size();
        let data = fixture.alloc_up_to(free).expect("fill");
        fixture.free_pending(data, token);

        // One more byte forces an expansion to twice the size.
        let data = fixture.alloc_up_to(1).expect("one byte");
        assert_eq!(data.size, 1);
        assert_eq!(
            fixture.created().last().map(|c| c.size),
            Some(START_SIZE * 2)
        );
        fixture.free_pending(data, token);

        // Fill and expand again.
        let free = fixture.free_size();
        let data = fixture.alloc_up_to(free).expect("fill");
        fixture.free_pending(data, token);
        let data = fixture.alloc_up_to(1).expect("one byte");
        assert_eq!(data.size, 1);
        assert_eq!(
            fixture.created().last().map(|c| c.size),
            Some(START_SIZE * 4)
        );
        fixture.free_pending(data, token);

        // At the maximum size, there is no expansion. The buffer must flush.
        let free = fixture.free_size();
        let data = fixture.alloc_up_to(free).expect("fill");
        fixture.free_pending(data, token);
        let flushes = fixture.shared.borrow().flushes;
        let data = fixture.alloc_up_to(1).expect("one byte");
        assert_eq!(data.size, 1);
        assert!(fixture.shared.borrow().flushes > flushes);
        fixture.free_pending(data, token);
        assert_eq!(fixture.current_max(), MAX_SIZE - STARTING_OFFSET);
    }

    #[test]
    fn no_expand_with_in_use_allocation() {
        let fixture = expand_fixture();
        let token = fixture.insert_token();
        assert!(!fixture.helper.borrow_mut().has_token_passed(token as i32));
        assert_eq!(fixture.current_max(), START_SIZE - STARTING_OFFSET);

        // Fill the free space in two blocks.
        let free = fixture.free_size();
        let block_size_1 = free / 2;
        let block_size_2 = free - block_size_1;
        let block1 = fixture.alloc_up_to(block_size_1).expect("block 1");
        assert_eq!(block_size_1, block1.size);
        let block2 = fixture.alloc_up_to(block_size_2).expect("block 2");
        assert_eq!(block_size_2, block2.size);
        fixture.free_pending(block1, token);

        assert_eq!(fixture.free_size(), 0);

        // The buffer has blocks in use, so it must not expand.
        let block3 = fixture.alloc_up_to(1).expect("block 3");
        assert_eq!(1, block3.size);
        fixture.free_pending(block3, token);
        fixture.free_pending(block2, token);

        assert_eq!(fixture.current_max(), START_SIZE - STARTING_OFFSET);
    }

    #[test]
    fn expand_with_large_allocations() {
        let fixture = expand_fixture();
        let token = fixture.insert_token();
        assert!(!fixture.helper.borrow_mut().has_token_passed(token as i32));
        assert_eq!(fixture.current_max(), START_SIZE - STARTING_OFFSET);

        // One byte more than the free space forces an expansion.
        let request = fixture.free_size() + 1;
        let data = fixture.alloc_up_to(request).expect("expanded");
        assert_eq!(
            fixture.created().last().map(|c| c.size),
            Some(START_SIZE * 2)
        );
        fixture.free_pending(data, token);

        // Expand again.
        let size_requested = fixture.free_size() + 1;
        let data = fixture.alloc_up_to(size_requested).expect("expanded again");
        assert_eq!(size_requested, data.size);
        assert_eq!(
            fixture.created().last().map(|c| c.size),
            Some(START_SIZE * 4)
        );
        fixture.free_pending(data, token);

        // At the maximum, the allocation is cut short.
        let size_requested = fixture.current_max() + 1;
        let data = fixture.alloc_up_to(size_requested).expect("cut short");
        assert!(data.size < size_requested);
        fixture.free_pending(data, token);
        assert_eq!(fixture.current_max(), MAX_SIZE - STARTING_OFFSET);
    }

    #[test]
    fn shrink_ring_buffer() {
        let fixture = expand_fixture();
        let token = fixture.insert_token();
        // All allocations are freed at once in this test.
        fixture.shared.borrow_mut().token = token as i32;
        assert!(fixture.helper.borrow_mut().has_token_passed(token as i32));

        // Expand the ring buffer to the maximum size.
        let data = fixture
            .alloc(MAX_SIZE - STARTING_OFFSET)
            .expect("maximum allocation");
        assert_eq!(fixture.created().last().map(|c| c.size), Some(MAX_SIZE));
        fixture.free_pending(data, token);

        // Allocations below the threshold do not shrink the buffer.
        let mut allocated = MAX_SIZE - STARTING_OFFSET;
        while allocated < (START_SIZE + STARTING_OFFSET) * TransferBuffer::SHRINK_THRESHOLD {
            let data = fixture.alloc(START_SIZE).expect("small allocation");
            fixture.free_pending(data, token);
            allocated += START_SIZE;
        }
        let created = fixture.created().len();

        // The next allocation trips the threshold and shrinks the buffer.
        let data = fixture.alloc(1).expect("one byte");
        fixture.free_pending(data, token);
        assert!(fixture.created().len() > created);
        assert_eq!(
            fixture.created().last().map(|c| c.size),
            Some(START_SIZE * 2)
        );
    }

    #[test]
    fn shrink_ring_buffer_large_high_water_mark() {
        const LARGE_MAX: u32 = 64 * 1024 * 1024;
        const LARGE_ALLOC: u32 = 36 * 1024 * 1024;
        let fixture = Fixture::new();
        let token = fixture.insert_token();
        fixture.shared.borrow_mut().token = token as i32;
        assert!(fixture.helper.borrow_mut().has_token_passed(token as i32));

        assert!(fixture.initialize(START_SIZE, STARTING_OFFSET, MIN_SIZE, LARGE_MAX));

        // Expand to 64 MiB with one 36 MiB allocation.
        let data = fixture.alloc_up_to(LARGE_ALLOC).expect("large");
        assert_eq!(data.size, LARGE_ALLOC);
        fixture.free_pending(data, token);
        assert_eq!(fixture.created().last().map(|c| c.size), Some(LARGE_MAX));

        // The 64-bit product does not wrap, so the allocations do not shrink the
        // buffer before the threshold is reached.
        for _ in 0..TransferBuffer::SHRINK_THRESHOLD {
            let data = fixture.alloc_up_to(LARGE_ALLOC).expect("large");
            assert_eq!(data.size, LARGE_ALLOC);
            fixture.free_pending(data, token);
        }
        let created = fixture.created().len();
        let mut allocated: u64 = 0;
        while allocated
            <= u64::from((START_SIZE + STARTING_OFFSET) * TransferBuffer::SHRINK_THRESHOLD)
        {
            let data = fixture.alloc(START_SIZE).expect("small");
            fixture.free_pending(data, token);
            allocated += u64::from(START_SIZE);
        }
        assert_eq!(fixture.created().len(), created);

        let data = fixture.alloc(1).expect("one byte");
        fixture.free_pending(data, token);
        assert_eq!(
            fixture.created().last().map(|c| c.size),
            Some(START_SIZE * 2)
        );
    }

    #[test]
    fn oversized_alloc_clamps_high_water_mark() {
        let fixture = expand_fixture();
        let token = fixture.insert_token();
        fixture.shared.borrow_mut().token = token as i32;
        assert!(fixture.helper.borrow_mut().has_token_passed(token as i32));

        // A size near UINT32_MAX must not wrap the high water mark.
        let data = fixture.alloc_up_to(0xFFFF_FFC2).expect("clamped");
        assert_eq!(MAX_SIZE - STARTING_OFFSET, data.size);
        fixture.free_pending(data, token);

        // An exact allocation this size fails, and the high water mark stays
        // clamped to the maximum.
        assert!(fixture.alloc(0xD000_0000).is_none());
        let mut allocated = MAX_SIZE - STARTING_OFFSET;
        while allocated <= MAX_SIZE * TransferBuffer::SHRINK_THRESHOLD {
            let data = fixture.alloc(START_SIZE).expect("small");
            fixture.free_pending(data, token);
            allocated += START_SIZE;
        }
        let mut allocated: u64 = 0;
        while allocated
            <= u64::from((START_SIZE + STARTING_OFFSET) * TransferBuffer::SHRINK_THRESHOLD)
        {
            let data = fixture.alloc(START_SIZE).expect("small");
            fixture.free_pending(data, token);
            allocated += u64::from(START_SIZE);
        }
        let data = fixture.alloc(1).expect("one byte");
        fixture.free_pending(data, token);
        assert_eq!(
            fixture.created().last().map(|c| c.size),
            Some(START_SIZE * 2)
        );
    }

    #[test]
    fn contract() {
        let fixture = expand_fixture();
        assert_eq!(fixture.current_max(), START_SIZE - STARTING_OFFSET);
        fixture.free();
        assert!(!fixture.transfer.borrow().have_buffer());

        // The first request for the start size fails, so the minimum is tried.
        fixture.shared.borrow_mut().fail_sizes.push(START_SIZE);
        let size1 = 256 - STARTING_OFFSET;
        let size2 = 128 - STARTING_OFFSET;
        let data = fixture.alloc_up_to(size1).expect("contracted");
        assert_eq!(size2, data.size);
        assert_eq!(size2, fixture.current_max());
        fixture.free_pending(data, 1);

        fixture.free();
        assert!(!fixture.transfer.borrow().have_buffer());
        let data = fixture.alloc_up_to(size1).expect("contracted again");
        assert_eq!(size2, data.size);
        assert_eq!(size2, fixture.current_max());
        fixture.free_pending(data, 1);
    }

    #[test]
    fn out_of_memory() {
        let fixture = expand_fixture();
        fixture.free();
        assert!(!fixture.transfer.borrow().have_buffer());

        // Every request fails. Only the last, minimum size request may lose the
        // context.
        {
            let mut shared = fixture.shared.borrow_mut();
            shared
                .fail_sizes
                .extend([START_SIZE * 2, START_SIZE, MIN_SIZE]);
        }
        let before = fixture.created().len();
        let size1 = 512 - STARTING_OFFSET;
        assert!(fixture.alloc_up_to(size1).is_none());
        let created = fixture.created();
        let attempts: Vec<Created> = created[before..].to_vec();
        assert_eq!(
            attempts,
            vec![
                Created {
                    size: START_SIZE * 2,
                    alignment: ALIGNMENT,
                    option: TransferBufferAllocationOption::ReturnNullOnOOM,
                },
                Created {
                    size: START_SIZE,
                    alignment: ALIGNMENT,
                    option: TransferBufferAllocationOption::ReturnNullOnOOM,
                },
                Created {
                    size: MIN_SIZE,
                    alignment: ALIGNMENT,
                    option: TransferBufferAllocationOption::LoseContextOnOOM,
                },
            ]
        );
        assert!(!fixture.transfer.borrow().have_buffer());
    }

    #[test]
    fn reallocs_to_default() {
        let fixture = expand_fixture();
        fixture.free();
        assert!(!fixture.transfer.borrow().have_buffer());
        assert_eq!(
            fixture.transfer.borrow_mut().get_shm_id(),
            FIRST_TRANSFER_ID
        );
        assert!(fixture.transfer.borrow().have_buffer());
        assert_eq!(fixture.created().last().map(|c| c.size), Some(START_SIZE));
        assert_eq!(fixture.current_max(), START_SIZE - STARTING_OFFSET);
    }

    #[test]
    fn shrink() {
        let fixture = expand_fixture();
        let alloc_size = fixture.free_size();
        assert_eq!(START_SIZE - STARTING_OFFSET, alloc_size);
        let data = fixture.alloc_up_to(alloc_size).expect("all");
        assert_eq!(alloc_size, data.size);
        assert!(alloc_size > 0);
        assert_eq!(0, fixture.free_size());

        // Shrink once.
        let shrink_size1 = 64;
        assert!(shrink_size1 < alloc_size);
        fixture
            .transfer
            .borrow_mut()
            .shrink_last_block(shrink_size1 - ALIGNMENT + 1);
        assert_eq!(alloc_size - shrink_size1, fixture.free_size());

        // Shrink again.
        let shrink_size2 = 32;
        assert!(shrink_size2 < shrink_size1);
        fixture
            .transfer
            .borrow_mut()
            .shrink_last_block(shrink_size2);
        assert_eq!(alloc_size - shrink_size2, fixture.free_size());

        // Shrink to zero: the minimum is the alignment.
        fixture.transfer.borrow_mut().shrink_last_block(0);
        assert_eq!(alloc_size - ALIGNMENT, fixture.free_size());
        fixture.free_pending(data, 1);
    }

    #[test]
    #[should_panic(expected = "outstanding_result_pointer")]
    fn resize_during_scoped_result_ptr() {
        let fixture = basic_fixture();
        let _ptr: ScopedResultPtr<i32> = ScopedResultPtr::new(fixture.dyn_transfer());
        // Allocating just enough to force a resize while a result is out.
        let free = fixture.free_size();
        let _ = fixture.alloc_up_to(free + 1);
    }

    #[test]
    #[should_panic(expected = "outstanding_result_pointer")]
    fn alloc_during_scoped_result_ptr() {
        let fixture = basic_fixture();
        let _ptr: ScopedResultPtr<i32> = ScopedResultPtr::new(fixture.dyn_transfer());
        let free = fixture.free_size();
        let _ = fixture.alloc_up_to(free + 1);
    }

    #[test]
    #[should_panic(expected = "outstanding_result_pointer")]
    fn two_scoped_result_ptrs() {
        let fixture = basic_fixture();
        let _ptr: ScopedResultPtr<i32> = ScopedResultPtr::new(fixture.dyn_transfer());
        let _second: ScopedResultPtr<i32> = ScopedResultPtr::new(fixture.dyn_transfer());
    }

    #[test]
    fn scoped_result_ptr_reads_and_writes_the_start_of_the_buffer() {
        let fixture = basic_fixture();
        let ptr: ScopedResultPtr<u32> = ScopedResultPtr::new(fixture.dyn_transfer());
        assert!(ptr.is_valid());
        assert_eq!(ptr.offset(), 0);
        assert!(ptr.write_bytes(0, &7u32.to_ne_bytes()));
        assert_eq!(ptr.read_bytes(0, 4), Some(7u32.to_ne_bytes().to_vec()));
    }

    #[test]
    fn scoped_array_round_trips_elements() {
        let fixture = basic_fixture();
        let array: ScopedTransferBufferArray<u32> =
            ScopedTransferBufferArray::new(4, fixture.helper.clone(), fixture.dyn_transfer());
        assert_eq!(array.num_elements(), 4);
        assert!(array.write_elements(1, &[10, 20]));
        assert_eq!(
            array.ptr().read_bytes(4, 4),
            Some(10u32.to_ne_bytes().to_vec())
        );
        assert_eq!(
            array.ptr().read_bytes(8, 4),
            Some(20u32.to_ne_bytes().to_vec())
        );
        assert!(!array.write_elements(3, &[1, 2]));
    }

    #[test]
    fn scoped_ptr_release_inserts_a_token_and_discard_does_not() {
        let fixture = basic_fixture();
        let mut ptr =
            ScopedTransferBufferPtr::new(16, fixture.helper.clone(), fixture.dyn_transfer());
        let before = fixture.helper.borrow().get_put_offset_for_test();
        ptr.release();
        assert!(!ptr.valid());
        assert!(fixture.helper.borrow().get_put_offset_for_test() > before);

        let mut ptr =
            ScopedTransferBufferPtr::new(16, fixture.helper.clone(), fixture.dyn_transfer());
        let before = fixture.helper.borrow().get_put_offset_for_test();
        ptr.discard();
        assert!(!ptr.valid());
        assert_eq!(fixture.helper.borrow().get_put_offset_for_test(), before);
    }

    #[test]
    fn scoped_ptr_shrink_keeps_the_start() {
        let fixture = basic_fixture();
        let mut ptr =
            ScopedTransferBufferPtr::new(64, fixture.helper.clone(), fixture.dyn_transfer());
        let start = ptr.offset();
        ptr.shrink(32);
        assert_eq!(ptr.size(), 32);
        assert_eq!(ptr.offset(), start);
        // A larger size does nothing.
        ptr.shrink(128);
        assert_eq!(ptr.size(), 32);
    }

    #[test]
    fn compute_pot_size_is_capped() {
        assert_eq!(compute_pot_size(0), 0);
        assert_eq!(compute_pot_size(1), 1);
        assert_eq!(compute_pot_size(3), 4);
        assert_eq!(compute_pot_size(1 << 31), 1 << 31);
        assert_eq!(compute_pot_size(u32::MAX), 1 << 31);
    }
}
