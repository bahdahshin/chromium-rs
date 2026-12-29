// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/command_buffer/service/transfer_buffer_manager.h` and `.cc`.
//!
//! The manager keeps the transfer buffers of one command buffer, by ID, and
//! counts the bytes that they use.
//!
//! Differences from the C++ code:
//!
//! - `base::trace_event::MemoryDumpManager` is not in the workspace. The C++
//!   constructor registers the object as a dump provider, and the destructor
//!   unregisters it. Here the caller does both. The dump itself is
//!   [`MemoryDumpProvider::on_memory_dump`].
//! - The C++ dump uses `base::GetBufferGUIDForTracing`, which needs a digest.
//!   The caller passes one to `on_memory_dump`.
//! - `DVLOG(0)` messages are not printed.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use gpu_command_buffer_s1::buffer::{get_buffer_guid_for_tracing, Buffer};
use gpu_command_buffer_s1::cmd_buffer_common::COMMAND_BUFFER_ENTRY_SIZE;
use gpu_command_buffer_s2::memory_dump::{
    MemoryDumpArgs, MemoryDumpLevelOfDetail, ProcessMemoryDump, NAME_SIZE, UNITS_BYTES,
};
use gpu_command_buffer_s8::memory_tracking::MemoryTracker;
use gpu_command_buffer_s9::gpu::command_buffer::service::command_buffer_service::TransferBufferManager as TransferBufferManagerBase;
use third_party_api::crypto::Digest;

/// `base::trace_event::MemoryDumpProvider`: the part of the interface that the
/// transfer buffer manager implements.
pub trait MemoryDumpProvider {
    /// `OnMemoryDump(args, pmd)`. Returns true on success.
    fn on_memory_dump(
        &self,
        args: MemoryDumpArgs,
        pmd: &mut dyn ProcessMemoryDump,
        digest: &dyn Digest,
    ) -> bool;
}

/// `gpu::TransferBufferManager`: the transfer buffers of one command buffer.
pub struct TransferBufferManager {
    /// `registered_buffers_`. The C++ flat map is sorted by key, and so is this.
    registered_buffers: BTreeMap<i32, Rc<Buffer>>,
    /// `shared_memory_bytes_allocated_`: the sum of the sizes of the buffers.
    shared_memory_bytes_allocated: usize,
    /// `memory_tracker_`. It is `None` for the in-process command buffer.
    memory_tracker: Option<Arc<MemoryTracker>>,
}

impl TransferBufferManager {
    /// `TransferBufferManager(memory_tracker)`.
    pub fn new(memory_tracker: Option<Arc<MemoryTracker>>) -> Self {
        Self {
            registered_buffers: BTreeMap::new(),
            shared_memory_bytes_allocated: 0,
            memory_tracker,
        }
    }

    /// `RegisterTransferBuffer(id, buffer)`. Returns false when the ID is not
    /// positive, or when it is already in use. The buffer is not stored then.
    pub fn register_transfer_buffer(&mut self, id: i32, buffer: Rc<Buffer>) -> bool {
        if id <= 0 {
            return false;
        }

        // Fail if the ID is in use.
        if self.registered_buffers.contains_key(&id) {
            return false;
        }

        // Check buffer alignment is sane.
        debug_assert_eq!(
            buffer.memory().as_ptr() as usize % COMMAND_BUFFER_ENTRY_SIZE,
            0
        );

        self.shared_memory_bytes_allocated += buffer.size() as usize;
        self.registered_buffers.insert(id, buffer);
        true
    }

    /// `DestroyTransferBuffer(id)`. An unknown ID does nothing.
    pub fn destroy_transfer_buffer(&mut self, id: i32) {
        let Some(buffer) = self.registered_buffers.remove(&id) else {
            return;
        };
        debug_assert!(self.shared_memory_bytes_allocated >= buffer.size() as usize);
        self.shared_memory_bytes_allocated = self
            .shared_memory_bytes_allocated
            .saturating_sub(buffer.size() as usize);
    }

    /// `GetTransferBuffer(id)`. ID 0 and unknown IDs give `None`.
    pub fn get_transfer_buffer(&self, id: i32) -> Option<Rc<Buffer>> {
        if id == 0 {
            return None;
        }
        self.registered_buffers.get(&id).cloned()
    }

    /// `shared_memory_bytes_allocated()`.
    pub fn shared_memory_bytes_allocated(&self) -> usize {
        self.shared_memory_bytes_allocated
    }
}

impl Drop for TransferBufferManager {
    /// `~TransferBufferManager()`: releases every buffer, and checks that the
    /// byte count ends at zero.
    fn drop(&mut self) {
        while let Some((_, buffer)) = self.registered_buffers.pop_first() {
            debug_assert!(self.shared_memory_bytes_allocated >= buffer.size() as usize);
            self.shared_memory_bytes_allocated = self
                .shared_memory_bytes_allocated
                .saturating_sub(buffer.size() as usize);
        }
        debug_assert_eq!(self.shared_memory_bytes_allocated, 0);
    }
}

impl MemoryDumpProvider for TransferBufferManager {
    /// `TransferBufferManager::OnMemoryDump`.
    fn on_memory_dump(
        &self,
        args: MemoryDumpArgs,
        pmd: &mut dyn ProcessMemoryDump,
        digest: &dyn Digest,
    ) -> bool {
        let client_id = self.memory_tracker.as_ref().map_or(0, |t| t.client_id());
        let client_tracking_id = self
            .memory_tracker
            .as_ref()
            .map_or(0, |t| t.client_tracing_id());

        if args.level_of_detail == MemoryDumpLevelOfDetail::Background {
            let dump_name = format!("gpu/transfer_memory/client_{client_id}");
            let dump = pmd.create_allocator_dump(&dump_name);
            pmd.add_scalar(
                dump,
                NAME_SIZE,
                UNITS_BYTES,
                self.shared_memory_bytes_allocated as u64,
            );

            // Early out, no need for more detail in a BACKGROUND dump.
            return true;
        }

        for (&buffer_id, buffer) in &self.registered_buffers {
            let dump_name = format!("gpu/transfer_memory/client_{client_id}/buffer_{buffer_id}");
            let dump = pmd.create_allocator_dump(&dump_name);
            pmd.add_scalar(dump, NAME_SIZE, UNITS_BYTES, buffer.size() as u64);

            let shared_memory_guid = buffer.backing().get_guid();
            if !shared_memory_guid.is_zero() {
                pmd.create_shared_memory_ownership_edge(dump, shared_memory_guid, 0);
            } else {
                let guid = get_buffer_guid_for_tracing(digest, client_tracking_id, buffer_id);
                pmd.create_shared_global_allocator_dump(guid);
                pmd.add_ownership_edge(dump, guid, 0);
            }
        }

        true
    }
}

impl TransferBufferManagerBase for TransferBufferManager {
    fn destroy_transfer_buffer(&mut self, id: i32) {
        TransferBufferManager::destroy_transfer_buffer(self, id);
    }

    fn get_transfer_buffer(&mut self, id: i32) -> Option<Rc<Buffer>> {
        TransferBufferManager::get_transfer_buffer(self, id)
    }

    fn register_transfer_buffer(&mut self, id: i32, buffer: Rc<Buffer>) -> bool {
        TransferBufferManager::register_transfer_buffer(self, id, buffer)
    }

    fn shared_memory_bytes_allocated(&self) -> usize {
        TransferBufferManager::shared_memory_bytes_allocated(self)
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::os::fd::OwnedFd;
    use std::sync::atomic::AtomicI32;

    use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
    use chromium_base::token::Token;
    use gpu_command_buffer_s1::buffer::{
        make_memory_buffer, SharedMemoryBufferBacking, WritableSharedMemoryMapping,
    };

    use super::*;

    const BUFFER_SIZE: usize = 1024;

    /// A mapping of memory in this process, which stands in for the operating
    /// system mapping of a shared memory region.
    struct FakeMapping {
        guid: Token,
        size: usize,
        words: Box<[AtomicI32]>,
    }

    impl WritableSharedMemoryMapping for FakeMapping {
        fn guid(&self) -> Token {
            self.guid
        }

        fn size(&self) -> usize {
            self.size
        }

        fn words(&self) -> &[AtomicI32] {
            &self.words
        }
    }

    fn manager() -> TransferBufferManager {
        TransferBufferManager::new(None)
    }

    #[test]
    fn zero_handle_maps_to_null() {
        assert!(manager().get_transfer_buffer(0).is_none());
    }

    #[test]
    fn negative_handle_maps_to_null() {
        assert!(manager().get_transfer_buffer(-1).is_none());
    }

    #[test]
    fn out_of_range_handle_maps_to_null() {
        assert!(manager().get_transfer_buffer(1).is_none());
    }

    #[test]
    fn can_register_transfer_buffer() {
        let mut m = manager();
        let guid = Token { high: 3, low: 7 };
        let region = UnsafeSharedMemoryRegion::new(
            OwnedFd::from(File::open("/dev/null").unwrap()),
            BUFFER_SIZE,
            guid,
        );
        let words: Box<[AtomicI32]> = (0..BUFFER_SIZE / 4).map(|_| AtomicI32::new(0)).collect();
        // The memory of the mapping moves with the box, so its address is the
        // address of the memory of the buffer.
        let words_ptr = words.as_ptr();
        let mapping = FakeMapping {
            guid,
            size: BUFFER_SIZE,
            words,
        };
        let backing = SharedMemoryBufferBacking::new(region, Box::new(mapping));

        assert!(m.register_transfer_buffer(1, Rc::new(Buffer::new(Box::new(backing)))));

        let registered = m.get_transfer_buffer(1).unwrap();
        // Shared-memory ownership is transferred. It should be the same memory.
        assert_eq!(registered.backing().get_memory().as_ptr(), words_ptr);
        assert_eq!(registered.backing().get_guid(), guid);
    }

    #[test]
    fn can_destroy_transfer_buffer() {
        let mut m = manager();
        assert!(m.register_transfer_buffer(1, make_memory_buffer(42, 0)));
        m.destroy_transfer_buffer(1);
        assert!(m.get_transfer_buffer(1).is_none());
        assert_eq!(m.shared_memory_bytes_allocated(), 0);
    }

    #[test]
    fn cannot_reregister_transfer_buffer_id() {
        let mut m = manager();
        assert!(m.register_transfer_buffer(1, make_memory_buffer(42, 0)));
        assert!(!m.register_transfer_buffer(1, make_memory_buffer(42, 0)));
        assert!(!m.register_transfer_buffer(1, make_memory_buffer(42, 0)));
    }

    #[test]
    fn can_reuse_transfer_buffer_id_after_destroying() {
        let mut m = manager();
        assert!(m.register_transfer_buffer(1, make_memory_buffer(42, 0)));
        m.destroy_transfer_buffer(1);
        assert!(m.register_transfer_buffer(1, make_memory_buffer(42, 0)));
    }

    #[test]
    fn destroy_unused_transfer_buffer_id_does_not_crash() {
        manager().destroy_transfer_buffer(1);
    }

    #[test]
    fn cannot_register_null_transfer_buffer() {
        assert!(!manager().register_transfer_buffer(0, make_memory_buffer(42, 0)));
    }

    #[test]
    fn cannot_register_negative_transfer_buffer_id() {
        assert!(!manager().register_transfer_buffer(-1, make_memory_buffer(42, 0)));
    }
}
