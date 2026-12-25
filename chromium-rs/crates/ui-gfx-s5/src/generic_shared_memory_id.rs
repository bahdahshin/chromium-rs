// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `ui/gfx/generic_shared_memory_id.h` and `.cc`.
//!
//! `GetGenericSharedGpuMemoryGUIDForTracing` is not ported: it makes a
//! `base::trace_event::MemoryAllocatorDumpGuid` from a string, and that
//! constructor is not in any crate yet. The hash of a pair of an id and a
//! second value uses `base::HashInts`, which is not in `chromium-base`
//! either, so it is not ported.

/// An id of a shared memory region that is not a GPU buffer. An id below zero
/// is invalid, as in `base::AtomicSequenceNumber`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GenericSharedMemoryId {
    /// The id. It is below zero when the id is invalid.
    pub id: i32,
}

impl Default for GenericSharedMemoryId {
    /// The default id is invalid: its value is -1.
    fn default() -> Self {
        Self { id: -1 }
    }
}

impl GenericSharedMemoryId {
    /// The id with the value `id`.
    pub const fn new(id: i32) -> Self {
        Self { id }
    }

    /// Whether the id is valid, that is, not below zero.
    pub const fn is_valid(&self) -> bool {
        self.id >= 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        let id = GenericSharedMemoryId::default();
        assert_eq!(id.id, -1);
        assert!(!id.is_valid());
    }

    #[test]
    fn new_and_validity() {
        assert!(GenericSharedMemoryId::new(0).is_valid());
        assert!(GenericSharedMemoryId::new(7).is_valid());
        assert!(!GenericSharedMemoryId::new(-5).is_valid());
    }

    #[test]
    fn ordering_follows_the_id() {
        assert!(GenericSharedMemoryId::new(1) < GenericSharedMemoryId::new(2));
        assert!(GenericSharedMemoryId::default() < GenericSharedMemoryId::new(0));
        assert_eq!(GenericSharedMemoryId::new(3), GenericSharedMemoryId::new(3));
    }
}
