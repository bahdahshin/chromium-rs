// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `skia/ext/SkDiscardableMemory_chrome.h` and `.cc`.
//!
//! The C++ class implements the Skia interface `SkDiscardableMemory` with
//! `base::DiscardableMemory`. Here the Skia interface is the trait
//! [`SkDiscardableMemory`], and the base interface is the trait
//! [`DiscardableMemory`]. The process-wide allocator of `base` is passed to
//! [`create`] by the caller.

use crate::skia_trace_memory_dump_impl::ProcessMemoryDump;

/// `base::DiscardableMemory`: memory that the system may discard while it is
/// unlocked.
pub trait DiscardableMemory {
    /// Locks the memory. Returns false if the contents were discarded.
    fn lock(&mut self) -> bool;
    /// The memory, or `None` when it is not locked.
    fn data(&mut self) -> Option<&mut [u8]>;
    /// Unlocks the memory.
    fn unlock(&mut self);
    /// `CreateMemoryAllocatorDump(name, pmd)`: writes the dump of the memory
    /// into `pmd`. Returns true if the dump was created; the C++ returns the
    /// dump, which the caller only checks for null.
    fn create_memory_allocator_dump(&self, name: &str, pmd: &mut dyn ProcessMemoryDump) -> bool;
}

/// `base::DiscardableMemoryAllocator`: allocates locked discardable memory.
pub trait DiscardableMemoryAllocator {
    /// Allocates `bytes` bytes of locked memory. Like the C++ `OrDie` form, a
    /// failure is not reported to the caller.
    fn allocate_locked_discardable_memory(&self, bytes: usize) -> Box<dyn DiscardableMemory>;
}

/// `SkDiscardableMemory`: the interface of Skia.
pub trait SkDiscardableMemory {
    /// Locks the memory. Returns false if the contents were discarded.
    fn lock(&mut self) -> bool;
    /// The memory, or `None` when it is not locked.
    fn data(&mut self) -> Option<&mut [u8]>;
    /// Unlocks the memory.
    fn unlock(&mut self);
}

/// Implements [`SkDiscardableMemory`] with a [`DiscardableMemory`].
pub struct SkDiscardableMemoryChrome {
    discardable: Box<dyn DiscardableMemory>,
}

impl SkDiscardableMemoryChrome {
    /// The private constructor of the C++ class, used by [`create`].
    fn new(memory: Box<dyn DiscardableMemory>) -> Self {
        Self {
            discardable: memory,
        }
    }
}

impl SkDiscardableMemory for SkDiscardableMemoryChrome {
    fn lock(&mut self) -> bool {
        self.discardable.lock()
    }

    fn data(&mut self) -> Option<&mut [u8]> {
        self.discardable.data()
    }

    fn unlock(&mut self) {
        self.discardable.unlock();
    }
}

impl SkDiscardableMemoryChrome {
    /// `CreateMemoryAllocatorDump(name, pmd)`: forwards to the memory. Returns
    /// true if the dump was created.
    pub fn create_memory_allocator_dump(
        &self,
        name: &str,
        pmd: &mut dyn ProcessMemoryDump,
    ) -> bool {
        self.discardable.create_memory_allocator_dump(name, pmd)
    }
}

/// `SkDiscardableMemory::Create`: allocates locked memory of `bytes` bytes.
pub fn create(
    allocator: &dyn DiscardableMemoryAllocator,
    bytes: usize,
) -> Box<dyn SkDiscardableMemory> {
    Box::new(create_chrome(allocator, bytes))
}

/// The same as [`create`], with the concrete type. The memory dump of
/// Skia needs that type.
pub fn create_chrome(
    allocator: &dyn DiscardableMemoryAllocator,
    bytes: usize,
) -> SkDiscardableMemoryChrome {
    let discardable = allocator.allocate_locked_discardable_memory(bytes);
    SkDiscardableMemoryChrome::new(discardable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A fake of `base::DiscardableMemory` that records its calls.
    struct FakeMemory {
        bytes: Vec<u8>,
        locked: bool,
        discarded: bool,
        calls: Rc<Cell<u32>>,
    }

    impl DiscardableMemory for FakeMemory {
        fn lock(&mut self) -> bool {
            self.calls.set(self.calls.get() + 1);
            self.locked = !self.discarded;
            self.locked
        }

        fn data(&mut self) -> Option<&mut [u8]> {
            self.calls.set(self.calls.get() + 1);
            if self.locked {
                Some(&mut self.bytes)
            } else {
                None
            }
        }

        fn unlock(&mut self) {
            self.calls.set(self.calls.get() + 1);
            self.locked = false;
        }

        fn create_memory_allocator_dump(
            &self,
            _name: &str,
            _pmd: &mut dyn ProcessMemoryDump,
        ) -> bool {
            self.calls.set(self.calls.get() + 1);
            true
        }
    }

    struct FakeAllocator {
        calls: Rc<Cell<u32>>,
        discarded: bool,
    }

    impl DiscardableMemoryAllocator for FakeAllocator {
        fn allocate_locked_discardable_memory(&self, bytes: usize) -> Box<dyn DiscardableMemory> {
            Box::new(FakeMemory {
                bytes: vec![0; bytes],
                locked: true,
                discarded: self.discarded,
                calls: Rc::clone(&self.calls),
            })
        }
    }

    #[test]
    fn create_forwards_to_the_memory() {
        let calls = Rc::new(Cell::new(0));
        let allocator = FakeAllocator {
            calls: Rc::clone(&calls),
            discarded: false,
        };
        let mut memory = create(&allocator, 16);

        assert!(memory.lock());
        assert_eq!(memory.data().map(|data| data.len()), Some(16));
        memory.unlock();
        assert_eq!(memory.data().map(|data| data.len()), None);
        assert_eq!(calls.get(), 4);
    }

    #[test]
    fn create_memory_allocator_dump_forwards_to_the_memory() {
        struct NoDumps;
        impl ProcessMemoryDump for NoDumps {
            fn get_or_create_allocator_dump(
                &mut self,
                _name: &str,
            ) -> &mut dyn crate::skia_trace_memory_dump_impl::MemoryAllocatorDump {
                unreachable!("the fake memory writes no dump")
            }
            fn has_allocator_dump(&self, _name: &str) -> bool {
                false
            }
            fn add_suballocation(&mut self, _guid: u64, _name: &str) {}
        }
        let calls = Rc::new(Cell::new(0));
        let allocator = FakeAllocator {
            calls: Rc::clone(&calls),
            discarded: false,
        };
        let memory = create_chrome(&allocator, 4);
        assert!(memory.create_memory_allocator_dump("x", &mut NoDumps));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn lock_reports_discarded_contents() {
        let allocator = FakeAllocator {
            calls: Rc::new(Cell::new(0)),
            discarded: true,
        };
        let mut memory = create(&allocator, 4);
        assert!(!memory.lock());
        assert!(memory.data().is_none());
    }
}
