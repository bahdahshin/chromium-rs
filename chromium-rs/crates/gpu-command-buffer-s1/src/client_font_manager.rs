// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/client_font_manager.h` and `.cc`.
//!
//! The font manager gives Skia's strike server its discardable handles, and
//! writes the handles and the strike data into a buffer that the service
//! reads. Skia is not in the workspace, so the strike server is a trait that
//! the caller supplies.

use std::collections::{BTreeMap, BTreeSet};
use std::mem::size_of;

use crate::client_discardable_manager::ClientDiscardableManager;
use crate::command_buffer::CommandBuffer;
use crate::discardable_handle::{ClientDiscardableHandleId, SerializableSkiaHandle};
use crate::shared_memory_limits::SysInfo;

/// `SkDiscardableHandleId`: a `uint32_t` in Skia.
pub type SkDiscardableHandleId = u32;

/// `ClientFontManager::kInvalidSkDiscardableHandleId`: the C++ value -1, as an
/// unsigned number.
pub const INVALID_SK_DISCARDABLE_HANDLE_ID: SkDiscardableHandleId = u32::MAX;

/// `SkStrikeServer::DiscardableHandleManager`. The strike server asks it for
/// handles, locks them, and asks whether the service deleted them.
pub trait DiscardableHandleManager {
    /// `createHandle()`: a new handle, which starts locked. Returns
    /// [`INVALID_SK_DISCARDABLE_HANDLE_ID`] on failure.
    fn create_handle(&mut self) -> SkDiscardableHandleId;
    /// `lockHandle(handle_id)`: true if the handle is locked.
    fn lock_handle(&mut self, handle_id: SkDiscardableHandleId) -> bool;
    /// `isHandleDeleted(handle_id)`: true if the handle is deleted.
    fn is_handle_deleted(&mut self, handle_id: SkDiscardableHandleId) -> bool;
}

/// `SkStrikeServer`: the Skia server of glyph strikes. It calls the handle
/// manager while it works, so the manager is passed to it.
pub trait SkStrikeServer {
    /// `writeStrikeData(data)`: appends the strike data to `data`.
    fn write_strike_data(&mut self, manager: &mut dyn DiscardableHandleManager, data: &mut Vec<u8>);
}

/// `gpu::raster::ClientFontManager::Client`: maps the buffer that the font data
/// is written to.
pub trait Client {
    /// `MapFontBuffer(size)`: a buffer of `size` bytes in shared memory. Returns
    /// an empty slice on failure.
    fn map_font_buffer(&mut self, size: u32) -> &mut [u8];
}

/// The handle state of the font manager: the handles it has and their locks.
/// It is the `DiscardableHandleManager` that the strike server uses.
struct HandleState<'a> {
    command_buffer: &'a mut dyn CommandBuffer,
    last_allocated_handle_id: SkDiscardableHandleId,
    client_discardable_manager: ClientDiscardableManager,
    discardable_handle_map: BTreeMap<SkDiscardableHandleId, ClientDiscardableHandleId>,
    last_serialized_handle_id: SkDiscardableHandleId,
    locked_handles: BTreeSet<SkDiscardableHandleId>,
}

impl DiscardableHandleManager for HandleState<'_> {
    fn create_handle(&mut self) -> SkDiscardableHandleId {
        let client_handle = self
            .client_discardable_manager
            .create_handle(&mut *self.command_buffer);
        if client_handle.is_null() {
            return INVALID_SK_DISCARDABLE_HANDLE_ID;
        }
        self.last_allocated_handle_id = self.last_allocated_handle_id.wrapping_add(1);
        let handle_id = self.last_allocated_handle_id;
        self.discardable_handle_map.insert(handle_id, client_handle);
        // Handles start with a ref-count.
        self.locked_handles.insert(handle_id);
        handle_id
    }

    fn lock_handle(&mut self, handle_id: SkDiscardableHandleId) -> bool {
        // Already locked.
        if self.locked_handles.contains(&handle_id) {
            return true;
        }
        let Some(&client_handle_id) = self.discardable_handle_map.get(&handle_id) else {
            return false;
        };
        if self
            .client_discardable_manager
            .lock_handle(client_handle_id)
        {
            self.locked_handles.insert(handle_id);
            return true;
        }
        self.discardable_handle_map.remove(&handle_id);
        false
    }

    fn is_handle_deleted(&mut self, handle_id: SkDiscardableHandleId) -> bool {
        let Some(&client_handle_id) = self.discardable_handle_map.get(&handle_id) else {
            return true;
        };
        if self
            .client_discardable_manager
            .handle_is_deleted(client_handle_id)
        {
            self.discardable_handle_map.remove(&handle_id);
            return true;
        }
        false
    }
}

/// `gpu::raster::ClientFontManager`.
pub struct ClientFontManager<'a> {
    client: &'a mut dyn Client,
    handles: HandleState<'a>,
    strike_server: Box<dyn SkStrikeServer>,
}

/// The alignment of a `uint32_t`, which is also that of the handle structs.
const U32_ALIGNMENT: usize = 4;
/// The size of a `SerializableSkiaHandle`, in bytes.
const SERIALIZABLE_SKIA_HANDLE_SIZE: u32 = size_of::<SerializableSkiaHandle>() as u32;
/// The alignment of the strike data.
const SKIA_DATA_ALIGNMENT: usize = 16;

impl<'a> ClientFontManager<'a> {
    /// `ClientFontManager(client, command_buffer)`. The strike server is passed
    /// in, since the caller builds it in Rust. The client discardable manager
    /// needs the system's allocation granularity, from `sys_info`.
    pub fn new(
        client: &'a mut dyn Client,
        command_buffer: &'a mut dyn CommandBuffer,
        sys_info: &dyn SysInfo,
        strike_server: Box<dyn SkStrikeServer>,
    ) -> Self {
        Self {
            client,
            handles: HandleState {
                command_buffer,
                last_allocated_handle_id: 0,
                client_discardable_manager: ClientDiscardableManager::new(sys_info),
                discardable_handle_map: BTreeMap::new(),
                last_serialized_handle_id: 0,
                locked_handles: BTreeSet::new(),
            },
            strike_server,
        }
    }

    /// `createHandle()`: see [`DiscardableHandleManager::create_handle`].
    pub fn create_handle(&mut self) -> SkDiscardableHandleId {
        self.handles.create_handle()
    }

    /// `lockHandle(handle_id)`: see [`DiscardableHandleManager::lock_handle`].
    pub fn lock_handle(&mut self, handle_id: SkDiscardableHandleId) -> bool {
        self.handles.lock_handle(handle_id)
    }

    /// `isHandleDeleted(handle_id)`: see [`DiscardableHandleManager::is_handle_deleted`].
    pub fn is_handle_deleted(&mut self, handle_id: SkDiscardableHandleId) -> bool {
        self.handles.is_handle_deleted(handle_id)
    }

    /// `strike_server()`: the strike server, and the handle manager that it
    /// uses. The C++ strike server holds the manager itself.
    pub fn strike_server(
        &mut self,
    ) -> (&mut dyn SkStrikeServer, &mut dyn DiscardableHandleManager) {
        (self.strike_server.as_mut(), &mut self.handles)
    }

    /// `Serialize()`: writes the new handles, the locked handles and the strike
    /// data into the font buffer that the client maps. It does nothing when
    /// there is nothing new. If the client does not map a buffer that is big
    /// enough, nothing is written and the state is kept.
    ///
    /// # Panics
    ///
    /// Panics if a handle in the new range has no client handle, which the
    /// C++ `CHECK` also treats as a bug.
    pub fn serialize(&mut self) {
        let mut strike_data = Vec::new();
        self.strike_server
            .write_strike_data(&mut self.handles, &mut strike_data);
        let handles = &mut self.handles;
        let num_handles_created = handles
            .last_allocated_handle_id
            .wrapping_sub(handles.last_serialized_handle_id);
        if strike_data.is_empty() && num_handles_created == 0 && handles.locked_handles.is_empty() {
            // No font data to serialize.
            return;
        }
        // The size of the serialized data, with the padding of each part.
        let Some(bytes_required) = bytes_required(
            strike_data.len(),
            num_handles_created,
            handles.locked_handles.len(),
        ) else {
            // The C++ logs a fatal error here.
            return;
        };
        // Allocate memory.
        let memory = self.client.map_font_buffer(bytes_required);
        if memory.is_empty() {
            // We are likely in a context loss situation if mapped memory
            // allocation for the font buffer failed.
            return;
        }
        let written = write_font_data(memory, handles, &strike_data, num_handles_created);
        if written.is_none() {
            return;
        }
        // Reset all state for what has been serialized.
        handles.last_serialized_handle_id = handles.last_allocated_handle_id;
        handles.locked_handles.clear();
    }
}

/// The number of bytes that `Serialize` writes, with the alignment padding of
/// each part, or `None` if it does not fit in 32 bits.
fn bytes_required(strike_len: usize, num_handles_created: u32, num_locked: usize) -> Option<u32> {
    let mut total: u32 = 0;
    // Skia data size: the count, then the data with its alignment.
    total = total.checked_add(size_of::<u32>() as u32 + U32_ALIGNMENT as u32 + 16)?;
    total = total.checked_add(u32::try_from(strike_len).ok()?)?;
    // The number of handles created, then the SerializableSkiaHandles.
    total =
        total.checked_add(size_of::<u32>() as u32 + U32_ALIGNMENT as u32 + U32_ALIGNMENT as u32)?;
    total = total.checked_add(num_handles_created.checked_mul(SERIALIZABLE_SKIA_HANDLE_SIZE)?)?;
    // The number of handles locked, then their IDs.
    total =
        total.checked_add(size_of::<u32>() as u32 + U32_ALIGNMENT as u32 + U32_ALIGNMENT as u32)?;
    total = total.checked_add(u32::try_from(num_locked).ok()?.checked_mul(4)?)?;
    Some(total)
}

/// Writes the parts of `Serialize` into `memory`. Returns `None` if the memory
/// is too small for them.
fn write_font_data(
    memory: &mut [u8],
    handles: &HandleState<'_>,
    strike_data: &[u8],
    num_handles_created: u32,
) -> Option<()> {
    let mut serializer = Serializer::new(memory);
    // Serialize all new handles.
    serializer.write_u32(num_handles_created)?;
    let first = handles.last_serialized_handle_id.wrapping_add(1);
    for handle_id in first..=handles.last_allocated_handle_id {
        let Some(client_handle_id) = handles.discardable_handle_map.get(&handle_id) else {
            panic!("a handle that was created is not in the map");
        };
        // A new handle is locked, so it must be valid here.
        let client_handle = handles
            .client_discardable_manager
            .get_handle(*client_handle_id);
        debug_assert!(client_handle.is_valid());
        let handle = SerializableSkiaHandle::new(
            handle_id,
            client_handle.shm_id() as u32,
            client_handle.byte_offset(),
        );
        serializer.write_handle(&handle)?;
    }
    // Serialize all locked handle IDs, so the raster unlocks them when done.
    let num_locked_handles = u32::try_from(handles.locked_handles.len()).ok()?;
    serializer.write_u32(num_locked_handles)?;
    for handle_id in &handles.locked_handles {
        serializer.write_u32(*handle_id)?;
    }
    // Serialize the skia data.
    let skia_data_size = u32::try_from(strike_data.len()).ok()?;
    serializer.write_u32(skia_data_size)?;
    serializer.write_data(strike_data, SKIA_DATA_ALIGNMENT)?;
    Some(())
}

/// `(anonymous)::Serializer`: writes values into a buffer, each one aligned to
/// its own alignment in the address space.
struct Serializer<'m> {
    memory: &'m mut [u8],
}

impl<'m> Serializer<'m> {
    fn new(memory: &'m mut [u8]) -> Self {
        Self { memory }
    }

    fn write_u32(&mut self, value: u32) -> Option<()> {
        self.write_data(&value.to_ne_bytes(), U32_ALIGNMENT)
    }

    fn write_handle(&mut self, handle: &SerializableSkiaHandle) -> Option<()> {
        let mut bytes = [0u8; 12];
        bytes[0..4].copy_from_slice(&handle.handle_id.to_ne_bytes());
        bytes[4..8].copy_from_slice(&handle.shm_id.to_ne_bytes());
        bytes[8..12].copy_from_slice(&handle.byte_offset.to_ne_bytes());
        self.write_data(&bytes, U32_ALIGNMENT)
    }

    /// `WriteData(input, alignment)`: pads to `alignment` in the address space,
    /// then copies `input`. Returns `None` if the memory is too small.
    fn write_data(&mut self, input: &[u8], alignment: usize) -> Option<()> {
        let padding = self.align_memory(input.len(), alignment)?;
        let memory = std::mem::take(&mut self.memory);
        let (_, rest) = memory.split_at_mut(padding);
        if input.is_empty() {
            self.memory = rest;
            return Some(());
        }
        let (head, tail) = rest.split_at_mut(input.len());
        head.copy_from_slice(input);
        self.memory = tail;
        Some(())
    }

    /// `AlignMemory(size, alignment)`: the padding that is needed, if the memory
    /// with `size` bytes after it fits. Returns `None` if it does not fit.
    fn align_memory(&self, size: usize, alignment: usize) -> Option<usize> {
        debug_assert!(alignment.is_power_of_two());
        let address = self.memory.as_ptr() as usize;
        let padding = address.next_multiple_of(alignment) - address;
        let needed = padding.checked_add(size)?;
        (needed <= self.memory.len()).then_some(padding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{make_memory_buffer, Buffer};
    use crate::command_buffer::State;
    use crate::constants::error::ContextLostReason;
    use crate::constants::TransferBufferAllocationOption;
    use std::rc::Rc;

    struct FakeSysInfo;

    impl SysInfo for FakeSysInfo {
        fn amount_of_total_physical_memory(&self) -> u64 {
            8 << 30
        }
        fn vm_allocation_granularity(&self) -> usize {
            4096
        }
    }

    struct FakeCommandBuffer {
        next_id: i32,
    }

    impl CommandBuffer for FakeCommandBuffer {
        fn get_last_state(&mut self) -> State {
            unreachable!("not used by the font manager")
        }
        fn flush(&mut self, _put_offset: i32) {
            unreachable!("not used by the font manager")
        }
        fn ordering_barrier(&mut self, _put_offset: i32) {
            unreachable!("not used by the font manager")
        }
        fn wait_for_token_in_range(&mut self, _start: i32, _end: i32) -> State {
            unreachable!("not used by the font manager")
        }
        fn wait_for_get_offset_in_range(&mut self, _count: u32, _start: i32, _end: i32) -> State {
            unreachable!("not used by the font manager")
        }
        fn set_get_buffer(&mut self, _transfer_buffer_id: i32) {
            unreachable!("not used by the font manager")
        }
        fn create_transfer_buffer(
            &mut self,
            size: u32,
            alignment: u32,
            _option: TransferBufferAllocationOption,
        ) -> (Option<Rc<Buffer>>, i32) {
            let id = self.next_id;
            self.next_id += 1;
            (Some(make_memory_buffer(size, alignment)), id)
        }
        fn destroy_transfer_buffer(&mut self, _id: i32) {}
        fn force_lost_context(&mut self, _reason: ContextLostReason) {}
    }

    /// A strike server that makes some handles and writes fixed data.
    struct FakeStrikeServer {
        data: Vec<u8>,
        handles_made: u32,
    }

    impl SkStrikeServer for FakeStrikeServer {
        fn write_strike_data(
            &mut self,
            manager: &mut dyn DiscardableHandleManager,
            data: &mut Vec<u8>,
        ) {
            for _ in 0..self.handles_made {
                manager.create_handle();
            }
            data.extend_from_slice(&self.data);
        }
    }

    /// A client whose buffer starts on a 16 byte boundary, so that the layout
    /// is the same on every run. It maps at most `max` bytes.
    struct FakeClient {
        memory: Vec<u8>,
        start: usize,
        max: usize,
    }

    impl Client for FakeClient {
        fn map_font_buffer(&mut self, size: u32) -> &mut [u8] {
            let size = size as usize;
            if size > self.max {
                return &mut [];
            }
            self.memory = vec![0; size + 16];
            self.start = (16 - self.memory.as_ptr() as usize % 16) % 16;
            let start = self.start;
            &mut self.memory[start..start + size]
        }
    }

    fn read_u32(memory: &[u8], offset: usize) -> u32 {
        let bytes = [
            memory[offset],
            memory[offset + 1],
            memory[offset + 2],
            memory[offset + 3],
        ];
        u32::from_ne_bytes(bytes)
    }

    #[test]
    fn serialize_writes_new_handles_locked_handles_and_strike_data() {
        let mut command_buffer = FakeCommandBuffer { next_id: 1 };
        let mut client = FakeClient {
            memory: Vec::new(),
            start: 0,
            max: 4096,
        };
        let strike = FakeStrikeServer {
            data: vec![0xaa, 0xbb, 0xcc],
            handles_made: 2,
        };
        let mut manager = ClientFontManager::new(
            &mut client,
            &mut command_buffer,
            &FakeSysInfo,
            Box::new(strike),
        );
        manager.serialize();
        let memory = &client.memory[client.start..];
        // The handle count, then (ID, shm_id, byte offset) for each new handle.
        assert_eq!(read_u32(memory, 0), 2);
        assert_eq!(read_u32(memory, 4), 1);
        assert_eq!(read_u32(memory, 8), 1);
        assert_eq!(read_u32(memory, 12), 0);
        assert_eq!(read_u32(memory, 16), 2);
        assert_eq!(read_u32(memory, 20), 1);
        assert_eq!(read_u32(memory, 24), 4);
        // The locked handle IDs, then the size of the strike data. The data
        // starts at a multiple of 16, after 4 bytes of padding.
        assert_eq!(read_u32(memory, 28), 2);
        assert_eq!(read_u32(memory, 32), 1);
        assert_eq!(read_u32(memory, 36), 2);
        assert_eq!(read_u32(memory, 40), 3);
        assert_eq!(&memory[48..51], &[0xaa, 0xbb, 0xcc]);
    }

    #[test]
    fn serialize_with_nothing_new_writes_nothing() {
        let mut command_buffer = FakeCommandBuffer { next_id: 1 };
        let mut client = FakeClient {
            memory: Vec::new(),
            start: 0,
            max: 4096,
        };
        let strike = FakeStrikeServer {
            data: Vec::new(),
            handles_made: 0,
        };
        let mut manager = ClientFontManager::new(
            &mut client,
            &mut command_buffer,
            &FakeSysInfo,
            Box::new(strike),
        );
        manager.serialize();
        assert!(client.memory.is_empty());
    }

    /// A client that refuses the first buffer it is asked for, as a context
    /// loss does, and maps the buffers after that.
    struct RefuseFirstClient {
        inner: FakeClient,
        refused: bool,
    }

    impl Client for RefuseFirstClient {
        fn map_font_buffer(&mut self, size: u32) -> &mut [u8] {
            if !self.refused {
                self.refused = true;
                return &mut [];
            }
            self.inner.map_font_buffer(size)
        }
    }

    #[test]
    fn a_refused_buffer_keeps_the_state_for_the_next_serialize() {
        let mut command_buffer = FakeCommandBuffer { next_id: 1 };
        let mut client = RefuseFirstClient {
            inner: FakeClient {
                memory: Vec::new(),
                start: 0,
                max: 4096,
            },
            refused: false,
        };
        let strike = FakeStrikeServer {
            data: vec![1, 2, 3],
            handles_made: 1,
        };
        {
            let mut manager = ClientFontManager::new(
                &mut client,
                &mut command_buffer,
                &FakeSysInfo,
                Box::new(strike),
            );
            // The first buffer is refused, so nothing is written or reset.
            manager.serialize();
            // The second serialize sees the handle of the first one as new, so
            // both handles are written.
            manager.serialize();
        }
        assert!(client.refused);
        let memory = &client.inner.memory[client.inner.start..];
        assert_eq!(read_u32(memory, 0), 2);
        assert_eq!(read_u32(memory, 4), 1);
        assert_eq!(read_u32(memory, 8), 1);
        assert_eq!(read_u32(memory, 12), 0);
        assert_eq!(read_u32(memory, 16), 2);
        assert_eq!(read_u32(memory, 20), 1);
        assert_eq!(read_u32(memory, 24), 4);
        assert_eq!(read_u32(memory, 28), 2);
        assert_eq!(read_u32(memory, 32), 1);
        assert_eq!(read_u32(memory, 36), 2);
        assert_eq!(read_u32(memory, 40), 3);
        assert_eq!(&memory[48..51], &[1, 2, 3]);
    }

    #[test]
    fn handles_are_locked_and_deleted_through_the_manager() {
        let mut command_buffer = FakeCommandBuffer { next_id: 1 };
        let mut client = FakeClient {
            memory: Vec::new(),
            start: 0,
            max: 4096,
        };
        let strike = FakeStrikeServer {
            data: Vec::new(),
            handles_made: 0,
        };
        let mut manager = ClientFontManager::new(
            &mut client,
            &mut command_buffer,
            &FakeSysInfo,
            Box::new(strike),
        );
        let handle_id = manager.create_handle();
        assert_ne!(handle_id, INVALID_SK_DISCARDABLE_HANDLE_ID);
        // Created handles start locked, so locking them again succeeds.
        assert!(manager.lock_handle(handle_id));
        assert!(!manager.is_handle_deleted(handle_id));
        assert!(manager.is_handle_deleted(handle_id + 100));
        assert!(!manager.lock_handle(handle_id + 100));
    }

    #[test]
    fn bytes_required_adds_padding_and_checks_overflow() {
        assert_eq!(bytes_required(0, 0, 0), Some(24 + 12 + 12));
        assert_eq!(bytes_required(3, 2, 2), Some(24 + 3 + 12 + 24 + 12 + 8));
        assert_eq!(bytes_required(0, u32::MAX, 0), None);
    }

    #[test]
    fn serializer_pads_each_write_to_its_alignment() {
        let mut buffer = [0u8; 64];
        let start = (16 - buffer.as_ptr() as usize % 16) % 16;
        let mut serializer = Serializer::new(&mut buffer[start..]);
        assert!(serializer.write_data(&[1], 1).is_some());
        assert!(serializer.write_data(&[2, 2], 16).is_some());
        // A write that does not fit is refused.
        assert!(serializer.write_data(&[0; 64], 4).is_none());
        // The second write starts at a multiple of 16 in the address space.
        assert_eq!(buffer[start + 16], 2);
        assert_eq!(buffer[start + 17], 2);
    }
}
