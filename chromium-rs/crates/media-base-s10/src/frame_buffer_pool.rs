// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/frame_buffer_pool.h` and `.cc`: a pool of frame
//! buffers that decoders fill and that are reused once no frame holds them.
//!
//! The C++ `base::MemoryDumpProvider` is registered with a
//! [`MemoryDumpRegistrar`], which the caller supplies, because
//! no crate has `base/trace_event`. `on_memory_dump()` gives the
//! numbers that the C++ dump reports.

use chromium_base::time::{TimeDelta, TimeTicks};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

/// How long an unused buffer is kept, in seconds, before it is released.
/// `FrameBufferPool::kStaleFrameLimitSecs`.
pub const STALE_FRAME_LIMIT_SECS: i64 = 10;

/// The memory of one pool entry. Shared between the pool and the handles that
/// callers hold, so that a handle can see the buffer after it is grown.
type SharedData = Arc<Mutex<Box<[u8]>>>;

/// A buffer of the pool. This is the `fb_priv` and the span of the C++
/// `GetFrameBuffer()`: the handle identifies the buffer, and `data()` gives
/// its memory.
#[derive(Clone, Debug)]
pub struct FrameBufferHandle {
    id: u64,
    data: SharedData,
}

impl FrameBufferHandle {
    /// The memory of the buffer. Its length may be more than the size that was
    /// asked for.
    pub fn data(&self) -> MutexGuard<'_, Box<[u8]>> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The clock of the pool: `base::TickClock`.
pub trait TickClock: Send + Sync {
    /// The current time on the monotonic clock.
    fn now_ticks(&self) -> TimeTicks;
}

/// The clock of the pool outside tests: the system's monotonic time.
#[derive(Debug)]
pub struct DefaultTickClock {
    start: std::time::Instant,
}

impl Default for DefaultTickClock {
    fn default() -> Self {
        Self {
            start: std::time::Instant::now(),
        }
    }
}

impl TickClock for DefaultTickClock {
    fn now_ticks(&self) -> TimeTicks {
        let elapsed = self.start.elapsed().as_micros();
        let micros = i64::try_from(elapsed).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// One buffer of the pool, as the C++ `FrameBuffer` struct.
#[derive(Debug)]
struct FrameBuffer {
    id: u64,
    data: SharedData,
    /// Set while the library that decodes into the buffer holds it.
    held_by_library: bool,
    /// The number of frames that hold the buffer. A buffer may be used
    /// several times.
    held_by_frame: u32,
    last_use_time: TimeTicks,
}

impl FrameBuffer {
    /// `FrameBufferPool::IsUsedLocked`.
    fn is_used(&self) -> bool {
        self.held_by_library || self.held_by_frame > 0
    }
}

/// The state that `FrameBufferPool::lock_` guards.
struct PoolState {
    frame_buffers: Vec<FrameBuffer>,
    in_shutdown: bool,
    force_allocation_error: bool,
    tick_clock: Arc<dyn TickClock>,
    next_id: u64,
    /// `memory_dump_impl_`: created and registered at the first
    /// `get_frame_buffer()`, and handed to the registrar at `shutdown()`.
    memory_dump_impl: Option<Arc<FrameBufferMemoryDumpProvider>>,
}

/// `FrameBufferPool`. Use it through an `Arc`: the callbacks that
/// `create_frame_callback()` returns hold a reference to the pool.
pub struct FrameBufferPool {
    zero_initialize_memory: bool,
    /// The registration of the dump provider. `None` when the pool has no
    /// registrar, as with `new()`.
    registrar: Option<Arc<dyn MemoryDumpRegistrar>>,
    /// The pool itself, for the dump provider that it creates.
    self_ref: Weak<FrameBufferPool>,
    state: Mutex<PoolState>,
}

/// The numbers that `FrameBufferPool::OnMemoryDump` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryDump {
    /// The bytes of all the buffers in the pool.
    pub reserved_bytes: usize,
    /// The bytes of the buffers that are in use.
    pub used_bytes: usize,
}

/// `base::trace_event::MemoryAllocatorDump::kNameSize`.
const NAME_SIZE: &str = "size";
/// `base::trace_event::MemoryAllocatorDump::kUnitsBytes`.
const UNITS_BYTES: &str = "bytes";

/// The calls that the pool's dump makes on `base::trace_event::ProcessMemoryDump`
/// and `MemoryAllocatorDump`. No crate has `base/trace_event`, so
/// the caller supplies them. `Guid` is what `MemoryAllocatorDump::guid()` gives.
pub trait ProcessMemoryDump {
    type Guid: Copy;

    /// `CreateAllocatorDump(name)`.
    fn create_allocator_dump(&mut self, name: &str) -> Self::Guid;

    /// `MemoryAllocatorDump::AddScalar(name, units, value)` on `dump`.
    fn add_scalar(&mut self, dump: Self::Guid, name: &str, units: &str, value: u64);

    /// `AddSuballocation(guid, target_node_name)`.
    fn add_suballocation(&mut self, dump: Self::Guid, target_node_name: &str);
}

/// The calls that the pool makes on `base::trace_event::MemoryDumpManager`.
/// The caller supplies it, since no crate has `base/trace_event`.
pub trait MemoryDumpRegistrar: Send + Sync {
    /// `MemoryDumpManager::RegisterDumpProvider(provider, "FrameBufferPool",
    /// nullptr)`. The registrar keeps the provider and calls its
    /// `on_memory_dump()` when a memory dump is made.
    fn register_dump_provider(&self, provider: Arc<FrameBufferMemoryDumpProvider>);

    /// `MemoryDumpManager::UnregisterAndDeleteDumpProviderSoon(provider)`. The
    /// registrar releases the provider once it is no longer used.
    fn unregister_and_delete_dump_provider_soon(
        &self,
        provider: Arc<FrameBufferMemoryDumpProvider>,
    );
}

/// `FrameBufferPool::FrameBufferMemoryDumpProviderImpl`: the dump provider of
/// one pool. The pool creates it at its first `get_frame_buffer()` and registers
/// it with its [`MemoryDumpRegistrar`]. `shutdown()` unregisters it.
pub struct FrameBufferMemoryDumpProvider {
    pool: Arc<FrameBufferPool>,
}

impl FrameBufferMemoryDumpProvider {
    /// `FrameBufferMemoryDumpProviderImpl(pool)`. This does not register the
    /// provider; the pool does.
    pub fn new(pool: Arc<FrameBufferPool>) -> Self {
        Self { pool }
    }

    /// `OnMemoryDump`: writes the dumps of the pool to `pmd`. Returns false
    /// after the pool's shutdown. The C++ `MemoryDumpArgs` are not read.
    pub fn on_memory_dump<P: ProcessMemoryDump>(
        &self,
        pmd: &mut P,
        system_allocator_pool_name: Option<&str>,
    ) -> bool {
        self.pool.dump_memory(pmd, system_allocator_pool_name)
    }
}

/// An empty buffer, which is what a pool entry holds when it has no memory.
fn empty_data() -> Box<[u8]> {
    Vec::new().into_boxed_slice()
}

/// `AllocateMemory`: a buffer of `min_size` bytes, or `None` when the memory
/// cannot be allocated or `force_error` is set. The C++ leaves the memory
/// uninitialised unless `zero_initialize` is set; here it is always zeroed,
/// because Rust has no uninitialised bytes to hand out.
fn allocate_memory(min_size: usize, force_error: bool) -> Option<Box<[u8]>> {
    if force_error {
        return None;
    }
    let mut data = Vec::new();
    data.try_reserve_exact(min_size).ok()?;
    data.resize(min_size, 0);
    Some(data.into_boxed_slice())
}

impl FrameBufferPool {
    /// `FrameBufferPool::FrameBufferPool`. Must be called on the same thread
    /// as `shutdown()`. If `zero_initialize_memory` is true, initial
    /// allocations are cleared. Reused buffers are never cleared.
    pub fn new(zero_initialize_memory: bool) -> Arc<Self> {
        Self::build(zero_initialize_memory, None)
    }

    /// `FrameBufferPool::FrameBufferPool` with its dump provider registered
    /// through `registrar`, as the C++ registers it with the
    /// `MemoryDumpManager`.
    pub fn new_with_memory_dump_registrar(
        zero_initialize_memory: bool,
        registrar: Arc<dyn MemoryDumpRegistrar>,
    ) -> Arc<Self> {
        Self::build(zero_initialize_memory, Some(registrar))
    }

    fn build(
        zero_initialize_memory: bool,
        registrar: Option<Arc<dyn MemoryDumpRegistrar>>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|self_ref| Self {
            zero_initialize_memory,
            registrar,
            self_ref: self_ref.clone(),
            state: Mutex::new(PoolState {
                frame_buffers: Vec::new(),
                in_shutdown: false,
                force_allocation_error: false,
                tick_clock: Arc::new(DefaultTickClock::default()),
                next_id: 0,
                memory_dump_impl: None,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, PoolState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the pool clears the memory of its first allocations.
    pub fn zero_initialize_memory(&self) -> bool {
        self.zero_initialize_memory
    }

    /// `FrameBufferPool::GetFrameBuffer`: returns a buffer of at least
    /// `min_size` bytes, reusing an unused one when possible. Returns `None`
    /// when the memory cannot be allocated.
    ///
    /// The library holds the buffer until `release_frame_buffer()` or
    /// `shutdown()` is called, and then the frames that use it must have their
    /// callbacks run.
    pub fn get_frame_buffer(&self, min_size: usize) -> Option<FrameBufferHandle> {
        let mut state = self.lock();
        debug_assert!(!state.in_shutdown);

        // Create the dump provider and register it, once.
        if state.memory_dump_impl.is_none() {
            if let (Some(registrar), Some(pool)) = (&self.registrar, self.self_ref.upgrade()) {
                let provider = Arc::new(FrameBufferMemoryDumpProvider::new(pool));
                registrar.register_dump_provider(Arc::clone(&provider));
                state.memory_dump_impl = Some(provider);
            }
        }

        // Check if a free frame buffer exists. If not, create one.
        let index = match state.frame_buffers.iter().position(|fb| !fb.is_used()) {
            Some(index) => index,
            None => {
                let id = state.next_id;
                state.next_id += 1;
                state.frame_buffers.push(FrameBuffer {
                    id,
                    data: Arc::new(Mutex::new(empty_data())),
                    held_by_library: false,
                    held_by_frame: 0,
                    last_use_time: TimeTicks::default(),
                });
                state.frame_buffers.len() - 1
            }
        };
        let force_error = state.force_allocation_error;
        let frame_buffer = state.frame_buffers.get_mut(index)?;
        frame_buffer.held_by_library = true;

        // Resize the frame buffer if necessary.
        let current_len = frame_buffer
            .data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        if current_len < min_size {
            // Free the existing data first, so that the memory can be reused.
            *frame_buffer
                .data
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = empty_data();
            let allocated = allocate_memory(min_size, force_error);
            let usable = allocated.filter(|data| !data.is_empty());
            let Some(data) = usable else {
                state.frame_buffers.remove(index);
                return None;
            };
            let frame_buffer = state.frame_buffers.get_mut(index)?;
            *frame_buffer
                .data
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = data;
        }

        let frame_buffer = state.frame_buffers.get(index)?;
        // Provide the client with a private identifier.
        Some(FrameBufferHandle {
            id: frame_buffer.id,
            data: Arc::clone(&frame_buffer.data),
        })
    }

    /// `FrameBufferPool::ReleaseFrameBuffer`: the library no longer needs the
    /// buffer. The library may call this more than once for the same buffer.
    pub fn release_frame_buffer(&self, handle: &FrameBufferHandle) {
        let mut state = self.lock();
        let now = state.tick_clock.now_ticks();
        let Some(frame_buffer) = state.frame_buffers.iter_mut().find(|fb| fb.id == handle.id)
        else {
            return;
        };
        frame_buffer.held_by_library = false;

        if !frame_buffer.is_used() {
            frame_buffer.last_use_time = now;
        }
    }

    /// `FrameBufferPool::CreateFrameCallback`: returns a callback that tells
    /// the pool that a frame no longer holds the buffer. The callback holds a
    /// reference to the pool, and may be run on any thread.
    pub fn create_frame_callback(
        self: &Arc<Self>,
        handle: &FrameBufferHandle,
    ) -> Box<dyn FnOnce() + Send> {
        {
            let mut state = self.lock();
            if let Some(frame_buffer) = state.frame_buffers.iter_mut().find(|fb| fb.id == handle.id)
            {
                frame_buffer.held_by_frame += 1;
            }
        }
        let pool = Arc::clone(self);
        let id = handle.id;
        Box::new(move || pool.on_video_frame_destroyed(id))
    }

    /// `FrameBufferPool::OnMemoryDump`: the numbers of the memory dump, or
    /// `None` after shutdown.
    pub fn on_memory_dump(&self) -> Option<MemoryDump> {
        let state = self.lock();
        if state.in_shutdown {
            return None;
        }

        let mut used_bytes = 0;
        let mut reserved_bytes = 0;
        for frame_buffer in &state.frame_buffers {
            let len = frame_buffer
                .data
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len();
            if frame_buffer.is_used() {
                used_bytes += len;
            }
            reserved_bytes += len;
        }
        Some(MemoryDump {
            reserved_bytes,
            used_bytes,
        })
    }

    /// `FrameBufferPool::OnMemoryDump`, with the dumps written to `pmd`.
    /// `system_allocator_pool_name` is what
    /// `MemoryDumpManager::system_allocator_pool_name()` gives. Returns false,
    /// and writes nothing, after shutdown.
    pub fn dump_memory<P: ProcessMemoryDump>(
        &self,
        pmd: &mut P,
        system_allocator_pool_name: Option<&str>,
    ) -> bool {
        let state = self.lock();
        if state.in_shutdown {
            return false;
        }

        let address = std::ptr::from_ref(self) as usize;
        let memory_dump =
            pmd.create_allocator_dump(&format!("media/frame_buffers/memory_pool/0x{address:X}"));
        let used_memory_dump = pmd.create_allocator_dump(&format!(
            "media/frame_buffers/memory_pool/used/0x{address:X}"
        ));

        if let Some(pool_name) = system_allocator_pool_name {
            pmd.add_suballocation(memory_dump, pool_name);
        }
        // The C++ sizes are `size_t`, which wraps like `wrapping_add` here.
        let mut bytes_used: u64 = 0;
        let mut bytes_reserved: u64 = 0;
        for frame_buffer in &state.frame_buffers {
            let len = u64::try_from(
                frame_buffer
                    .data
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .len(),
            )
            .unwrap_or(u64::MAX);
            if frame_buffer.is_used() {
                bytes_used = bytes_used.wrapping_add(len);
            }
            bytes_reserved = bytes_reserved.wrapping_add(len);
        }

        pmd.add_scalar(memory_dump, NAME_SIZE, UNITS_BYTES, bytes_reserved);
        pmd.add_scalar(used_memory_dump, NAME_SIZE, UNITS_BYTES, bytes_used);
        true
    }

    /// `FrameBufferPool::Shutdown`: called when no more `get_frame_buffer()`
    /// calls are expected. The unused memory is released now, and the rest as
    /// its frames are released. Must be called on the same thread as `new()`.
    pub fn shutdown(&self) {
        let mut state = self.lock();
        state.in_shutdown = true;

        // Hand over the dump provider to the registrar for its deletion.
        if let Some(provider) = state.memory_dump_impl.take() {
            if let Some(registrar) = &self.registrar {
                registrar.unregister_and_delete_dump_provider_soon(provider);
            }
        }

        // Clear any refs held by the library, which may not clean up after
        // itself. This is safe, since the library has been shut down by now.
        for frame_buffer in &mut state.frame_buffers {
            frame_buffer.held_by_library = false;
        }

        erase_unused(&mut state.frame_buffers);
    }

    /// `FrameBufferPool::get_pool_size_for_testing`.
    pub fn get_pool_size_for_testing(&self) -> usize {
        self.lock().frame_buffers.len()
    }

    /// `FrameBufferPool::set_tick_clock_for_testing`.
    pub fn set_tick_clock_for_testing(&self, tick_clock: Arc<dyn TickClock>) {
        self.lock().tick_clock = tick_clock;
    }

    /// `FrameBufferPool::force_allocation_error_for_testing`: every later
    /// allocation fails.
    pub fn force_allocation_error_for_testing(&self) {
        self.lock().force_allocation_error = true;
    }

    /// `FrameBufferPool::OnVideoFrameDestroyed`: a frame that held the buffer
    /// with this id has gone.
    fn on_video_frame_destroyed(&self, id: u64) {
        let mut state = self.lock();
        let Some(frame_buffer) = state.frame_buffers.iter_mut().find(|fb| fb.id == id) else {
            return;
        };
        debug_assert!(frame_buffer.held_by_frame > 0);
        frame_buffer.held_by_frame = frame_buffer.held_by_frame.saturating_sub(1);

        if state.in_shutdown {
            // If we're in shutdown we can be sure that the library has been
            // destroyed.
            erase_unused(&mut state.frame_buffers);
            return;
        }

        let now = state.tick_clock.now_ticks();
        if let Some(frame_buffer) = state.frame_buffers.iter_mut().find(|fb| fb.id == id) {
            if !frame_buffer.is_used() {
                frame_buffer.last_use_time = now;
            }
        }

        let limit = TimeDelta::from_secs(STALE_FRAME_LIMIT_SECS);
        state
            .frame_buffers
            .retain(|fb| fb.is_used() || now - fb.last_use_time <= limit);
    }
}

/// `FrameBufferPool::EraseUnusedResourcesLocked`: drops the buffers that are
/// not in use.
fn erase_unused(frame_buffers: &mut Vec<FrameBuffer>) {
    frame_buffers.retain(FrameBuffer::is_used);
}

impl Drop for FrameBufferPool {
    fn drop(&mut self) {
        // The C++ destructor DCHECKs this. It may run on any thread.
        let in_shutdown = self.lock().in_shutdown;
        debug_assert!(in_shutdown, "FrameBufferPool dropped before shutdown()");
    }
}

#[cfg(test)]
#[path = "frame_buffer_pool_tests.rs"]
mod tests;
