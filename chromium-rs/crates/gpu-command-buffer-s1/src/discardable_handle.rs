// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/discardable_handle.h` and `.cc`.
//!
//! A discardable handle is one 32-bit word in a [`Buffer`]. The client and the
//! service both look at the word. Its value says whether the entry is deleted
//! (0), unlocked (1), or locked with a count of 2 or more. The word is an
//! `AtomicI32`, so both sides can change it without `unsafe` code.
//!
//! The C++ handles also work on a word at any byte offset. Here the offset must
//! be a multiple of 4, since a Rust atomic must be aligned. A handle at any
//! other offset, or outside the buffer, has no word: it cannot be locked or
//! deleted, and its tests report false.

use std::ops::Deref;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};

use crate::buffer::Buffer;

/// The value of a deleted handle (`kHandleDeleted`).
const HANDLE_DELETED: i32 = 0;
/// The value of an unlocked handle (`kHandleUnlocked`).
const HANDLE_UNLOCKED: i32 = 1;
/// The lowest value of a locked handle (`kHandleLockedStart`).
const HANDLE_LOCKED_START: i32 = 2;

/// `gpu::SerializableSkiaHandle`: a handle of a Skia strike, as it is sent to
/// the service.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SerializableSkiaHandle {
    /// The ID of the handle.
    pub handle_id: u32,
    /// The shared memory of the handle.
    pub shm_id: u32,
    /// The offset of the handle in the shared memory.
    pub byte_offset: u32,
}

impl SerializableSkiaHandle {
    /// `SerializableSkiaHandle(handle_id, shm_id, byte_offset)`.
    pub fn new(handle_id: u32, shm_id: u32, byte_offset: u32) -> Self {
        Self {
            handle_id,
            shm_id,
            byte_offset,
        }
    }
}

/// `base::IdType32<ClientDiscardableHandle>`: the ID of a client handle. The
/// zero value is the null ID.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientDiscardableHandleId(u32);

impl ClientDiscardableHandleId {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: u32) -> Self {
        Self(value)
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> u32 {
        self.0
    }

    /// `IdType::is_null`.
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}

/// `gpu::DiscardableHandleBase`: a buffer, and the offset and shared memory ID
/// of a word in it.
#[derive(Clone, Default, Debug)]
pub struct DiscardableHandleBase {
    buffer: Option<Rc<Buffer>>,
    byte_offset: u32,
    shm_id: i32,
}

impl DiscardableHandleBase {
    /// `DiscardableHandleBase(buffer, byte_offset, shm_id)`. The buffer may be
    /// `None`, which is the C++ null pointer.
    fn new(buffer: Option<Rc<Buffer>>, byte_offset: u32, shm_id: i32) -> Self {
        Self {
            buffer,
            byte_offset,
            shm_id,
        }
    }

    /// `shm_id()`.
    pub fn shm_id(&self) -> i32 {
        self.shm_id
    }

    /// `byte_offset()`.
    pub fn byte_offset(&self) -> u32 {
        self.byte_offset
    }

    /// `ValidateParameters(buffer, byte_offset)`: true if the buffer exists, the
    /// offset is a multiple of 4, and a word fits at the offset.
    pub fn validate_parameters(buffer: Option<&Buffer>, byte_offset: u32) -> bool {
        let Some(buffer) = buffer else {
            return false;
        };
        if !byte_offset.is_multiple_of(4) {
            return false;
        }
        buffer.get_data_address(byte_offset, 4).is_some()
    }

    /// `IsLockedForTesting()`.
    pub fn is_locked_for_testing(&self) -> bool {
        self.load()
            .is_some_and(|value| HANDLE_LOCKED_START <= value)
    }

    /// `IsDeletedForTesting()`.
    pub fn is_deleted_for_testing(&self) -> bool {
        self.load() == Some(HANDLE_DELETED)
    }

    /// `BufferForTesting()`: the buffer, which is `None` if there is none.
    pub fn buffer_for_testing(&self) -> Option<Rc<Buffer>> {
        self.buffer.clone()
    }

    /// `AsAtomic()`: the word of the handle, or `None` if there is none.
    fn as_atomic(&self) -> Option<&AtomicI32> {
        let buffer = self.buffer.as_deref()?;
        if !self.byte_offset.is_multiple_of(4) {
            return None;
        }
        buffer.get_data_address(self.byte_offset, 4)?;
        buffer.memory().get((self.byte_offset / 4) as usize)
    }

    /// The value of the word, read without ordering.
    fn load(&self) -> Option<i32> {
        self.as_atomic().map(|word| word.load(Ordering::Relaxed))
    }
}

/// `gpu::ClientDiscardableHandle`: the client side of a handle. It starts
/// locked, and the client can lock it again when the service has not deleted
/// it.
#[derive(Clone, Default, Debug)]
pub struct ClientDiscardableHandle {
    base: DiscardableHandleBase,
}

impl Deref for ClientDiscardableHandle {
    type Target = DiscardableHandleBase;

    fn deref(&self) -> &DiscardableHandleBase {
        &self.base
    }
}

impl ClientDiscardableHandle {
    /// `ClientDiscardableHandle(buffer, byte_offset, shm_id)`. The handle starts
    /// locked, so the word is set to the first locked value. The C++ null
    /// handle is `ClientDiscardableHandle::default()`.
    pub fn new(buffer: Option<Rc<Buffer>>, byte_offset: u32, shm_id: i32) -> Self {
        let base = DiscardableHandleBase::new(buffer, byte_offset, shm_id);
        if let Some(word) = base.as_atomic() {
            word.store(HANDLE_LOCKED_START, Ordering::Relaxed);
        }
        Self { base }
    }

    /// `Lock()`: true if the handle is locked. False if the service has deleted
    /// it, which cannot be undone.
    pub fn lock(&self) -> bool {
        let Some(word) = self.as_atomic() else {
            return false;
        };
        loop {
            let current_value = word.load(Ordering::Relaxed);
            if current_value == HANDLE_DELETED {
                // Once a handle is deleted, it cannot be modified further.
                return false;
            }
            let new_value = current_value.wrapping_add(1);
            // No ordering is needed: the commands that depend on this operation
            // go through the command buffer, which orders them.
            let previous_value = match word.compare_exchange(
                current_value,
                new_value,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(value) | Err(value) => value,
            };
            if current_value == previous_value {
                return true;
            }
        }
    }

    /// `CanBeReUsed()`: true if the service has deleted the handle, so the
    /// client can use the word again.
    pub fn can_be_re_used(&self) -> bool {
        self.as_atomic()
            .is_some_and(|word| word.load(Ordering::Acquire) == HANDLE_DELETED)
    }

    /// `IsValid()`: true if the handle is backed by valid shared memory.
    pub fn is_valid(&self) -> bool {
        self.shm_id() > 0
    }
}

/// `gpu::ServiceDiscardableHandle`: the service side of a handle. It unlocks
/// the handle, and can delete it when it is not locked.
#[derive(Clone, Default, Debug)]
pub struct ServiceDiscardableHandle {
    base: DiscardableHandleBase,
}

impl Deref for ServiceDiscardableHandle {
    type Target = DiscardableHandleBase;

    fn deref(&self) -> &DiscardableHandleBase {
        &self.base
    }
}

impl ServiceDiscardableHandle {
    /// `ServiceDiscardableHandle(buffer, byte_offset, shm_id)`. The word is not
    /// changed.
    pub fn new(buffer: Option<Rc<Buffer>>, byte_offset: u32, shm_id: i32) -> Self {
        Self {
            base: DiscardableHandleBase::new(buffer, byte_offset, shm_id),
        }
    }

    /// `Unlock()`: undoes one lock. The C++ logs a call that has no lock to
    /// undo, and goes on, so the count can go below the locked values.
    pub fn unlock(&self) {
        if let Some(word) = self.as_atomic() {
            word.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// `Delete()`: true if the handle was unlocked and is now deleted. A locked
    /// handle is not deleted.
    pub fn delete(&self) -> bool {
        self.as_atomic().is_some_and(|word| {
            let previous = match word.compare_exchange(
                HANDLE_UNLOCKED,
                HANDLE_DELETED,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(value) | Err(value) => value,
            };
            previous == HANDLE_UNLOCKED
        })
    }

    /// `ForceDelete()`: deletes the handle, in any state. It is used when a
    /// texture is deleted, which can happen while the handle is locked.
    pub fn force_delete(&self) {
        if let Some(word) = self.as_atomic() {
            word.store(HANDLE_DELETED, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::make_memory_buffer;

    fn make_buffer_for_testing(num_handles: u32) -> Rc<Buffer> {
        make_memory_buffer(4 * num_handles, 0)
    }

    #[test]
    fn basic_usage() {
        let buffer = make_buffer_for_testing(1);
        let byte_offset = 0;
        let shm_id = 1;
        let client_handle = ClientDiscardableHandle::new(Some(buffer.clone()), byte_offset, shm_id);
        assert_eq!(client_handle.shm_id(), shm_id);
        assert!(client_handle.is_locked_for_testing());

        let service_handle = ServiceDiscardableHandle::new(Some(buffer), byte_offset, shm_id);
        assert_eq!(service_handle.shm_id(), shm_id);
        assert!(service_handle.is_locked_for_testing());
        assert!(!service_handle.delete());
        assert!(!service_handle.is_deleted_for_testing());
        assert!(!client_handle.can_be_re_used());

        service_handle.unlock();
        assert!(!service_handle.is_locked_for_testing());
        assert!(!client_handle.is_locked_for_testing());
        assert!(client_handle.lock());
        assert!(client_handle.is_locked_for_testing());
        assert!(service_handle.is_locked_for_testing());
        service_handle.unlock();
        assert!(!service_handle.is_locked_for_testing());
        assert!(!client_handle.is_locked_for_testing());

        assert!(service_handle.delete());
        assert!(service_handle.is_deleted_for_testing());
        assert!(client_handle.can_be_re_used());
        assert!(!service_handle.is_locked_for_testing());
        assert!(!client_handle.is_locked_for_testing());
        assert!(!client_handle.lock());
        assert!(!service_handle.is_locked_for_testing());
        assert!(!client_handle.is_locked_for_testing());
        assert!(service_handle.is_deleted_for_testing());
        assert!(client_handle.is_deleted_for_testing());
    }

    #[test]
    fn multi_lock() {
        let buffer = make_buffer_for_testing(1);
        let client_handle = ClientDiscardableHandle::new(Some(buffer.clone()), 0, 1);
        assert_eq!(client_handle.shm_id(), 1);
        assert!(client_handle.is_locked_for_testing());
        let service_handle = ServiceDiscardableHandle::new(Some(buffer), 0, 1);
        assert_eq!(service_handle.shm_id(), 1);
        assert!(service_handle.is_locked_for_testing());

        for _ in 1..10 {
            assert!(client_handle.is_locked_for_testing());
            assert!(service_handle.is_locked_for_testing());
            assert!(client_handle.lock());
        }
        for _ in 0..10 {
            assert!(client_handle.is_locked_for_testing());
            assert!(service_handle.is_locked_for_testing());
            service_handle.unlock();
        }
        assert!(!client_handle.is_locked_for_testing());
        assert!(!service_handle.is_locked_for_testing());
    }

    #[test]
    fn suballocations() {
        const NUM_ELEMENTS: i32 = 10;
        let buffer = make_buffer_for_testing(NUM_ELEMENTS as u32);
        let mut client_handles = Vec::new();
        let mut service_handles = Vec::new();
        for i in 0..NUM_ELEMENTS {
            let offset = 4 * i as u32;
            client_handles.push(ClientDiscardableHandle::new(
                Some(buffer.clone()),
                offset,
                i + 1,
            ));
            assert_eq!(client_handles[i as usize].shm_id(), i + 1);
            assert!(client_handles[i as usize].is_locked_for_testing());
            service_handles.push(ServiceDiscardableHandle::new(
                Some(buffer.clone()),
                offset,
                i + 1,
            ));
            assert_eq!(service_handles[i as usize].shm_id(), i + 1);
            assert!(service_handles[i as usize].is_locked_for_testing());
        }
        for i in (0..NUM_ELEMENTS).step_by(2) {
            service_handles[i as usize].unlock();
        }
        for i in (1..NUM_ELEMENTS).step_by(2) {
            assert!(client_handles[i as usize].lock());
        }
        for i in 0..NUM_ELEMENTS {
            let index = i as usize;
            if i % 2 == 1 {
                assert!(client_handles[index].is_locked_for_testing());
                assert!(service_handles[index].is_locked_for_testing());
            } else {
                assert!(!client_handles[index].is_locked_for_testing());
                assert!(!service_handles[index].is_locked_for_testing());
            }
        }
    }

    #[test]
    fn handles_without_a_word_cannot_be_locked_or_deleted() {
        let default_handle = ClientDiscardableHandle::default();
        assert!(!default_handle.lock());
        assert!(!default_handle.can_be_re_used());
        assert!(!default_handle.is_valid());
        let misaligned = ServiceDiscardableHandle::new(Some(make_buffer_for_testing(2)), 2, 1);
        assert!(!misaligned.delete());
        assert!(!misaligned.is_locked_for_testing());
        let outside = ServiceDiscardableHandle::new(Some(make_buffer_for_testing(1)), 4, 1);
        outside.force_delete();
        assert!(!outside.is_deleted_for_testing());
        assert!(!DiscardableHandleBase::validate_parameters(None, 0));
        assert!(DiscardableHandleBase::validate_parameters(
            Some(&make_buffer_for_testing(1)),
            0
        ));
        assert!(!DiscardableHandleBase::validate_parameters(
            Some(&make_buffer_for_testing(1)),
            4
        ));
    }

    #[test]
    fn ids_are_null_at_zero() {
        assert!(ClientDiscardableHandleId::default().is_null());
        let id = ClientDiscardableHandleId::from_unsafe_value(3);
        assert!(!id.is_null());
        assert_eq!(id.get_unsafe_value(), 3);
        assert_eq!(SerializableSkiaHandle::new(1, 2, 3).byte_offset, 3);
    }
}
