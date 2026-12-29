// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/socket_descriptor.h` and `net/socket/socket_descriptor.cc`.
//!
//! The POSIX descriptor is an `int`. The `socket()` system call is not in
//! `std`, so the caller supplies it through [`PlatformSocketApi`].

/// A platform socket descriptor. On POSIX systems this is a file descriptor.
pub type SocketDescriptor = i32;

/// The value of an invalid socket descriptor.
pub const INVALID_SOCKET: SocketDescriptor = -1;

/// The operating system call that creates a socket.
pub trait PlatformSocketApi {
    /// Creates a socket, like `socket(family, type, protocol)`. Returns
    /// [`INVALID_SOCKET`] on failure.
    fn socket(&self, family: i32, socket_type: i32, protocol: i32) -> SocketDescriptor;
}

/// Creates a platform socket with `api`. Returns [`INVALID_SOCKET`] on failure.
pub fn create_platform_socket(
    api: &dyn PlatformSocketApi,
    family: i32,
    socket_type: i32,
    protocol: i32,
) -> SocketDescriptor {
    api.socket(family, socket_type, protocol)
}
