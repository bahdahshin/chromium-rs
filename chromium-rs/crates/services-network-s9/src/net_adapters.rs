// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/net_adapters.h` and
//! `services/network/public/cpp/net_adapters.cc`.
//!
//! The adapters move bytes between a Mojo data pipe and the net stack. The
//! data pipe is not in this crate. Its two-phase operations are taken as the
//! traits [`DataPipeProducerHandle`] (defined here) and
//! `services_network_s4::data_pipe_to_source_stream::DataPipeConsumerHandle`,
//! which the caller implements for the real pipe.
//!
//! Differences from the C++:
//!
//! - `BeginWriteData` gives a span of the pipe's memory in C++. Here the
//!   writer keeps its own bytes, and [`DataPipeProducerHandle::end_write_data`]
//!   receives the bytes that are committed. Its length is `num_bytes`.
//! - `NetToMojoIOBuffer::span` is empty. A borrowed slice cannot be handed out
//!   of the `RefCell` that holds the bytes without `unsafe`. Net code writes
//!   with `IOBuffer::fill`, and `size` gives the size of the buffer.
//! - `MojoToNetIOBuffer` keeps a copy of the bytes it was given, because
//!   `BeginReadData` returns a borrow of the pipe.
//! - The C++ `base::FeatureList::IsEnabled` is read from the `FeatureList`
//!   that the caller passes to [`begin_write`].
//! - The C++ `WeakPtr` of a `StagingBufferPool` is a `Weak`, and the pool is
//!   held in an `Rc`.
//! - `StagingBufferPool` and `StagingBuffer` are module items here, not nested
//!   in `NetToMojoPendingBuffer`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use net_base_s4::io_buffer::{IOBuffer, WrappedIOBuffer};
use services_network_s4::data_pipe_to_source_stream::{DataPipeConsumerHandle, MojoResult};
use services_network_s6::features::STAGE_NET_TO_MOJO_BUFFER;

/// `kMaxBufSize` of `net_adapters.cc`: the largest write that is begun at once.
const MAX_BUF_SIZE: usize = 64 * 1024;

/// The two-phase write API of a Mojo data pipe producer. The caller implements
/// it for the real pipe.
pub trait DataPipeProducerHandle {
    /// `BeginWriteData(kMaxBufSize, ...)` with `max_bytes` as the limit.
    ///
    /// On success, returns the size of the region that the write may fill. It
    /// is at most `max_bytes`. Otherwise returns [`MojoResult::ShouldWait`] or
    /// [`MojoResult::FailedPrecondition`].
    fn begin_write_data(&mut self, max_bytes: usize) -> Result<usize, MojoResult>;

    /// `EndWriteData(bytes.len())`. Commits `bytes`, the first bytes of the
    /// region that the last [`begin_write_data`](Self::begin_write_data)
    /// started. An empty slice ends the write with 0 bytes.
    fn end_write_data(&mut self, bytes: &[u8]);
}

/// A buffer that staged writes use. The bytes are copied into the pipe when a
/// write completes.
#[derive(Debug)]
pub struct StagingBuffer {
    bytes: RefCell<Vec<u8>>,
}

impl StagingBuffer {
    /// `StagingBuffer(size)`: a buffer of `size` zero bytes.
    pub fn new(size: usize) -> Rc<Self> {
        Rc::new(Self {
            bytes: RefCell::new(vec![0; size]),
        })
    }

    /// The size of the buffer.
    pub fn size(&self) -> usize {
        self.bytes.borrow().len()
    }

    /// `span()`, as a copy of all the bytes of the buffer.
    pub fn bytes(&self) -> Vec<u8> {
        self.bytes.borrow().clone()
    }

    /// Copies `data` to `offset`. Returns false, and copies nothing, if the
    /// data does not fit.
    fn write_at(&self, offset: usize, data: &[u8]) -> bool {
        let mut bytes = self.bytes.borrow_mut();
        let Some(end) = offset.checked_add(data.len()) else {
            return false;
        };
        match bytes.get_mut(offset..end) {
            Some(dest) => {
                dest.copy_from_slice(data);
                true
            }
            None => false,
        }
    }

    /// The first `count` bytes. A count past the end gives all of them.
    fn copy_prefix(&self, count: usize) -> Vec<u8> {
        let bytes = self.bytes.borrow();
        bytes.get(..count).unwrap_or(&bytes).to_vec()
    }
}

/// `NetToMojoPendingBuffer::StagingBufferPool`: a single slot that recycles a
/// uniquely owned [`StagingBuffer`] across sequential writes.
#[derive(Debug, Default)]
pub struct StagingBufferPool {
    buffer: RefCell<Option<Rc<StagingBuffer>>>,
}

impl StagingBufferPool {
    /// The constructor. The pool is shared, so a pending write can refer to it
    /// with a `Weak`.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// `Reset()`: drops the cached buffer.
    pub fn reset(&self) {
        let old = self.buffer.borrow_mut().take();
        drop(old);
    }

    /// `HasBufferForTesting()`.
    pub fn has_buffer_for_testing(&self) -> bool {
        self.buffer.borrow().is_some()
    }

    /// `GetWeakPtr()`: a weak reference for a pending write to keep.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `Take(min_size)`: returns the cached buffer if it is at least `min_size`
    /// bytes. A smaller buffer is dropped, and nothing is returned.
    ///
    /// # Panics
    ///
    /// Panics if the cached buffer has another owner, as `CHECK(HasOneRef())`
    /// does in C++.
    fn take(&self, min_size: usize) -> Option<Rc<StagingBuffer>> {
        let buffer = self.buffer.borrow_mut().take()?;
        assert!(
            Rc::strong_count(&buffer) == 1,
            "CHECK failed: the cached staging buffer is in use"
        );
        if buffer.size() >= min_size {
            Some(buffer)
        } else {
            None
        }
    }

    /// `PutIfUniquelyOwned(buffer)`: caches `buffer` if nothing else holds it.
    fn put_if_uniquely_owned(&self, buffer: Rc<StagingBuffer>) {
        if Rc::strong_count(&buffer) == 1 {
            *self.buffer.borrow_mut() = Some(buffer);
        }
    }
}

/// `NetToMojoPendingBuffer`: the Mojo side of a net to Mojo copy.
///
/// A write is either staged in a [`StagingBuffer`] and copied to the pipe in
/// [`complete`](Self::complete), or written to the buffer of the pipe directly.
/// Dropping the buffer without completing it ends the write with 0 bytes.
pub struct NetToMojoPendingBuffer {
    /// `handle_`. Taken back by `complete`.
    handle: RefCell<Option<Box<dyn DataPipeProducerHandle>>>,
    /// `staging_buffer_`: set when the write is staged.
    staging_buffer: RefCell<Option<Rc<StagingBuffer>>>,
    /// The bytes of an unstaged write. They stand for the mapping of the pipe.
    direct: RefCell<Vec<u8>>,
    /// The size of the write, `buffer_.size()`.
    size: usize,
    /// `buffer_pool_`: the pool that a staged buffer goes back to.
    buffer_pool: Option<Weak<StagingBufferPool>>,
}

impl NetToMojoPendingBuffer {
    /// `NetToMojoPendingBuffer(handle, mojo_buffer, staging_buffer, buffer_pool)`.
    fn new(
        handle: Box<dyn DataPipeProducerHandle>,
        size: usize,
        staging_buffer: Option<Rc<StagingBuffer>>,
        buffer_pool: Option<Weak<StagingBufferPool>>,
    ) -> Rc<Self> {
        let direct = if staging_buffer.is_some() {
            Vec::new()
        } else {
            vec![0; size]
        };
        Rc::new(Self {
            handle: RefCell::new(Some(handle)),
            staging_buffer: RefCell::new(staging_buffer),
            direct: RefCell::new(direct),
            size,
            buffer_pool,
        })
    }

    /// The size of the write, `size()`.
    pub fn size(&self) -> u32 {
        // The size is at most `MAX_BUF_SIZE`, so the cast cannot truncate.
        self.size as u32
    }

    /// Copies `data` to the start of the write. Returns false, and copies
    /// nothing, if `data` is longer than the write.
    pub fn write_prefix(&self, data: &[u8]) -> bool {
        self.write_at(0, data)
    }

    /// The bytes of the write, `size()` of them.
    pub fn bytes(&self) -> Vec<u8> {
        self.copy_prefix(self.size)
    }

    /// `staging_buffer()`: the staging buffer of a staged write, if any.
    fn staging_buffer(&self) -> Option<Rc<StagingBuffer>> {
        self.staging_buffer.borrow().clone()
    }

    /// An identity of the bytes of the write. Two writes that share a staging
    /// buffer have the same value.
    #[cfg(test)]
    pub(crate) fn buffer_address(&self) -> usize {
        match self.staging_buffer.borrow().as_ref() {
            Some(staging) => Rc::as_ptr(staging) as usize,
            None => std::ptr::from_ref(self) as usize,
        }
    }

    /// Copies `data` to `offset` of the write.
    fn write_at(&self, offset: usize, data: &[u8]) -> bool {
        let Some(end) = offset.checked_add(data.len()) else {
            return false;
        };
        if end > self.size {
            return false;
        }
        match self.staging_buffer.borrow().as_ref() {
            Some(staging) => staging.write_at(offset, data),
            None => {
                let mut direct = self.direct.borrow_mut();
                match direct.get_mut(offset..end) {
                    Some(dest) => {
                        dest.copy_from_slice(data);
                        true
                    }
                    None => false,
                }
            }
        }
    }

    /// The first `count` bytes of the write.
    fn copy_prefix(&self, count: usize) -> Vec<u8> {
        let count = count.min(self.size);
        match self.staging_buffer.borrow().as_ref() {
            Some(staging) => staging.copy_prefix(count),
            None => {
                let direct = self.direct.borrow();
                direct.get(..count).unwrap_or(&direct).to_vec()
            }
        }
    }

    /// `Complete(num_bytes)`: commits the first `num_bytes` bytes of the write,
    /// returns the staging buffer to the pool if it is uniquely owned, and
    /// gives the pipe back to the caller.
    ///
    /// # Panics
    ///
    /// Panics if `num_bytes` is larger than the write, or if the pipe has
    /// already been given back, as the `CHECK`s of C++ do.
    pub fn complete(&self, num_bytes: u32) -> Box<dyn DataPipeProducerHandle> {
        let count = num_bytes as usize;
        assert!(count <= self.size, "CHECK failed: num_bytes <= size");
        let taken = self.handle.borrow_mut().take();
        let Some(mut handle) = taken else {
            panic!("CHECK failed: the pending write has no pipe handle");
        };
        let bytes = self.copy_prefix(count);
        handle.end_write_data(&bytes);

        let staging = self.staging_buffer.borrow_mut().take();
        if let Some(staging) = staging {
            match self.buffer_pool.as_ref().and_then(Weak::upgrade) {
                Some(pool) => pool.put_if_uniquely_owned(staging),
                None => drop(staging),
            }
        }
        handle
    }
}

impl Drop for NetToMojoPendingBuffer {
    fn drop(&mut self) {
        // The C++ destructor ends a write that was not completed with 0 bytes.
        if let Some(handle) = self.handle.get_mut().as_mut() {
            handle.end_write_data(&[]);
        }
    }
}

/// `NetToMojoPendingBuffer::BeginWrite`: starts a two-phase write on `handle`.
///
/// On success, returns [`MojoResult::Ok`]. The pipe moves from `handle` into
/// the new pending buffer, which is placed into `pending`. If `buffer_pool` is
/// given, a cached staging buffer of enough size is reused, and
/// [`NetToMojoPendingBuffer::complete`] returns the staging buffer to the pool
/// if it is uniquely owned. The staging is used only when
/// `STAGE_NET_TO_MOJO_BUFFER` is enabled in `features`.
///
/// On failure, `handle` is unchanged, and `pending` is set to `None`.
///
/// If `handle` is `None`, this returns [`MojoResult::FailedPrecondition`].
pub fn begin_write(
    handle: &mut Option<Box<dyn DataPipeProducerHandle>>,
    pending: &mut Option<Rc<NetToMojoPendingBuffer>>,
    buffer_pool: Option<&Rc<StagingBufferPool>>,
    features: &FeatureList,
) -> MojoResult {
    *pending = None;
    let Some(producer) = handle.as_mut() else {
        return MojoResult::FailedPrecondition;
    };
    let size = match producer.begin_write_data(MAX_BUF_SIZE) {
        Ok(size) => size.min(MAX_BUF_SIZE),
        Err(result) => return result,
    };

    let (staging, buffer_pool_weak) = if features.is_enabled(&STAGE_NET_TO_MOJO_BUFFER) {
        let weak = buffer_pool.map(|pool| pool.get_weak_ptr());
        let staging = buffer_pool
            .and_then(|pool| pool.take(size))
            .unwrap_or_else(|| StagingBuffer::new(size));
        (Some(staging), weak)
    } else {
        (None, None)
    };

    let Some(owned) = handle.take() else {
        return MojoResult::FailedPrecondition;
    };
    *pending = Some(NetToMojoPendingBuffer::new(
        owned,
        size,
        staging,
        buffer_pool_weak,
    ));
    MojoResult::Ok
}

/// `NetToMojoIOBuffer`: the net side of a net to Mojo copy. Net code writes the
/// data it reads into it with [`IOBuffer::fill`].
///
/// A staged write is held through its staging buffer, so the pending buffer
/// can be dropped while this buffer is alive. An unstaged write is held
/// through the pending buffer.
pub struct NetToMojoIOBuffer {
    /// The staging buffer of a staged write. Set exactly when `pending` is not.
    staging: Option<Rc<StagingBuffer>>,
    /// The pending buffer of an unstaged write.
    pending: Option<Rc<NetToMojoPendingBuffer>>,
    /// Where the view starts in the write.
    offset: usize,
    /// The number of bytes in the view.
    size: usize,
}

impl NetToMojoIOBuffer {
    /// The constructor. The view starts `offset` bytes into the write. An
    /// offset past the end gives an empty view.
    pub fn new(pending_buffer: Rc<NetToMojoPendingBuffer>, offset: usize) -> Self {
        let size = pending_buffer.size.saturating_sub(offset);
        let staging = pending_buffer.staging_buffer();
        match staging {
            Some(staging) => Self {
                staging: Some(staging),
                pending: None,
                offset,
                size,
            },
            None => Self {
                staging: None,
                pending: Some(pending_buffer),
                offset,
                size,
            },
        }
    }

    /// The bytes of the view, copied.
    pub fn bytes(&self) -> Vec<u8> {
        match (&self.staging, &self.pending) {
            (Some(staging), _) => staging
                .copy_prefix(self.offset + self.size)
                .get(self.offset..)
                .unwrap_or_default()
                .to_vec(),
            (None, Some(pending)) => pending
                .copy_prefix(self.offset + self.size)
                .get(self.offset..)
                .unwrap_or_default()
                .to_vec(),
            (None, None) => Vec::new(),
        }
    }

    /// The identity of the bytes that the view writes to. See
    /// [`NetToMojoPendingBuffer::buffer_address`].
    #[cfg(test)]
    pub(crate) fn buffer_address(&self) -> usize {
        match (&self.staging, &self.pending) {
            (Some(staging), _) => Rc::as_ptr(staging) as usize,
            (None, Some(pending)) => pending.buffer_address(),
            (None, None) => 0,
        }
    }

    fn write(&self, data: &[u8]) -> bool {
        if data.len() > self.size {
            return false;
        }
        match (&self.staging, &self.pending) {
            (Some(staging), _) => staging.write_at(self.offset, data),
            (None, Some(pending)) => pending.write_at(self.offset, data),
            (None, None) => false,
        }
    }
}

impl IOBuffer for NetToMojoIOBuffer {
    /// Empty. See the module comment.
    fn span(&self) -> &[u8] {
        &[]
    }

    fn size(&self) -> i32 {
        i32::try_from(self.size).unwrap_or(i32::MAX)
    }

    fn fill(&self, data: &[u8]) -> bool {
        self.write(data)
    }
}

/// `MojoToNetPendingBuffer`: the Mojo side of a Mojo to net copy. The data is
/// read from the pipe and given to the net stack.
pub struct MojoToNetPendingBuffer {
    /// `handle_`. Taken back by `release_handle`.
    handle: RefCell<Option<Box<dyn DataPipeConsumerHandle>>>,
    /// `buffer_`. A copy of the bytes that the pipe gave. Empty once the read
    /// is complete.
    buffer: RefCell<Vec<u8>>,
}

impl MojoToNetPendingBuffer {
    /// `MojoToNetPendingBuffer(handle, buffer)`.
    fn new(handle: Box<dyn DataPipeConsumerHandle>, buffer: Vec<u8>) -> Rc<Self> {
        Rc::new(Self {
            handle: RefCell::new(Some(handle)),
            buffer: RefCell::new(buffer),
        })
    }

    /// `BeginRead`: starts a two-phase read on `handle`.
    ///
    /// On success, returns [`MojoResult::Ok`]. The pipe moves from `handle`
    /// into the new pending buffer, which is placed into `pending`. On failure,
    /// `handle` is unchanged, and `pending` is set to `None`.
    pub fn begin_read(
        handle: &mut Option<Box<dyn DataPipeConsumerHandle>>,
        pending: &mut Option<Rc<MojoToNetPendingBuffer>>,
    ) -> MojoResult {
        *pending = None;
        let Some(mut consumer) = handle.take() else {
            return MojoResult::FailedPrecondition;
        };
        let read = consumer.begin_read_data().map(<[u8]>::to_vec);
        match read {
            Ok(bytes) => {
                *pending = Some(Self::new(consumer, bytes));
                MojoResult::Ok
            }
            Err(result) => {
                *handle = Some(consumer);
                result
            }
        }
    }

    /// `CompleteRead(num_bytes)`: ends the read with the number of bytes that
    /// net actually used. Net may use fewer bytes than the pipe gave.
    pub fn complete_read(&self, num_bytes: u32) {
        if let Some(handle) = self.handle.borrow_mut().as_mut() {
            handle.end_read_data(num_bytes as usize);
        }
        self.buffer.borrow_mut().clear();
    }

    /// `ReleaseHandle()`: gives the pipe back. The read must be complete.
    pub fn release_handle(&self) -> Option<Box<dyn DataPipeConsumerHandle>> {
        debug_assert!(self.is_complete(), "DCHECK(IsComplete())");
        self.handle.borrow_mut().take()
    }

    /// `IsComplete()`: true once the read is complete.
    pub fn is_complete(&self) -> bool {
        self.buffer.borrow().is_empty()
    }

    /// The bytes that the pipe gave, `size()` of them.
    pub fn bytes(&self) -> Vec<u8> {
        self.buffer.borrow().clone()
    }

    /// The number of bytes that the pipe gave. Data longer than `u32::MAX`
    /// gives `u32::MAX` here. The C++ constructor has a `CHECK_LE` for that
    /// length, which this port does not have.
    pub fn size(&self) -> u32 {
        u32::try_from(self.buffer.borrow().len()).unwrap_or(u32::MAX)
    }
}

/// `MojoToNetIOBuffer`: the net side of a Mojo to net copy. The data is
/// already in the pending buffer. Dropping this buffer completes the read.
pub struct MojoToNetIOBuffer {
    /// A copy of the bytes of the pending buffer.
    data: WrappedIOBuffer,
    pending_buffer: Rc<MojoToNetPendingBuffer>,
    bytes_to_be_read: i32,
}

impl MojoToNetIOBuffer {
    /// The constructor. `bytes_to_be_read` is the number of bytes that the
    /// consumer is expected to read.
    pub fn new(pending_buffer: Rc<MojoToNetPendingBuffer>, bytes_to_be_read: i32) -> Self {
        let data = WrappedIOBuffer::new(&pending_buffer.bytes());
        Self {
            data,
            pending_buffer,
            bytes_to_be_read,
        }
    }
}

impl IOBuffer for MojoToNetIOBuffer {
    fn span(&self) -> &[u8] {
        self.data.span()
    }
}

impl Drop for MojoToNetIOBuffer {
    fn drop(&mut self) {
        // The C++ `int` converts to `uint32_t` in the same way.
        self.pending_buffer
            .complete_read(self.bytes_to_be_read as u32);
    }
}
