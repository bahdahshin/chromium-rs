// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/service_font_manager.h` and `.cc`.
//!
//! The service side of the font cache. The client writes new glyph strikes and
//! handles into shared memory, and this manager reads them, keeps the handles,
//! and deletes them when Skia no longer needs them.
//!
//! Skia is not ported. Its strike client is the trait [`SkStrikeClient`], and
//! the handle manager that it calls is [`SkDiscardableHandleManagerClient`].
//! The C++ class is shared between threads with a lock. Here it is held in an
//! `Rc` and runs on one thread, since the buffers it reads are `Rc`s too.

use std::cell::{Cell, RefCell};
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::thread::{self, ThreadId};

use chromium_base::token::Random;
use components_crash_s1::crash_key::{CrashKeyString, ScopedCrashKeyString};
use gpu_command_buffer_s1::buffer::Buffer;
use gpu_command_buffer_s1::client_font_manager::SkDiscardableHandleId;
use gpu_command_buffer_s1::discardable_handle::{
    DiscardableHandleBase, SerializableSkiaHandle, ServiceDiscardableHandle,
};

/// `SkStrikeClient::CacheMissType`.
pub type CacheMissType = u32;

/// `SkStrikeClient::ReadFailureData`: the sizes that Skia reports when it cannot
/// read the data of a strike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadFailureData {
    /// `memorySize`.
    pub memory_size: u64,
    /// `bytesRead`.
    pub bytes_read: u64,
    /// `typefaceSize`.
    pub typeface_size: u64,
    /// `strikeCount`.
    pub strike_count: u64,
    /// `glyphImagesCount`.
    pub glyph_images_count: u64,
    /// `glyphPathsCount`.
    pub glyph_paths_count: u64,
}

/// `SkStrikeClient::DiscardableHandleManager`: the handle manager that the
/// strike client calls. It is implemented by [`ServiceFontManager`].
pub trait SkDiscardableHandleManagerClient {
    /// `deleteHandle(handle_id)`: true when the strike of the handle may be
    /// deleted.
    fn delete_handle(&self, handle_id: SkDiscardableHandleId) -> bool;

    /// `notifyCacheMiss(type, fontSize)`.
    fn notify_cache_miss(&self, cache_miss_type: CacheMissType, font_size: i32);

    /// `notifyReadFailure(data)`.
    fn notify_read_failure(&self, data: &ReadFailureData);
}

/// `SkStrikeClient`: reads the strike data that the client writes.
pub trait SkStrikeClient {
    /// `readStrikeData(data, size)`: returns false when the data is not valid.
    fn read_strike_data(&self, data: &[u8]) -> bool;
}

/// `gpu::ServiceFontManager::Client`: the buffers of the shared memory, and the
/// progress reports.
pub trait Client {
    /// `GetShmBuffer(shm_id)`. `None` is the null buffer of the C++.
    fn get_shm_buffer(&self, shm_id: u32) -> Option<Rc<Buffer>>;

    /// `ReportProgress()`.
    fn report_progress(&self);
}

/// The services that the font manager uses: the random numbers for the crash
/// dumps, the crash dump, and the Skia strike client.
pub trait ServiceFontEnvironment {
    /// `base::RandIntInclusive`, for choosing which cache misses to report.
    fn random(&self) -> &dyn Random;

    /// `base::debug::DumpWithoutCrashing()`.
    fn dump_without_crashing(&self);

    /// Makes the Skia strike client, which calls `manager` for the handles.
    fn new_strike_client(
        &self,
        manager: Box<dyn SkDiscardableHandleManagerClient>,
    ) -> Box<dyn SkStrikeClient>;
}

/// The crash key of a cache miss.
static OOP_CACHE_MISS: CrashKeyString<64> = CrashKeyString::new("oop_cache_miss");

/// The crash key of a read failure.
static OOP_READ_FAILURE: CrashKeyString<128> = CrashKeyString::new("oop_read_failure");

/// The most dumps that one manager reports.
const MAX_DUMPS: u32 = 5;

/// The alignment of the strike data in the shared memory.
const SKIA_DATA_ALIGNMENT: usize = 16;

/// The alignment of a 32-bit value in the shared memory.
const U32_ALIGNMENT: usize = 4;

/// `ServiceFontManager::SkiaDiscardableManager`: the handle manager of the
/// strike client. It holds the font manager weakly, since the font manager owns
/// the strike client.
struct SkiaDiscardableManager {
    font_manager: Weak<ServiceFontManager>,
    dump_count: Cell<u32>,
    env: Rc<dyn ServiceFontEnvironment>,
}

impl SkDiscardableHandleManagerClient for SkiaDiscardableManager {
    /// `deleteHandle(handle_id)`. Without a font manager there is nothing to
    /// delete, so it succeeds.
    fn delete_handle(&self, handle_id: SkDiscardableHandleId) -> bool {
        match self.font_manager.upgrade() {
            Some(font_manager) => font_manager.delete_handle(handle_id),
            None => true,
        }
    }

    /// `notifyCacheMiss(type, fontSize)`. The C++ build with `DCHECK` on
    /// reports the miss as `NOTREACHED()`, which is not ported. Otherwise a
    /// random one in a hundred of the first few misses is dumped, unless the
    /// dump is disabled.
    fn notify_cache_miss(&self, cache_miss_type: CacheMissType, font_size: i32) {
        let Some(font_manager) = self.font_manager.upgrade() else {
            return;
        };
        if self.dump_count.get() < MAX_DUMPS
            && self.env.random().int_in(1, 100) == 1
            && !font_manager.disable_oopr_debug_crash_dump()
        {
            let value = format!("type: {cache_miss_type}, fontSize: {font_size}");
            let _scoper = ScopedCrashKeyString::new(&OOP_CACHE_MISS, value.as_bytes());
            self.env.dump_without_crashing();
            self.dump_count.set(self.dump_count.get() + 1);
        }
    }

    /// `notifyReadFailure(data)`.
    fn notify_read_failure(&self, data: &ReadFailureData) {
        if self.dump_count.get() >= MAX_DUMPS {
            return;
        }
        let value = format!(
            "ms: {}, br: {}, ts: {}, sc: {}, gic: {}, gpc: {}",
            data.memory_size,
            data.bytes_read,
            data.typeface_size,
            data.strike_count,
            data.glyph_images_count,
            data.glyph_paths_count
        );
        let _scoper = ScopedCrashKeyString::new(&OOP_READ_FAILURE, value.as_bytes());
        self.dump_count.set(self.dump_count.get() + 1);
        self.env.dump_without_crashing();
    }
}

/// A handle that the service keeps, and how many times the GPU service has
/// locked it. `ServiceFontManager::Handle`.
struct Handle {
    handle: ServiceDiscardableHandle,
    /// The lock count held by the GPU service.
    ref_count: i32,
}

impl Handle {
    fn new(handle: ServiceDiscardableHandle) -> Self {
        Self {
            handle,
            ref_count: 0,
        }
    }

    /// `Unlock()`.
    fn unlock(&mut self) {
        self.ref_count = self.ref_count.wrapping_sub(1);
        self.handle.unlock();
    }

    /// `Lock()`.
    fn lock(&mut self) {
        self.ref_count = self.ref_count.wrapping_add(1);
    }

    /// `Delete()`.
    fn delete(&self) -> bool {
        self.handle.delete()
    }

    /// `ref_count()`.
    fn ref_count(&self) -> i32 {
        self.ref_count
    }

    /// `IsLocked()`, which the C++ tests use.
    #[cfg(test)]
    fn is_locked(&self) -> bool {
        self.handle.is_locked_for_testing()
    }
}

/// `gpu::ServiceFontManager`: the service's handles and strikes of the font
/// cache.
pub struct ServiceFontManager {
    /// `client_`: the client of the shared memory. Set to `None` by
    /// [`ServiceFontManager::destroy`].
    client: RefCell<Option<Weak<dyn Client>>>,
    /// `client_thread_id_`.
    client_thread_id: ThreadId,
    /// `strike_client_`: `None` after `destroy`.
    strike_client: RefCell<Option<Rc<dyn SkStrikeClient>>>,
    /// `discardable_handle_map_`: by the Skia handle ID.
    discardable_handle_map: RefCell<BTreeMap<SkDiscardableHandleId, Handle>>,
    /// `destroyed_`.
    destroyed: Cell<bool>,
    /// `disable_oopr_debug_crash_dump_`.
    disable_oopr_debug_crash_dump: bool,
}

impl ServiceFontManager {
    /// `ServiceFontManager(client, disable_oopr_debug_crash_dump)`. The strike
    /// client is made by `env`, and it calls the new manager for the handles.
    pub fn new(
        client: Weak<dyn Client>,
        disable_oopr_debug_crash_dump: bool,
        env: Rc<dyn ServiceFontEnvironment>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak| {
            let manager = Box::new(SkiaDiscardableManager {
                font_manager: weak.clone(),
                dump_count: Cell::new(0),
                env: Rc::clone(&env),
            });
            let strike_client: Rc<dyn SkStrikeClient> = Rc::from(env.new_strike_client(manager));
            Self {
                client: RefCell::new(Some(client)),
                client_thread_id: thread::current().id(),
                strike_client: RefCell::new(Some(strike_client)),
                discardable_handle_map: RefCell::new(BTreeMap::new()),
                destroyed: Cell::new(false),
                disable_oopr_debug_crash_dump,
            }
        })
    }

    /// `Destroy()`: forgets the client and the strike client. The handles are
    /// kept until they are deleted.
    pub fn destroy(&self) {
        // Taken out and dropped with no borrow held.
        let client = self.client.replace(None);
        drop(client);
        let strike_client = self.strike_client.replace(None);
        drop(strike_client);
        self.destroyed.set(true);
    }

    /// `Deserialize(memory, locked_handles)`: reads the handles and the strike
    /// data that the client wrote. The IDs of the handles that are locked are
    /// put in `locked_handles`, which must be empty. Returns false when the data
    /// is not valid.
    ///
    /// `memory` is read once, as bytes, where the C++ reads volatile memory.
    pub fn deserialize(
        &self,
        memory: &[u8],
        locked_handles: &mut Vec<SkDiscardableHandleId>,
    ) -> bool {
        debug_assert_eq!(self.client_thread_id, thread::current().id());
        debug_assert!(locked_handles.is_empty());
        debug_assert!(!self.destroyed.get());

        let mut deserializer = Deserializer::new(memory);

        // All new handles.
        let Some(new_handles_created) = deserializer.read_u32() else {
            return false;
        };
        for _ in 0..new_handles_created {
            let Some(handle) = deserializer.read_serializable_skia_handle() else {
                return false;
            };
            let buffer = self
                .client
                .borrow()
                .as_ref()
                .and_then(Weak::upgrade)
                .and_then(|client| client.get_shm_buffer(handle.shm_id));
            if !DiscardableHandleBase::validate_parameters(buffer.as_deref(), handle.byte_offset) {
                return false;
            }
            let service_handle =
                ServiceDiscardableHandle::new(buffer, handle.byte_offset, handle.shm_id as i32);
            if !self.add_handle(handle.handle_id, service_handle) {
                return false;
            }
        }

        // All locked handles.
        let Some(num_locked_handles) = deserializer.read_u32() else {
            return false;
        };
        // Loosely avoid extremely large, but fake, numbers of locked handles.
        // The length is that of the whole memory, as in the C++.
        if memory.len() / size_of::<SkDiscardableHandleId>() < num_locked_handles as usize {
            return false;
        }
        locked_handles.resize(num_locked_handles as usize, 0);
        for locked_handle in locked_handles.iter_mut() {
            let Some(handle_id) = deserializer.read_u32() else {
                return false;
            };
            *locked_handle = handle_id;
            let mut map = self.discardable_handle_map.borrow_mut();
            match map.get_mut(&handle_id) {
                Some(handle) => handle.lock(),
                None => {
                    // The C++ logs this. The other handles are still read.
                }
            }
        }

        // Skia font data.
        let Some(skia_data_size) = deserializer.read_u32() else {
            return false;
        };
        let Some(strike_client) = self.strike_client.borrow().clone() else {
            return false;
        };
        deserializer.read_strike_data(strike_client.as_ref(), skia_data_size)
    }

    /// `Unlock(handles)`: undoes one lock of each handle. Returns false at the
    /// first handle that is not known, which leaves the ones before it
    /// unlocked.
    pub fn unlock(&self, handles: &[SkDiscardableHandleId]) -> bool {
        let mut map = self.discardable_handle_map.borrow_mut();
        for handle_id in handles {
            match map.get_mut(handle_id) {
                None => return false,
                Some(handle) => handle.unlock(),
            }
        }
        true
    }

    /// `strike_client()`: the Skia strike client, or `None` after `destroy`.
    pub fn strike_client(&self) -> Option<Rc<dyn SkStrikeClient>> {
        self.strike_client.borrow().clone()
    }

    /// `disable_oopr_debug_crash_dump()`.
    pub fn disable_oopr_debug_crash_dump(&self) -> bool {
        self.disable_oopr_debug_crash_dump
    }

    /// `AddHandle(handle_id, handle)`: false if the ID is already known.
    fn add_handle(
        &self,
        handle_id: SkDiscardableHandleId,
        handle: ServiceDiscardableHandle,
    ) -> bool {
        match self.discardable_handle_map.borrow_mut().entry(handle_id) {
            Entry::Vacant(entry) => {
                entry.insert(Handle::new(handle));
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    /// `DeleteHandle(handle_id)`. Deleting a handle that is not known succeeds,
    /// after the progress is reported. A handle that is still locked is not
    /// deleted, unless the font manager has been destroyed.
    fn delete_handle(&self, handle_id: SkDiscardableHandleId) -> bool {
        // If the renderer is destroyed, only the local count is checked.
        let report_progress =
            thread::current().id() == self.client_thread_id && !self.destroyed.get();
        let deleted = {
            let map = self.discardable_handle_map.borrow();
            map.get(&handle_id).map(|handle| {
                if self.destroyed.get() {
                    handle.ref_count() == 0
                } else {
                    handle.delete()
                }
            })
        };
        let Some(deleted) = deleted else {
            // The C++ logs an invalid handle ID here.
            if report_progress {
                self.report_progress();
            }
            return true;
        };
        if !deleted {
            return false;
        }
        let removed = self.discardable_handle_map.borrow_mut().remove(&handle_id);
        if let Some(handle) = removed.as_ref() {
            debug_assert_eq!(handle.ref_count(), 0);
        }
        drop(removed);
        if report_progress {
            self.report_progress();
        }
        true
    }

    /// `client_->ReportProgress()`.
    fn report_progress(&self) {
        let client = self.client.borrow().as_ref().and_then(Weak::upgrade);
        debug_assert!(client.is_some());
        if let Some(client) = client {
            client.report_progress();
        }
    }
}

impl Drop for ServiceFontManager {
    /// `~ServiceFontManager()`: `Destroy()` must have been called. Handles that
    /// are left are logged in C++, and are dropped here.
    fn drop(&mut self) {
        debug_assert!(self.destroyed.get());
    }
}

/// `(anonymous)::Deserializer`: reads values from the shared memory. Each value
/// is aligned to its own alignment, as the C++ does, by the address of the
/// memory that it reads.
struct Deserializer<'a> {
    memory: &'a [u8],
}

impl<'a> Deserializer<'a> {
    fn new(memory: &'a [u8]) -> Self {
        Self { memory }
    }

    /// `AlignMemory(alignment)`: skips the padding up to the alignment.
    fn align_memory(&mut self, alignment: usize) -> bool {
        // Due to the math below, the alignment must be a power of two.
        debug_assert!(alignment.is_power_of_two());
        let address = self.memory.as_ptr() as usize;
        let Some(aligned) = address.checked_next_multiple_of(alignment) else {
            return false;
        };
        let padding = aligned - address;
        if padding > self.memory.len() {
            return false;
        }
        match self.memory.get(padding..) {
            Some(rest) => {
                self.memory = rest;
                true
            }
            None => false,
        }
    }

    /// Takes the first `size` bytes of the memory.
    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let (taken, rest) = (self.memory.get(..size)?, self.memory.get(size..)?);
        self.memory = rest;
        Some(taken)
    }

    /// `Read<uint32_t>`.
    fn read_u32(&mut self) -> Option<u32> {
        if !self.align_memory(U32_ALIGNMENT) {
            return None;
        }
        let bytes = self.take(size_of::<u32>())?;
        let mut value = [0u8; 4];
        value.copy_from_slice(bytes);
        Some(u32::from_ne_bytes(value))
    }

    /// `Read<SerializableSkiaHandle>`: three 32-bit values.
    fn read_serializable_skia_handle(&mut self) -> Option<SerializableSkiaHandle> {
        if !self.align_memory(U32_ALIGNMENT) {
            return None;
        }
        let bytes = self.take(3 * size_of::<u32>())?;
        let word = |index: usize| -> Option<u32> {
            let mut value = [0u8; 4];
            value.copy_from_slice(bytes.get(index * 4..index * 4 + 4)?);
            Some(u32::from_ne_bytes(value))
        };
        Some(SerializableSkiaHandle::new(word(0)?, word(1)?, word(2)?))
    }

    /// `ReadStrikeData(strike_client, size)`.
    fn read_strike_data(&mut self, strike_client: &dyn SkStrikeClient, size: u32) -> bool {
        if size == 0 {
            return true;
        }
        if !self.align_memory(SKIA_DATA_ALIGNMENT) {
            return false;
        }
        let Some(data) = self.take(size as usize) else {
            return false;
        };
        strike_client.read_strike_data(data)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::token::Random;
    use gpu_command_buffer_s1::buffer::make_memory_buffer;

    use super::*;

    /// Gives the shared memory of shm ID 1, and reports no progress.
    struct FakeClient {
        buffer: Rc<Buffer>,
        progress: Cell<u32>,
    }

    impl Client for FakeClient {
        fn get_shm_buffer(&self, shm_id: u32) -> Option<Rc<Buffer>> {
            (shm_id == 1).then(|| Rc::clone(&self.buffer))
        }
        fn report_progress(&self) {
            self.progress.set(self.progress.get() + 1);
        }
    }

    /// A random source that always gives the smallest number.
    struct FakeRandom;

    impl Random for FakeRandom {
        fn next_u64(&self) -> u64 {
            0
        }
    }

    struct FakeStrikeClient;

    impl SkStrikeClient for FakeStrikeClient {
        fn read_strike_data(&self, _data: &[u8]) -> bool {
            true
        }
    }

    struct FakeEnv;

    impl ServiceFontEnvironment for FakeEnv {
        fn random(&self) -> &dyn Random {
            &FakeRandom
        }
        fn dump_without_crashing(&self) {}
        fn new_strike_client(
            &self,
            _manager: Box<dyn SkDiscardableHandleManagerClient>,
        ) -> Box<dyn SkStrikeClient> {
            Box::new(FakeStrikeClient)
        }
    }

    /// Bytes of 32-bit values in native order.
    fn words(values: &[u32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_ne_bytes())
            .collect()
    }

    #[test]
    fn deserialize_locks_handles_and_unlock_undoes_them() {
        let client: Rc<dyn Client> = Rc::new(FakeClient {
            buffer: make_memory_buffer(64, 4),
            progress: Cell::new(0),
        });
        let manager = ServiceFontManager::new(Rc::downgrade(&client), false, Rc::new(FakeEnv));

        // One new handle (ID 7, shared memory 1, offset 0), one locked ID (7),
        // and no strike data.
        let data = words(&[1, 7, 1, 0, 1, 7, 0]);
        let mut raw = vec![0u8; data.len() + 16];
        let padding = (16 - (raw.as_ptr() as usize) % 16) % 16;
        let slice = raw.get_mut(padding..padding + data.len());
        let Some(slice) = slice else {
            panic!("the buffer is too small");
        };
        slice.copy_from_slice(&data);
        let memory = raw.get(padding..padding + data.len()).unwrap_or_default();

        let mut locked = Vec::new();
        assert!(manager.deserialize(memory, &mut locked));
        assert_eq!(locked, vec![7]);
        let ref_count = manager
            .discardable_handle_map
            .borrow()
            .get(&7)
            .map(|handle| handle.ref_count());
        assert_eq!(ref_count, Some(1));
        // The shared word of the handle is not locked by the service.
        let is_locked = manager
            .discardable_handle_map
            .borrow()
            .get(&7)
            .map(|handle| handle.is_locked());
        assert_eq!(is_locked, Some(false));

        assert!(manager.unlock(&[7]));
        let ref_count = manager
            .discardable_handle_map
            .borrow()
            .get(&7)
            .map(|handle| handle.ref_count());
        assert_eq!(ref_count, Some(0));
        // An unknown handle stops the unlocking.
        assert!(!manager.unlock(&[9]));
        manager.destroy();
    }
}
