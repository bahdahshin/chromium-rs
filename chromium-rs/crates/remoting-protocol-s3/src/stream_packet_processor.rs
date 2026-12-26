// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/stream_packet_processor.h`.

use std::rc::Rc;

use net_base_s4::io_buffer::IOBufferWithSize;

/// Helper trait to process packets from and to the StreamPacketSocket.
pub trait StreamPacketProcessor {
    /// Packs data into a packet to be sent over the packet socket. Returns `None`
    /// if the data is malformed.
    fn pack(&self, data: &[u8]) -> Option<Rc<IOBufferWithSize>>;

    /// Unpacks a packet from the packet socket's buffer. `bytes_consumed` is set to
    /// the number of bytes it consumed from `data`. If the packet can't be unpacked
    /// (generally because the packet is not fully received), `None` is returned and
    /// `bytes_consumed` is set to 0.
    fn unpack(&self, data: &[u8], bytes_consumed: &mut usize) -> Option<Rc<IOBufferWithSize>>;
}
