// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu::GetSharedImageGUIDForTracing` and the memory dump traits that the
//! SharedImage code uses. From `gpu/command_buffer/common/shared_image_trace_utils.h`
//! and `.cc`, and the parts of `base/trace_event/process_memory_dump.h` that
//! `ClientSharedImage::OnMemoryDump` calls.

use crate::mailbox::Mailbox;

/// `base::trace_event::MemoryAllocatorDumpGuid`: a 64-bit identifier of a
/// memory dump.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemoryAllocatorDumpGuid(u64);

impl MemoryAllocatorDumpGuid {
    /// `MemoryAllocatorDumpGuid(const std::string&)`: a hash of `name`. The
    /// hash is FNV-1a, not the function that Chromium uses, so the values are
    /// different. Both ends of one dump use this function, so they agree.
    pub fn from_name(name: &str) -> Self {
        const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01b3;
        let hash = name.bytes().fold(OFFSET_BASIS, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(PRIME)
        });
        Self(hash)
    }

    /// The 64-bit value of the GUID.
    pub fn value(self) -> u64 {
        self.0
    }
}

/// `GetSharedImageGUIDForTracing(mailbox)`: a GUID for `mailbox`, so that the
/// client and the service link their memory dumps of one SharedImage.
pub fn get_shared_image_guid_for_tracing(mailbox: &Mailbox) -> MemoryAllocatorDumpGuid {
    MemoryAllocatorDumpGuid::from_name(&format!("gpu-shared-image/{}", mailbox.to_debug_string()))
}

/// The part of `base::trace_event::ProcessMemoryDump` that the SharedImage
/// code calls.
pub trait ProcessMemoryDump {
    /// `CreateSharedGlobalAllocatorDump(guid)`.
    fn create_shared_global_allocator_dump(&mut self, guid: MemoryAllocatorDumpGuid);
    /// `AddOwnershipEdge(source, target, importance)`.
    fn add_ownership_edge(
        &mut self,
        source: MemoryAllocatorDumpGuid,
        target: MemoryAllocatorDumpGuid,
        importance: i32,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_depends_on_the_name() {
        assert_ne!(
            MemoryAllocatorDumpGuid::from_name("a"),
            MemoryAllocatorDumpGuid::from_name("b")
        );
        assert_eq!(
            MemoryAllocatorDumpGuid::from_name("gpu"),
            MemoryAllocatorDumpGuid::from_name("gpu")
        );
    }

    #[test]
    fn guid_of_a_mailbox_is_stable() {
        let mailbox = Mailbox::default();
        assert_eq!(
            get_shared_image_guid_for_tracing(&mailbox),
            MemoryAllocatorDumpGuid::from_name(&format!(
                "gpu-shared-image/{}",
                mailbox.to_debug_string()
            ))
        );
    }
}
