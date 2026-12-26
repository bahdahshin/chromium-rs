// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/client/client_transfer_cache.h` and `.cc`.
//!
//! [`ClientTransferCache`] inserts entries into the transfer cache of the
//! service. It maps memory for an entry, writes the serialized entry into it,
//! and asks the service to create the entry. The commands are issued through
//! the [`TransferCacheClient`] trait, which the GLES2 client implements.
//!
//! Differences from the C++: the `base::Lock` is not ported. All methods take
//! `&mut self`, so the entries are only used from the thread that holds the
//! client. The C++ `ClientTransferCache` could lock a single entry without the
//! GL context lock; this port cannot. The C++ `base::span` results are
//! replaced by [`ClientTransferCache::map_entry`] and
//! [`ClientTransferCache::write_entry`], which write through the mapped
//! block.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpu_command_buffer_s1::client_discardable_manager::ClientDiscardableManager;
use gpu_command_buffer_s1::command_buffer::CommandBuffer;
use gpu_command_buffer_s1::discardable_handle::{
    ClientDiscardableHandle, ClientDiscardableHandleId,
};
use gpu_command_buffer_s1::shared_memory_limits::SysInfo;
use gpu_command_buffer_s2::cmd_buffer_helper::CommandBufferHelper;
use gpu_command_buffer_s2::mapped_memory::{MappedMemoryManager, ScopedMappedMemoryPtr};
use gpu_command_buffer_s4::transfer_buffer::{ScopedTransferBufferPtr, TransferBufferInterface};

/// `ClientTransferCache::Client`: the client that issues the commands.
pub trait TransferCacheClient {
    /// `IssueCreateTransferCacheEntry`.
    #[allow(clippy::too_many_arguments)]
    fn issue_create_transfer_cache_entry(
        &mut self,
        entry_type: u32,
        entry_id: u32,
        handle_shm_id: u32,
        handle_shm_offset: u32,
        data_shm_id: u32,
        data_shm_offset: u32,
        data_size: u32,
    );

    /// `IssueDeleteTransferCacheEntry`.
    fn issue_delete_transfer_cache_entry(&mut self, entry_type: u32, entry_id: u32);

    /// `IssueUnlockTransferCacheEntry`.
    fn issue_unlock_transfer_cache_entry(&mut self, entry_type: u32, entry_id: u32);

    /// `cmd_buffer_helper()`.
    fn cmd_buffer_helper(&self) -> Rc<RefCell<CommandBufferHelper>>;

    /// `command_buffer()`.
    fn command_buffer(&mut self) -> &mut dyn CommandBuffer;
}

/// An entry key: the type and the ID of a transfer cache entry.
type EntryKey = (u32, u32);

/// `ClientTransferCache`. The client is not owned: it outlives this cache.
pub struct ClientTransferCache<'a> {
    client: &'a mut dyn TransferCacheClient,
    mapped_ptr: Option<ScopedMappedMemoryPtr>,
    transfer_buffer_ptr: Option<ScopedTransferBufferPtr>,
    discardable_manager: ClientDiscardableManager,
    discardable_handle_id_map: BTreeMap<EntryKey, ClientDiscardableHandleId>,
}

impl<'a> ClientTransferCache<'a> {
    /// `ClientTransferCache(client)`. The discardable manager is made with
    /// `sys_info`, as the C++ default constructor uses the system information.
    pub fn new(client: &'a mut dyn TransferCacheClient, sys_info: &dyn SysInfo) -> Self {
        Self {
            client,
            mapped_ptr: None,
            transfer_buffer_ptr: None,
            discardable_manager: ClientDiscardableManager::new(sys_info),
            discardable_handle_id_map: BTreeMap::new(),
        }
    }

    /// `AddTransferCacheEntry(type, id, shm_id, shm_offset, size)`: adds an
    /// entry whose memory was written before.
    pub fn add_transfer_cache_entry(
        &mut self,
        entry_type: u32,
        id: u32,
        shm_id: u32,
        shm_offset: u32,
        size: u32,
    ) {
        debug_assert!(self.mapped_ptr.is_none());
        let key = (entry_type, id);
        let Some(handle) = self.create_discardable_handle(key) else {
            return;
        };
        if !handle.is_valid() {
            return;
        }
        self.client.issue_create_transfer_cache_entry(
            entry_type,
            id,
            handle.shm_id() as u32,
            handle.byte_offset(),
            shm_id,
            shm_offset,
            size,
        );
    }

    /// `StartTransferCacheEntry(type, id, create_entry_cb)`: like
    /// [`add_transfer_cache_entry`](Self::add_transfer_cache_entry), but the
    /// callback creates the service-side entry by some other mechanism. The
    /// callback is called before this returns, and not when the handle could
    /// not be made.
    pub fn start_transfer_cache_entry(
        &mut self,
        entry_type: u32,
        id: u32,
        create_entry_cb: impl FnOnce(ClientDiscardableHandle),
    ) {
        debug_assert!(self.mapped_ptr.is_none());
        let key = (entry_type, id);
        let Some(handle) = self.create_discardable_handle(key) else {
            return;
        };
        if !handle.is_valid() {
            return;
        }
        create_entry_cb(handle);
    }

    /// `MapEntry(mapped_memory, size)`: maps `size` bytes of shared memory for
    /// an entry. Returns true when the mapping has `size` bytes. Returns false
    /// when `size` is 0 or the mapping failed. Every map must be followed by an
    /// [`unmap_and_create_entry`](Self::unmap_and_create_entry).
    pub fn map_entry(&mut self, mapped_memory: &MappedMemoryManager, size: u32) -> bool {
        debug_assert!(self.mapped_ptr.is_none());
        debug_assert!(self.transfer_buffer_ptr.is_none());
        if size == 0 {
            return false;
        }
        let helper = self.client.cmd_buffer_helper();
        let ptr = ScopedMappedMemoryPtr::new(size, helper, mapped_memory.clone());
        if !ptr.valid() || ptr.size() < size {
            self.mapped_ptr = None;
            return false;
        }
        self.mapped_ptr = Some(ptr);
        true
    }

    /// `MapTransferBufferEntry(transfer_buffer, size)`: like
    /// [`map_entry`](Self::map_entry), with memory from the transfer buffer.
    pub fn map_transfer_buffer_entry(
        &mut self,
        transfer_buffer: Rc<RefCell<dyn TransferBufferInterface>>,
        size: u32,
    ) -> bool {
        debug_assert!(self.mapped_ptr.is_none());
        debug_assert!(self.transfer_buffer_ptr.is_none());
        if size == 0 {
            return false;
        }
        let helper = self.client.cmd_buffer_helper();
        let mut ptr = ScopedTransferBufferPtr::new(size, helper, transfer_buffer);
        if !ptr.valid() || ptr.size() < size {
            ptr.discard();
            self.transfer_buffer_ptr = None;
            return false;
        }
        self.transfer_buffer_ptr = Some(ptr);
        true
    }

    /// Writes `data` at `offset` of the mapped entry, from
    /// [`map_entry`](Self::map_entry) or
    /// [`map_transfer_buffer_entry`](Self::map_transfer_buffer_entry). Returns
    /// false if nothing is mapped or the data does not fit.
    pub fn write_entry(&self, offset: u32, data: &[u8]) -> bool {
        if let Some(ptr) = &self.mapped_ptr {
            return ptr.as_byte_span().write(offset, data);
        }
        match &self.transfer_buffer_ptr {
            Some(ptr) => ptr.write_bytes(offset, data),
            None => false,
        }
    }

    /// `UnmapAndCreateEntry(type, id)`: unmaps the memory and asks the service
    /// to create the entry in it. The entry starts locked. If the handle could
    /// not be made, the memory is released without creating anything.
    ///
    /// # Panics
    ///
    /// Panics if nothing was mapped.
    pub fn unmap_and_create_entry(&mut self, entry_type: u32, id: u32) {
        let key = (entry_type, id);
        let handle = self.create_discardable_handle(key);
        let handle = match handle {
            Some(handle) if handle.is_valid() => handle,
            _ => {
                // Release any data pointers. Keeping them alive longer can lead
                // to problems when the transfer buffer is reallocated.
                self.mapped_ptr = None;
                self.transfer_buffer_ptr = None;
                return;
            }
        };

        if let Some(mapped) = self.mapped_ptr.take() {
            debug_assert!(self.transfer_buffer_ptr.is_none());
            self.client.issue_create_transfer_cache_entry(
                entry_type,
                id,
                handle.shm_id() as u32,
                handle.byte_offset(),
                mapped.shm_id() as u32,
                mapped.offset(),
                mapped.size(),
            );
        } else {
            debug_assert!(self.mapped_ptr.is_none());
            let Some(transfer) = self.transfer_buffer_ptr.take() else {
                panic!("UnmapAndCreateEntry without a mapped entry");
            };
            self.client.issue_create_transfer_cache_entry(
                entry_type,
                id,
                handle.shm_id() as u32,
                handle.byte_offset(),
                transfer.shm_id() as u32,
                transfer.offset(),
                transfer.size(),
            );
        }
    }

    /// `LockEntry(type, id)`: locks an entry that was created before. Returns
    /// false if the entry is unknown, or the service deleted it. The entry is
    /// then forgotten.
    pub fn lock_entry(&mut self, entry_type: u32, id: u32) -> bool {
        let key = (entry_type, id);
        let discardable_handle_id = self.find_discardable_handle_id(key);
        if discardable_handle_id.is_null() {
            return false;
        }
        if self.discardable_manager.lock_handle(discardable_handle_id) {
            return true;
        }
        // Could not lock. The entry is already deleted service side.
        self.discardable_handle_id_map.remove(&key);
        false
    }

    /// `UnlockEntries(entries)`: unlocks the entries once the commands that
    /// use them are issued.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if an entry is unknown, as the C++ DCHECK does.
    pub fn unlock_entries(&mut self, entries: &[(u32, u32)]) {
        for &entry in entries {
            debug_assert!(!self.find_discardable_handle_id(entry).is_null());
            self.client
                .issue_unlock_transfer_cache_entry(entry.0, entry.1);
        }
    }

    /// `DeleteEntry(type, id)`: deletes an entry that is no longer needed. An
    /// unknown entry does nothing.
    pub fn delete_entry(&mut self, entry_type: u32, id: u32) {
        let key = (entry_type, id);
        let discardable_handle_id = self.find_discardable_handle_id(key);
        if discardable_handle_id.is_null() {
            return;
        }
        self.discardable_manager.free_handle(discardable_handle_id);
        self.client
            .issue_delete_transfer_cache_entry(entry_type, id);
        self.discardable_handle_id_map.remove(&key);
    }

    /// `CreateDiscardableHandle(key)`: a new handle for the entry. `None` if the
    /// handle could not be made, which can happen when the context was lost.
    fn create_discardable_handle(&mut self, key: EntryKey) -> Option<ClientDiscardableHandle> {
        let discardable_handle_id = self
            .discardable_manager
            .create_handle(self.client.command_buffer());
        if discardable_handle_id.is_null() {
            return None;
        }

        // The id was made above and is locked, so the handle exists.
        let handle = self.discardable_manager.get_handle(discardable_handle_id);

        // Store the mapping from the entry key to the handle ID. The key must
        // not be there yet, so `emplace` keeps an existing entry.
        debug_assert!(self.find_discardable_handle_id(key).is_null());
        self.discardable_handle_id_map
            .entry(key)
            .or_insert(discardable_handle_id);
        Some(handle)
    }

    /// `FindDiscardableHandleId(key)`: the handle ID of the entry, or the null
    /// ID if there is none.
    fn find_discardable_handle_id(&self, key: EntryKey) -> ClientDiscardableHandleId {
        self.discardable_handle_id_map
            .get(&key)
            .copied()
            .unwrap_or_default()
    }
}
