// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/ssl_socket.h`.

use crate::stream_socket::StreamSocket;

/// A stream socket that runs TLS.
pub trait SSLSocket: StreamSocket {
    /// Exports keying material for `label` into `out`, as RFC 5705 does. The
    /// `context` is optional. Returns a net error code.
    fn export_keying_material(
        &mut self,
        label: &str,
        context: Option<&[u8]>,
        out: &mut [u8],
    ) -> i32;
}
