// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/command_buffer/client/dawn_wire_client.h` and `.cc`.
//!
//! The C++ class derives from `dawn::wire::WireClient`, which is the Dawn
//! library and is not in the workspace. Here the base is the [`WireClient`]
//! trait, which the caller supplies, and [`DawnWireClient`] holds one.

/// `dawn::wire::WireClient`: the part of Dawn that handles the wire commands.
pub trait WireClient {
    /// `HandleCommands(commands)`: returns false if the commands are invalid.
    fn handle_commands(&mut self, commands: &[u8]) -> bool;
}

/// `gpu::webgpu::DawnWireClient`.
pub struct DawnWireClient<W: WireClient> {
    wire_client: W,
}

impl<W: WireClient> DawnWireClient<W> {
    /// Makes a client from the Dawn wire client. The C++ forwards the
    /// constructor arguments to the base class.
    pub fn new(wire_client: W) -> Self {
        Self { wire_client }
    }

    /// `HandleCommands(commands)`. The C++ takes volatile bytes of shared
    /// memory, and hides the `std::span` overload of the base. Here the bytes
    /// are a slice, and the one overload is the slice one.
    pub fn handle_commands(&mut self, commands: &[u8]) -> bool {
        self.wire_client.handle_commands(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordingWireClient {
        seen: Vec<u8>,
    }

    impl WireClient for RecordingWireClient {
        fn handle_commands(&mut self, commands: &[u8]) -> bool {
            self.seen = commands.to_vec();
            !commands.is_empty()
        }
    }

    #[test]
    fn commands_are_passed_to_the_wire_client() {
        let mut client = DawnWireClient::new(RecordingWireClient::default());
        assert!(client.handle_commands(&[1, 2, 3]));
        assert_eq!(client.wire_client.seen, vec![1, 2, 3]);
        assert!(!client.handle_commands(&[]));
    }
}
