// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Values from Mojo's public C headers that the core files use:
//! `public/c/system/types.h` and `public/c/system/quota.h`.

/// `MojoResult`: a `uint32_t` code. Zero is success.
pub type MojoResult = u32;

/// `MojoHandle`: a `uintptr_t`. Zero is the invalid handle.
pub type MojoHandle = usize;

pub const MOJO_HANDLE_INVALID: MojoHandle = 0;

pub const MOJO_RESULT_OK: MojoResult = 0;
pub const MOJO_RESULT_CANCELLED: MojoResult = 1;
pub const MOJO_RESULT_UNKNOWN: MojoResult = 2;
pub const MOJO_RESULT_INVALID_ARGUMENT: MojoResult = 3;
pub const MOJO_RESULT_DEADLINE_EXCEEDED: MojoResult = 4;
pub const MOJO_RESULT_NOT_FOUND: MojoResult = 5;
pub const MOJO_RESULT_ALREADY_EXISTS: MojoResult = 6;
pub const MOJO_RESULT_PERMISSION_DENIED: MojoResult = 7;
pub const MOJO_RESULT_RESOURCE_EXHAUSTED: MojoResult = 8;
pub const MOJO_RESULT_FAILED_PRECONDITION: MojoResult = 9;
pub const MOJO_RESULT_ABORTED: MojoResult = 10;
pub const MOJO_RESULT_OUT_OF_RANGE: MojoResult = 11;
pub const MOJO_RESULT_UNIMPLEMENTED: MojoResult = 12;
pub const MOJO_RESULT_INTERNAL: MojoResult = 13;
pub const MOJO_RESULT_UNAVAILABLE: MojoResult = 14;
pub const MOJO_RESULT_DATA_LOSS: MojoResult = 15;
pub const MOJO_RESULT_BUSY: MojoResult = 16;
pub const MOJO_RESULT_SHOULD_WAIT: MojoResult = 17;

/// `MojoHandleSignals`: a `uint32_t` bit set.
pub type MojoHandleSignals = u32;

pub const MOJO_HANDLE_SIGNAL_NONE: MojoHandleSignals = 0;
pub const MOJO_HANDLE_SIGNAL_READABLE: MojoHandleSignals = 1 << 0;
pub const MOJO_HANDLE_SIGNAL_WRITABLE: MojoHandleSignals = 1 << 1;
pub const MOJO_HANDLE_SIGNAL_PEER_CLOSED: MojoHandleSignals = 1 << 2;
pub const MOJO_HANDLE_SIGNAL_NEW_DATA_READABLE: MojoHandleSignals = 1 << 3;
pub const MOJO_HANDLE_SIGNAL_PEER_REMOTE: MojoHandleSignals = 1 << 4;
pub const MOJO_HANDLE_SIGNAL_QUOTA_EXCEEDED: MojoHandleSignals = 1 << 5;

/// `MojoQuotaType`: a `uint32_t`.
pub type MojoQuotaType = u32;

pub const MOJO_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH: MojoQuotaType = 0;
pub const MOJO_QUOTA_TYPE_RECEIVE_QUEUE_MEMORY_SIZE: MojoQuotaType = 1;
pub const MOJO_QUOTA_TYPE_UNREAD_MESSAGE_COUNT: MojoQuotaType = 2;

/// Passed as a limit to clear a quota.
pub const MOJO_QUOTA_LIMIT_NONE: u64 = u64::MAX;
