// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/common/shm_count.h` and `shm_count.cc`.
//!
//! The count lives in shared memory. Chromium maps the region with
//! `base::UnsafeSharedMemoryRegion::Map()`, which `chromium-base` does not
//! have, so the caller maps it and passes the mapping as a `CountMapping`.
//! The mapping is what gives the atomic `i32` in shared memory.

use chromium_base::shared_memory::UnsafeSharedMemoryRegion;
use std::mem::size_of;
use std::sync::atomic::{AtomicI32, Ordering};

/// The count is a 32-bit atomic integer in shared memory.
pub type CountType = i32;

/// A writable mapping of a shared memory region that holds one count. The
/// caller creates it from the region, for example with `Map()`.
pub trait CountMapping: Send + Sync {
    /// The count in the mapped memory.
    fn atomic(&self) -> &AtomicI32;
}

/// `ShmCountBase`: the region and its mapping, for both kinds of count.
#[derive(Default)]
pub struct ShmCountBase {
    region: Option<UnsafeSharedMemoryRegion>,
    mapping: Option<Box<dyn CountMapping>>,
}

impl ShmCountBase {
    /// `ShmCountBase()`: not initialized.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Initialize(region)`: takes the region and its mapping.
    pub fn initialize(&mut self, region: UnsafeSharedMemoryRegion, mapping: Box<dyn CountMapping>) {
        self.region = Some(region);
        self.mapping = Some(mapping);
    }

    /// `IsInitialized()`: whether the region is valid.
    pub fn is_initialized(&self) -> bool {
        self.region().is_some_and(|region| region.is_valid())
    }

    /// `region()`: the region, if one was given.
    pub fn region(&self) -> Option<&UnsafeSharedMemoryRegion> {
        self.region.as_ref()
    }

    /// `AsAtomic()`: the count in the mapping, if there is a mapping.
    pub fn as_atomic(&self) -> Option<&AtomicI32> {
        self.mapping.as_deref().map(CountMapping::atomic)
    }
}

/// `gpu::GpuProcessShmCount`: write-only access to the count for the GPU
/// process. It is safe to use `ScopedIncrement` from several threads on one
/// instance.
#[derive(Default)]
pub struct GpuProcessShmCount {
    base: ShmCountBase,
}

impl GpuProcessShmCount {
    /// `GpuProcessShmCount()`: not initialized.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GpuProcessShmCount(region)`: uses `region` with `mapping`. If the
    /// region is not valid, the count stays not initialized: this happens when
    /// there is no GpuProcessHost.
    pub fn with_region(region: UnsafeSharedMemoryRegion, mapping: Box<dyn CountMapping>) -> Self {
        let mut count = Self::new();
        if region.is_valid() {
            count.base.initialize(region, mapping);
        }
        count
    }

    /// `Increment()`: does nothing if the count is not initialized.
    pub fn increment(&self) {
        if !self.base.is_initialized() {
            return;
        }
        if let Some(count) = self.base.as_atomic() {
            count.fetch_add(1, Ordering::Release);
        }
    }

    /// `Decrement()`: does nothing if the count is not initialized.
    ///
    /// # Panics
    /// If the count was below 1 before the decrement, like `CHECK_GE`.
    pub fn decrement(&self) {
        if !self.base.is_initialized() {
            return;
        }
        if let Some(count) = self.base.as_atomic() {
            let old_value = count.fetch_add(-1, Ordering::Release);
            assert!(old_value >= 1, "shm count decremented below zero");
        }
    }

    /// Whether the count is initialized.
    pub fn is_initialized(&self) -> bool {
        self.base.is_initialized()
    }
}

/// `GpuProcessShmCount::ScopedIncrement`: increments the count while it lives.
pub struct ScopedIncrement<'a> {
    shm_count: &'a GpuProcessShmCount,
}

impl<'a> ScopedIncrement<'a> {
    /// `ScopedIncrement(shm_count)`.
    pub fn new(shm_count: &'a GpuProcessShmCount) -> Self {
        shm_count.increment();
        Self { shm_count }
    }
}

impl Drop for ScopedIncrement<'_> {
    fn drop(&mut self) {
        self.shm_count.decrement();
    }
}

/// `RefCountedGpuProcessShmCount`: a shared `GpuProcessShmCount`.
pub type RefCountedGpuProcessShmCount = std::sync::Arc<GpuProcessShmCount>;

/// `gpu::GpuProcessHostShmCount`: read-only access to the count for the
/// browser process. It creates the shared region, and the GPU process
/// increments the count through a clone of the region.
pub struct GpuProcessHostShmCount {
    base: ShmCountBase,
}

impl GpuProcessHostShmCount {
    /// `GpuProcessHostShmCount()`: creates a region for one count, with
    /// `create`, which gets the size in bytes and returns the region and its
    /// mapping.
    pub fn new(
        create: impl FnOnce(usize) -> (UnsafeSharedMemoryRegion, Box<dyn CountMapping>),
    ) -> Self {
        let (region, mapping) = create(size_of::<AtomicI32>());
        let mut base = ShmCountBase::new();
        base.initialize(region, mapping);
        Self { base }
    }

    /// `GetCount()`: the current count. Returns 0 if the count is not mapped.
    pub fn get_count(&self) -> CountType {
        debug_assert!(self.base.is_initialized());
        self.base
            .as_atomic()
            .map_or(0, |count| count.load(Ordering::Acquire))
    }

    /// `CloneRegion()`: a duplicate of the region, to pass to the GPU process.
    /// The duplicate is invalid if there is no region.
    pub fn clone_region(&self) -> UnsafeSharedMemoryRegion {
        self.base
            .region()
            .map_or_else(UnsafeSharedMemoryRegion::default, |region| {
                region.duplicate()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::Token;
    use std::sync::Arc;

    /// A mapping of an in-process "shared" count.
    struct FakeMapping(Arc<AtomicI32>);

    impl CountMapping for FakeMapping {
        fn atomic(&self) -> &AtomicI32 {
            &self.0
        }
    }

    /// A region with a descriptor, which is enough to count as valid.
    fn valid_region() -> UnsafeSharedMemoryRegion {
        let file = std::fs::File::open("/dev/null").expect("open /dev/null");
        UnsafeSharedMemoryRegion::new(file.into(), 4, Token::default())
    }

    fn create_host(count: &Arc<AtomicI32>) -> GpuProcessHostShmCount {
        let shared = Arc::clone(count);
        GpuProcessHostShmCount::new(move |size| {
            assert_eq!(size, 4);
            (valid_region(), Box::new(FakeMapping(shared)))
        })
    }

    #[test]
    fn basic_usage() {
        let memory = Arc::new(AtomicI32::new(0));
        let host_count = create_host(&memory);
        assert_eq!(host_count.get_count(), 0);

        let service_count = GpuProcessShmCount::with_region(
            host_count.clone_region(),
            Box::new(FakeMapping(Arc::clone(&memory))),
        );
        {
            let _first = ScopedIncrement::new(&service_count);
            assert_eq!(host_count.get_count(), 1);
            {
                let _second = ScopedIncrement::new(&service_count);
                assert_eq!(host_count.get_count(), 2);
            }
            assert_eq!(host_count.get_count(), 1);
        }
        assert_eq!(host_count.get_count(), 0);
    }

    #[test]
    fn not_initialized() {
        let service_count = GpuProcessShmCount::with_region(
            UnsafeSharedMemoryRegion::default(),
            Box::new(FakeMapping(Arc::new(AtomicI32::new(0)))),
        );
        assert!(!service_count.is_initialized());
        let _increment = ScopedIncrement::new(&service_count);
    }

    #[test]
    #[should_panic]
    fn decrement_below_zero_panics() {
        let memory = Arc::new(AtomicI32::new(0));
        let service_count = GpuProcessShmCount::with_region(
            valid_region(),
            Box::new(FakeMapping(Arc::clone(&memory))),
        );
        service_count.decrement();
    }
}
