// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/graphics/gpu/dawn_command_serializers.h`
//! and `.cc`.
//!
//! `DawnNoopCommandSerializer` is a command serializer for Dawn's wire
//! protocol that keeps its commands in a fixed buffer and never sends them.
//! Dawn's `dawn::wire::CommandSerializer` is a class of the Dawn library, which
//! is not in the tree, so it is the trait [`CommandSerializer`] here. The
//! serializer is ported for the Linux build, where `USE_DAWN` is on.
//!
//! The C++ buffer is `volatile std::byte`, because the wire client writes into it
//! from the same memory that it reads; the `volatile` is not kept here.

/// `dawn::wire::CommandSerializer`: the interface that the Dawn wire client
/// calls to get space for commands and to flush them.
pub trait CommandSerializer {
    /// `GetMaximumAllocationSize()`: the largest allocation that the client
    /// may ask for.
    fn get_maximum_allocation_size(&self) -> usize;

    /// `GetCommandSpace(size_t size)`: space for `size` bytes of commands, or
    /// `None` when there is not enough space.
    fn get_command_space(&mut self, size: usize) -> Option<&mut [u8]>;

    /// `Flush()`: sends the commands. Returns whether that worked.
    fn flush(&mut self) -> bool;
}

/// The size of the command buffer, in bytes.
pub const COMMAND_BUFFER_SIZE: usize = 1024;

/// A buffer with the alignment of `alignas(8)`.
#[derive(Clone, Copy, Debug)]
#[repr(C, align(8))]
struct AlignedBuffer([u8; COMMAND_BUFFER_SIZE]);

/// `DawnNoopCommandSerializer`.
#[derive(Debug)]
pub struct DawnNoopCommandSerializer {
    buf: AlignedBuffer,
}

impl Default for DawnNoopCommandSerializer {
    /// `DawnNoopCommandSerializer()`.
    fn default() -> Self {
        Self {
            buf: AlignedBuffer([0; COMMAND_BUFFER_SIZE]),
        }
    }
}

impl DawnNoopCommandSerializer {
    /// `DawnNoopCommandSerializer()`.
    pub fn new() -> Self {
        Self::default()
    }
}

impl CommandSerializer for DawnNoopCommandSerializer {
    /// `GetMaximumAllocationSize()`: the size of the buffer.
    fn get_maximum_allocation_size(&self) -> usize {
        self.buf.0.len()
    }

    /// `GetCommandSpace(size)`: when `size` fits, returns the whole buffer, as
    /// the C++ does, and not only the first `size` bytes.
    fn get_command_space(&mut self, size: usize) -> Option<&mut [u8]> {
        if size > self.buf.0.len() {
            return None;
        }
        Some(&mut self.buf.0[..])
    }

    /// `Flush()`: nothing is sent, and the flush succeeds.
    fn flush(&mut self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximum_allocation_size_is_the_buffer_size() {
        let serializer = DawnNoopCommandSerializer::new();
        assert_eq!(serializer.get_maximum_allocation_size(), 1024);
    }

    #[test]
    fn command_space_is_the_whole_buffer_when_it_fits() {
        let mut serializer = DawnNoopCommandSerializer::new();
        let space = serializer.get_command_space(8);
        assert_eq!(space.map(|s| s.len()), Some(1024));
    }

    #[test]
    fn command_space_is_none_when_too_large() {
        let mut serializer = DawnNoopCommandSerializer::new();
        assert!(serializer.get_command_space(1025).is_none());
        assert!(serializer.get_command_space(1024).is_some());
    }

    #[test]
    fn flush_succeeds() {
        let mut serializer = DawnNoopCommandSerializer::new();
        assert!(serializer.flush());
    }
}
