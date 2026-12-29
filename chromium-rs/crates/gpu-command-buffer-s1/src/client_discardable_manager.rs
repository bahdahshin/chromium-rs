// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/client_discardable_manager.h` and `.cc`.
//!
//! The manager gives out discardable handles. Each handle is a word in a
//! transfer buffer that the manager creates through the command buffer, and
//! the buffers are returned when all their words are free again.

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::buffer::Buffer;
use crate::command_buffer::CommandBuffer;
use crate::constants::TransferBufferAllocationOption;
use crate::discardable_handle::{ClientDiscardableHandle, ClientDiscardableHandleId};
use crate::shared_memory_limits::SysInfo;

/// The size of one handle word, in bytes (`sizeof(base::subtle::Atomic32)`).
const ELEMENT_SIZE: usize = 4;

/// The set of free offsets of one allocation, kept as sorted ranges of
/// `start..end`. The C++ `FreeOffsetSet`, with `start` as the key of each range.
#[derive(Debug)]
struct FreeOffsetSet {
    element_count: u32,
    free_ranges: BTreeMap<u32, u32>,
}

impl FreeOffsetSet {
    /// Creates a set that holds 0 to `element_count`.
    fn new(element_count: u32) -> Self {
        let mut free_ranges = BTreeMap::new();
        free_ranges.insert(0, element_count);
        Self {
            element_count,
            free_ranges,
        }
    }

    /// True if the set has at least one free offset.
    fn has_free_offset(&self) -> bool {
        !self.free_ranges.is_empty()
    }

    /// True if any offset of the set has been taken.
    fn has_used_offset(&self) -> bool {
        let only_all_free = self.free_ranges.len() == 1
            && self.free_ranges.first_key_value() == Some((&0, &self.element_count));
        !only_all_free
    }

    /// Takes a free offset. It should only be called if `has_free_offset()`.
    /// Returns 0 if the set is empty, which the C++ does not allow.
    fn take_free_offset(&mut self) -> u32 {
        debug_assert!(self.has_free_offset(), "no free offset");
        let Some((&start, &end)) = self.free_ranges.first_key_value() else {
            return 0;
        };
        self.free_ranges.remove(&start);
        let new_start = start + 1;
        if new_start != end {
            self.free_ranges.insert(new_start, end);
        }
        start
    }

    /// Returns an offset to the set, and joins it with the free ranges next to it.
    fn return_free_offset(&mut self, offset: u32) {
        let mut start = offset;
        let mut end = offset.wrapping_add(1);
        // The range directly before the new one, and the first range after it.
        let prev = self
            .free_ranges
            .range(..start)
            .next_back()
            .map(|(&s, &e)| (s, e));
        let next = self
            .free_ranges
            .range(start..)
            .next()
            .map(|(&s, &e)| (s, e));
        if let Some((prev_start, prev_end)) = prev {
            if prev_end == start {
                start = prev_start;
                self.free_ranges.remove(&prev_start);
            }
        }
        if let Some((next_start, next_end)) = next {
            if next_start == end {
                end = next_end;
                self.free_ranges.remove(&next_start);
            }
        }
        // As the C++ `flat_set` insert, an existing range with this start stays.
        self.free_ranges.entry(start).or_insert(end);
    }
}

/// `ClientDiscardableManager::Allocation`: one transfer buffer, and which of
/// its words are free.
#[derive(Debug)]
struct Allocation {
    buffer: Rc<Buffer>,
    shm_id: i32,
    free_offsets: FreeOffsetSet,
}

impl Allocation {
    /// `Allocation(element_count)`, with the buffer and its ID.
    fn new(element_count: u32, buffer: Rc<Buffer>, shm_id: i32) -> Self {
        Self {
            buffer,
            shm_id,
            free_offsets: FreeOffsetSet::new(element_count),
        }
    }
}

/// The next handle ID. The IDs start at 1, since 0 is the null ID.
static NEXT_HANDLE_ID: AtomicU32 = AtomicU32::new(0);

/// `GetNextHandleId()`: a process-wide ID that is not used again.
fn get_next_handle_id() -> ClientDiscardableHandleId {
    // The sequence starts at 0, so the ID is one more.
    let next = NEXT_HANDLE_ID.fetch_add(1, Ordering::Relaxed);
    ClientDiscardableHandleId::from_unsafe_value(next.wrapping_add(1))
}

/// `gpu::ClientDiscardableManager`.
#[derive(Debug)]
pub struct ClientDiscardableManager {
    allocation_size: usize,
    element_size: usize,
    elements_per_allocation: usize,
    allocations: Vec<Allocation>,
    handles: BTreeMap<ClientDiscardableHandleId, ClientDiscardableHandle>,
    /// Handles that the service may still be using. Their words are returned
    /// when `can_be_re_used` is true.
    pending_handles: VecDeque<ClientDiscardableHandle>,
}

impl ClientDiscardableManager {
    /// `ClientDiscardableManager()`. An allocation is at least 2 KiB, and is a
    /// whole number of the system's allocation granularity.
    pub fn new(sys_info: &dyn SysInfo) -> Self {
        let allocation_size = allocation_size(sys_info);
        Self {
            allocation_size,
            element_size: ELEMENT_SIZE,
            elements_per_allocation: allocation_size / ELEMENT_SIZE,
            allocations: Vec::new(),
            handles: BTreeMap::new(),
            pending_handles: VecDeque::new(),
        }
    }

    /// `CreateHandle(command_buffer)`: a new handle, which starts locked. Returns
    /// the null ID if the transfer buffer could not be created, which can happen
    /// when the context was lost.
    ///
    /// # Panics
    ///
    /// Panics if the byte offset of the handle does not fit in 32 bits, as the
    /// C++ `checked_cast` does.
    pub fn create_handle(
        &mut self,
        command_buffer: &mut dyn CommandBuffer,
    ) -> ClientDiscardableHandleId {
        let Some((buffer, shm_id, offset)) = self.find_allocation(command_buffer) else {
            // This can fail if the context was lost, so return an invalid ID.
            return ClientDiscardableHandleId::default();
        };
        let Ok(byte_offset) = u32::try_from(offset as usize * self.element_size) else {
            panic!("the byte offset of a handle does not fit in 32 bits");
        };
        let handle = ClientDiscardableHandle::new(Some(buffer), byte_offset, shm_id);
        let handle_id = get_next_handle_id();
        self.handles.insert(handle_id, handle);
        handle_id
    }

    /// `LockHandle(handle_id)`: true if the handle is locked. False if it is not
    /// known, or the service has deleted it.
    pub fn lock_handle(&mut self, handle_id: ClientDiscardableHandleId) -> bool {
        self.handles
            .get(&handle_id)
            .is_some_and(|handle| handle.lock())
    }

    /// `FreeHandle(handle_id)`: gives the handle back. Its word is reused once the
    /// service has deleted it. Does nothing for an unknown ID.
    pub fn free_handle(&mut self, handle_id: ClientDiscardableHandleId) {
        if let Some(handle) = self.handles.remove(&handle_id) {
            self.pending_handles.push_back(handle);
        }
    }

    /// `HandleIsValid(handle_id)`: true if the ID is known.
    pub fn handle_is_valid(&self, handle_id: ClientDiscardableHandleId) -> bool {
        self.handles.contains_key(&handle_id)
    }

    /// `GetHandle(handle_id)`: the handle, or the null handle if the ID is not
    /// known. A handle may be empty if the service deleted it.
    pub fn get_handle(&self, handle_id: ClientDiscardableHandleId) -> ClientDiscardableHandle {
        self.handles.get(&handle_id).cloned().unwrap_or_default()
    }

    /// `HandleIsDeleted(handle_id)`: true if the handle is not known, or the
    /// service deleted it. A deleted handle is forgotten.
    pub fn handle_is_deleted(&mut self, handle_id: ClientDiscardableHandleId) -> bool {
        let reusable = match self.handles.get(&handle_id) {
            None => return true,
            Some(handle) => handle.can_be_re_used(),
        };
        if reusable {
            self.handles.remove(&handle_id);
        }
        reusable
    }

    /// `CheckPendingForTesting(command_buffer)`.
    pub fn check_pending_for_testing(&mut self, command_buffer: &mut dyn CommandBuffer) {
        self.check_pending(command_buffer);
    }

    /// `SetElementCountForTesting(count)`: sets the number of handles in an
    /// allocation, and so its size.
    pub fn set_element_count_for_testing(&mut self, count: u32) {
        self.elements_per_allocation = count as usize;
        self.allocation_size = count as usize * self.element_size;
    }

    /// `FindAllocation`: an offset that is free, from a transfer buffer that
    /// the manager has. Returns the buffer, its ID and the offset in words.
    fn find_allocation(
        &mut self,
        command_buffer: &mut dyn CommandBuffer,
    ) -> Option<(Rc<Buffer>, i32, u32)> {
        self.check_pending(command_buffer);
        if let Some(found) = self.find_existing_allocation() {
            return Some(found);
        }
        // No free entry is left in the allocations. Check whether the service
        // deleted any handles, which can free an entry.
        if self.check_deleted(command_buffer) {
            // The entry that was deleted may have been the last one of its
            // allocation, so this may still find nothing.
            if let Some(found) = self.find_existing_allocation() {
                return Some(found);
            }
        }
        // Allocate more space.
        let Ok(size) = u32::try_from(self.allocation_size) else {
            panic!("the allocation does not fit in 32 bits");
        };
        let (buffer, shm_id) = command_buffer.create_transfer_buffer(
            size,
            0,
            TransferBufferAllocationOption::LoseContextOnOOM,
        );
        let buffer = buffer?;
        let element_count = self.elements_per_allocation as u32;
        let mut allocation = Allocation::new(element_count, buffer.clone(), shm_id);
        let offset = allocation.free_offsets.take_free_offset();
        self.allocations.push(allocation);
        Some((buffer, shm_id, offset))
    }

    /// `FindExistingAllocation`: a free offset in an allocation that the manager
    /// already has.
    fn find_existing_allocation(&mut self) -> Option<(Rc<Buffer>, i32, u32)> {
        for allocation in &mut self.allocations {
            if !allocation.free_offsets.has_free_offset() {
                continue;
            }
            let offset = allocation.free_offsets.take_free_offset();
            return Some((allocation.buffer.clone(), allocation.shm_id, offset));
        }
        None
    }

    /// `CheckPending`: returns the words of the pending handles that the service
    /// has deleted, in the order they were freed.
    fn check_pending(&mut self, command_buffer: &mut dyn CommandBuffer) {
        while let Some(front) = self.pending_handles.front().cloned() {
            if !front.can_be_re_used() {
                break;
            }
            return_allocation(
                &mut self.allocations,
                self.element_size,
                command_buffer,
                &front,
            );
            self.pending_handles.pop_front();
        }
    }

    /// `CheckDeleted`: forgets the handles that the service deleted, and returns
    /// their words. Returns true if at least one was deleted.
    fn check_deleted(&mut self, command_buffer: &mut dyn CommandBuffer) -> bool {
        let deleted: Vec<ClientDiscardableHandleId> = self
            .handles
            .iter()
            .filter(|(_, handle)| handle.can_be_re_used())
            .map(|(&id, _)| id)
            .collect();
        for id in &deleted {
            if let Some(handle) = self.handles.remove(id) {
                return_allocation(
                    &mut self.allocations,
                    self.element_size,
                    command_buffer,
                    &handle,
                );
            }
        }
        !deleted.is_empty()
    }
}

/// `ClientDiscardableManager::ReturnAllocation`: frees the word of `handle` in
/// its allocation. An allocation with no words in use is destroyed.
fn return_allocation(
    allocations: &mut Vec<Allocation>,
    element_size: usize,
    command_buffer: &mut dyn CommandBuffer,
    handle: &ClientDiscardableHandle,
) {
    let Some(index) = allocations
        .iter()
        .position(|allocation| allocation.shm_id == handle.shm_id())
    else {
        return;
    };
    let Some(allocation) = allocations.get_mut(index) else {
        return;
    };
    let offset = (handle.byte_offset() as usize / element_size) as u32;
    allocation.free_offsets.return_free_offset(offset);
    if !allocation.free_offsets.has_used_offset() {
        command_buffer.destroy_transfer_buffer(allocation.shm_id);
        allocations.remove(index);
    }
}

/// `AllocationSize()`: the size of an allocation, in bytes. It is at least 2 KiB,
/// and at least the allocation granularity of the system.
fn allocation_size(sys_info: &dyn SysInfo) -> usize {
    let system_allocation_size = sys_info.vm_allocation_granularity();
    2048.max(system_allocation_size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::make_memory_buffer;
    use crate::command_buffer::State;
    use crate::constants::error::ContextLostReason;
    use crate::discardable_handle::ServiceDiscardableHandle;
    use std::collections::BTreeSet;

    /// A command buffer that makes memory buffers and keeps their IDs.
    struct FakeCommandBuffer {
        next_id: i32,
        active_ids: BTreeSet<i32>,
    }

    impl FakeCommandBuffer {
        fn new() -> Self {
            Self {
                next_id: 1,
                active_ids: BTreeSet::new(),
            }
        }
    }

    impl Drop for FakeCommandBuffer {
        fn drop(&mut self) {
            assert!(self.active_ids.is_empty());
        }
    }

    impl CommandBuffer for FakeCommandBuffer {
        fn get_last_state(&mut self) -> State {
            unreachable!("not used by the manager")
        }
        fn flush(&mut self, _put_offset: i32) {
            unreachable!("not used by the manager")
        }
        fn ordering_barrier(&mut self, _put_offset: i32) {
            unreachable!("not used by the manager")
        }
        fn wait_for_token_in_range(&mut self, _start: i32, _end: i32) -> State {
            unreachable!("not used by the manager")
        }
        fn wait_for_get_offset_in_range(
            &mut self,
            _set_get_buffer_count: u32,
            _start: i32,
            _end: i32,
        ) -> State {
            unreachable!("not used by the manager")
        }
        fn set_get_buffer(&mut self, _transfer_buffer_id: i32) {
            unreachable!("not used by the manager")
        }
        fn create_transfer_buffer(
            &mut self,
            size: u32,
            alignment: u32,
            _option: TransferBufferAllocationOption,
        ) -> (Option<Rc<Buffer>>, i32) {
            let id = self.next_id;
            self.next_id += 1;
            self.active_ids.insert(id);
            (Some(make_memory_buffer(size, alignment)), id)
        }
        fn destroy_transfer_buffer(&mut self, id: i32) {
            assert!(self.active_ids.remove(&id), "the buffer was not active");
        }
        fn force_lost_context(&mut self, _reason: ContextLostReason) {}
    }

    struct FakeSysInfo;

    impl SysInfo for FakeSysInfo {
        fn amount_of_total_physical_memory(&self) -> u64 {
            8 << 30
        }
        fn vm_allocation_granularity(&self) -> usize {
            4096
        }
    }

    fn new_manager() -> ClientDiscardableManager {
        ClientDiscardableManager::new(&FakeSysInfo)
    }

    fn unlock_client_handle_for_testing(client_handle: &ClientDiscardableHandle) {
        let service_handle = ServiceDiscardableHandle::new(
            client_handle.buffer_for_testing(),
            client_handle.byte_offset(),
            client_handle.shm_id(),
        );
        service_handle.unlock();
    }

    fn delete_client_handle_for_testing(client_handle: &ClientDiscardableHandle) -> bool {
        let service_handle = ServiceDiscardableHandle::new(
            client_handle.buffer_for_testing(),
            client_handle.byte_offset(),
            client_handle.shm_id(),
        );
        service_handle.delete()
    }

    fn unlock_and_delete_client_handle_for_testing(client_handle: &ClientDiscardableHandle) {
        unlock_client_handle_for_testing(client_handle);
        assert!(delete_client_handle_for_testing(client_handle));
    }

    #[test]
    fn basic_usage() {
        let mut command_buffer = FakeCommandBuffer::new();
        let mut manager = new_manager();
        let handle_id = manager.create_handle(&mut command_buffer);
        let handle = manager.get_handle(handle_id);
        assert!(handle.is_locked_for_testing());
        assert_eq!(handle.shm_id(), 1);
        assert!(!delete_client_handle_for_testing(&handle));
        unlock_client_handle_for_testing(&handle);
        manager.lock_handle(handle_id);
        assert!(!delete_client_handle_for_testing(&handle));
        unlock_and_delete_client_handle_for_testing(&handle);
        manager.free_handle(handle_id);
        manager.check_pending_for_testing(&mut command_buffer);
    }

    #[test]
    fn reuse() {
        let mut command_buffer = FakeCommandBuffer::new();
        let mut manager = new_manager();
        manager.set_element_count_for_testing(1024);
        let mut handle_ids = Vec::new();
        for _ in 0..1024 {
            let handle_id = manager.create_handle(&mut command_buffer);
            let handle = manager.get_handle(handle_id);
            assert!(handle.is_locked_for_testing());
            assert_eq!(handle.shm_id(), 1);
            unlock_client_handle_for_testing(&handle);
            handle_ids.push(handle_id);
        }
        // Delete every other entry.
        let mut index = 0;
        while index < handle_ids.len() {
            let handle_id = handle_ids.remove(index);
            delete_client_handle_for_testing(&manager.get_handle(handle_id));
            manager.free_handle(handle_id);
            index += 1;
        }
        // Allocate 512 more entries, and check that the original buffer is reused.
        for _ in 0..512 {
            let handle_id = manager.create_handle(&mut command_buffer);
            let handle = manager.get_handle(handle_id);
            assert!(handle.is_locked_for_testing());
            assert_eq!(handle.shm_id(), 1);
            unlock_client_handle_for_testing(&handle);
            handle_ids.push(handle_id);
        }
        // Delete all outstanding allocations.
        for handle_id in handle_ids {
            delete_client_handle_for_testing(&manager.get_handle(handle_id));
            manager.free_handle(handle_id);
        }
        manager.check_pending_for_testing(&mut command_buffer);
    }

    #[test]
    fn multiple_allocations() {
        let mut command_buffer = FakeCommandBuffer::new();
        let mut manager = new_manager();
        manager.set_element_count_for_testing(1024);
        let mut handle_ids = Vec::new();
        for _ in 1..=1024 {
            let handle_id = manager.create_handle(&mut command_buffer);
            let handle = manager.get_handle(handle_id);
            assert!(handle.is_locked_for_testing());
            assert_eq!(handle.shm_id(), 1);
            unlock_client_handle_for_testing(&handle);
            handle_ids.push(handle_id);
        }
        // Allocate and free one entry several times. Each time a new shm_id is
        // allocated and released.
        for i in 1..10 {
            let handle_id = manager.create_handle(&mut command_buffer);
            let handle = manager.get_handle(handle_id);
            assert!(handle.is_locked_for_testing());
            assert_eq!(handle.shm_id(), i + 1);
            unlock_and_delete_client_handle_for_testing(&handle);
            manager.free_handle(handle_id);
        }
        // Delete all outstanding allocations.
        for handle_id in handle_ids {
            delete_client_handle_for_testing(&manager.get_handle(handle_id));
            manager.free_handle(handle_id);
        }
        manager.check_pending_for_testing(&mut command_buffer);
    }

    #[test]
    fn free_deleted() {
        let mut command_buffer = FakeCommandBuffer::new();
        let mut manager = new_manager();
        manager.set_element_count_for_testing(4);
        // Track the IDs seen. An ID must never come back, even when a word is reused.
        let mut seen_ids = BTreeSet::new();
        // Fill the allocation with unlocked handles.
        let mut handle_ids = Vec::new();
        for _ in 0..4 {
            let handle_id = manager.create_handle(&mut command_buffer);
            assert!(seen_ids.insert(handle_id));
            let handle = manager.get_handle(handle_id);
            assert!(handle.is_locked_for_testing());
            assert_eq!(handle.shm_id(), 1);
            unlock_client_handle_for_testing(&handle);
            handle_ids.push(handle_id);
        }
        // Allocate and free a new entry. It gets a new allocation.
        {
            let handle_id = manager.create_handle(&mut command_buffer);
            assert!(seen_ids.insert(handle_id));
            let handle = manager.get_handle(handle_id);
            assert!(handle.is_locked_for_testing());
            assert_eq!(handle.shm_id(), 2);
            unlock_and_delete_client_handle_for_testing(&handle);
            manager.free_handle(handle_id);
        }
        // Delete, but do not free, one of the entries above.
        delete_client_handle_for_testing(&manager.get_handle(handle_ids[0]));
        // Allocate and free a new entry. It re-uses the first allocation.
        {
            let handle_id = manager.create_handle(&mut command_buffer);
            assert!(seen_ids.insert(handle_id));
            let handle = manager.get_handle(handle_id);
            assert!(handle.is_locked_for_testing());
            assert_eq!(handle.shm_id(), 1);
            unlock_and_delete_client_handle_for_testing(&handle);
            manager.free_handle(handle_id);
        }
        // Delete and free the remaining handles.
        for handle_id in handle_ids.iter().skip(1) {
            delete_client_handle_for_testing(&manager.get_handle(*handle_id));
            manager.free_handle(*handle_id);
        }
        manager.check_pending_for_testing(&mut command_buffer);
    }

    #[test]
    fn free_offset_set_joins_ranges() {
        let mut set = FreeOffsetSet::new(4);
        assert_eq!(set.take_free_offset(), 0);
        assert_eq!(set.take_free_offset(), 1);
        assert!(set.has_used_offset());
        set.return_free_offset(0);
        set.return_free_offset(1);
        // The two returned offsets join the free range that starts at 2.
        assert_eq!(set.free_ranges.get(&0), Some(&4));
        assert!(!set.has_used_offset());
        assert_eq!(set.take_free_offset(), 0);
        assert_eq!(set.take_free_offset(), 1);
        assert_eq!(set.take_free_offset(), 2);
        assert_eq!(set.take_free_offset(), 3);
        assert!(!set.has_free_offset());
    }

    #[test]
    fn unknown_ids_are_not_valid_and_count_as_deleted() {
        let mut command_buffer = FakeCommandBuffer::new();
        let mut manager = new_manager();
        let unknown = ClientDiscardableHandleId::from_unsafe_value(u32::MAX);
        assert!(!manager.handle_is_valid(unknown));
        assert!(manager.handle_is_deleted(unknown));
        assert!(!manager.lock_handle(unknown));
        assert!(!manager.get_handle(unknown).is_valid());
        let handle_id = manager.create_handle(&mut command_buffer);
        assert!(manager.handle_is_valid(handle_id));
        unlock_and_delete_client_handle_for_testing(&manager.get_handle(handle_id));
        manager.free_handle(handle_id);
        assert!(!manager.handle_is_valid(handle_id));
        manager.check_pending_for_testing(&mut command_buffer);
    }
}
