// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/types.h`.
//!
//! The C structs with a `struct_size` field keep it. The pointer and length pairs
//! become owned values: `mojo_core_path` is `None` for a null pointer, and its
//! length is the length of the vector, so no separate length field is kept.

/// `MojoTimeTicks`.
pub type MojoTimeTicks = i64;
/// `MojoHandle`.
pub type MojoHandle = usize;
/// `MOJO_LEGACY_HANDLE_INVALID`.
pub const MOJO_LEGACY_HANDLE_INVALID: MojoHandle = 0;

/// `MojoResult`.
pub type MojoResult = u32;
pub const MOJO_LEGACY_RESULT_OK: MojoResult = 0;
pub const MOJO_LEGACY_RESULT_CANCELLED: MojoResult = 1;
pub const MOJO_LEGACY_RESULT_UNKNOWN: MojoResult = 2;
pub const MOJO_LEGACY_RESULT_INVALID_ARGUMENT: MojoResult = 3;
pub const MOJO_LEGACY_RESULT_DEADLINE_EXCEEDED: MojoResult = 4;
pub const MOJO_LEGACY_RESULT_NOT_FOUND: MojoResult = 5;
pub const MOJO_LEGACY_RESULT_ALREADY_EXISTS: MojoResult = 6;
pub const MOJO_LEGACY_RESULT_PERMISSION_DENIED: MojoResult = 7;
pub const MOJO_LEGACY_RESULT_RESOURCE_EXHAUSTED: MojoResult = 8;
pub const MOJO_LEGACY_RESULT_FAILED_PRECONDITION: MojoResult = 9;
pub const MOJO_LEGACY_RESULT_ABORTED: MojoResult = 10;
pub const MOJO_LEGACY_RESULT_OUT_OF_RANGE: MojoResult = 11;
pub const MOJO_LEGACY_RESULT_UNIMPLEMENTED: MojoResult = 12;
pub const MOJO_LEGACY_RESULT_INTERNAL: MojoResult = 13;
pub const MOJO_LEGACY_RESULT_UNAVAILABLE: MojoResult = 14;
pub const MOJO_LEGACY_RESULT_DATA_LOSS: MojoResult = 15;
pub const MOJO_LEGACY_RESULT_BUSY: MojoResult = 16;
pub const MOJO_LEGACY_RESULT_SHOULD_WAIT: MojoResult = 17;

/// `MojoInitializeFlags`.
pub type MojoInitializeFlags = u32;
pub const MOJO_LEGACY_INITIALIZE_FLAG_NONE: MojoInitializeFlags = 0;
pub const MOJO_LEGACY_INITIALIZE_FLAG_AS_BROKER: MojoInitializeFlags = 1;
pub const MOJO_LEGACY_INITIALIZE_FLAG_FORCE_DIRECT_SHARED_MEMORY_ALLOCATION: MojoInitializeFlags =
    2;
pub const MOJO_LEGACY_INITIALIZE_FLAG_LOAD_ONLY: MojoInitializeFlags = 4;

/// `MojoInitializeOptions`.
#[repr(C, align(8))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MojoInitializeOptions {
    pub struct_size: u32,
    pub flags: MojoInitializeFlags,
    /// `mojo_core_path`, with its length given by the vector.
    pub mojo_core_path: Option<Vec<u8>>,
    pub argc: i32,
    /// `argv`. Each argument is bytes, since C strings need not be UTF-8.
    pub argv: Option<Vec<Vec<u8>>>,
}

/// `MojoShutdownFlags`.
pub type MojoShutdownFlags = u32;
pub const MOJO_LEGACY_SHUTDOWN_FLAG_NONE: MojoShutdownFlags = 0;

/// `MojoShutdownOptions`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoShutdownOptions {
    pub struct_size: u32,
    pub flags: MojoShutdownFlags,
}

/// `MojoHandleSignals`.
pub type MojoHandleSignals = u32;
pub const MOJO_LEGACY_HANDLE_SIGNAL_NONE: MojoHandleSignals = 0;
pub const MOJO_LEGACY_HANDLE_SIGNAL_READABLE: MojoHandleSignals = 1 << 0;
pub const MOJO_LEGACY_HANDLE_SIGNAL_WRITABLE: MojoHandleSignals = 1 << 1;
pub const MOJO_LEGACY_HANDLE_SIGNAL_PEER_CLOSED: MojoHandleSignals = 1 << 2;
pub const MOJO_LEGACY_HANDLE_SIGNAL_NEW_DATA_READABLE: MojoHandleSignals = 1 << 3;
pub const MOJO_LEGACY_HANDLE_SIGNAL_PEER_REMOTE: MojoHandleSignals = 1 << 4;
pub const MOJO_LEGACY_HANDLE_SIGNAL_QUOTA_EXCEEDED: MojoHandleSignals = 1 << 5;

/// `MojoHandleSignalsState`.
#[repr(C, align(4))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoHandleSignalsState {
    pub satisfied_signals: MojoHandleSignals,
    pub satisfiable_signals: MojoHandleSignals,
}
