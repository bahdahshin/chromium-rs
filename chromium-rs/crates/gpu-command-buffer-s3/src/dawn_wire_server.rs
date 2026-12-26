// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/service/dawn_wire_server.h` and `.cc`, in
//! `gpu::webgpu`.
//!
//! The C++ class derives from `dawn::wire::WireServer`, which is the Dawn
//! library and is not in the workspace. Here the base is the [`WireServer`]
//! trait, which the caller supplies, the same as `dawn_wire_client`.

/// `dawn::wire::WireServer`: the part of Dawn that handles the wire commands.
pub trait WireServer {
    /// `HandleCommands(commands)`: returns false if the commands are invalid.
    fn handle_commands(&mut self, commands: &[u8]) -> bool;
}

/// `dawn::wire::WireServerDescriptor`, with the Dawn objects that the caller
/// gives. `use_spontaneous_callbacks` is always true, as in C++.
pub struct WireServerDescriptor<'a, Serializer, MemoryTransferService, Procs> {
    /// `descriptor.procs`.
    pub procs: &'a Procs,
    /// `descriptor.serializer`.
    pub serializer: &'a mut Serializer,
    /// `descriptor.memoryTransferService`.
    pub memory_transfer_service: &'a mut MemoryTransferService,
    /// `descriptor.useSpontaneousCallbacks`.
    pub use_spontaneous_callbacks: bool,
}

/// `gpu::webgpu::DawnWireServer`.
pub struct DawnWireServer<W: WireServer> {
    wire_server: W,
}

impl<W: WireServer> DawnWireServer<W> {
    /// `DawnWireServer::Create(serializer, memory_transfer_service, procs)`.
    /// The caller builds the Dawn wire server from the descriptor, in `make`.
    /// The C++ returns a `unique_ptr`, and here the value is returned.
    pub fn create<Serializer, MemoryTransferService, Procs>(
        serializer: &mut Serializer,
        memory_transfer_service: &mut MemoryTransferService,
        procs: &Procs,
        make: impl FnOnce(WireServerDescriptor<'_, Serializer, MemoryTransferService, Procs>) -> W,
    ) -> Self {
        let descriptor = WireServerDescriptor {
            procs,
            serializer,
            memory_transfer_service,
            use_spontaneous_callbacks: true,
        };
        Self {
            wire_server: make(descriptor),
        }
    }

    /// `HandleCommands(commands)`. The C++ takes volatile bytes of shared
    /// memory, and converts them to `std::span<const std::byte>`. Here the
    /// bytes are a slice, and the one overload is the slice one.
    pub fn handle_commands(&mut self, commands: &[u8]) -> bool {
        self.wire_server.handle_commands(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the bytes it was given.
    #[derive(Default)]
    struct FakeWireServer {
        received: Vec<u8>,
    }

    impl WireServer for FakeWireServer {
        fn handle_commands(&mut self, commands: &[u8]) -> bool {
            self.received = commands.to_vec();
            !commands.is_empty()
        }
    }

    #[test]
    fn create_passes_descriptor_and_forwards_commands() {
        let mut serializer = 1u8;
        let mut memory_transfer_service = 2u8;
        let procs = 3u8;
        let mut spontaneous = false;
        let mut server = DawnWireServer::create(
            &mut serializer,
            &mut memory_transfer_service,
            &procs,
            |descriptor| {
                spontaneous = descriptor.use_spontaneous_callbacks;
                assert_eq!(*descriptor.procs, 3);
                assert_eq!(*descriptor.serializer, 1);
                assert_eq!(*descriptor.memory_transfer_service, 2);
                FakeWireServer::default()
            },
        );
        assert!(spontaneous);
        assert!(server.handle_commands(&[1, 2, 3]));
        assert_eq!(server.wire_server.received, vec![1, 2, 3]);
        assert!(!server.handle_commands(&[]));
    }
}
