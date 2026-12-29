// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/quota.h`.
//!
//! The constants and structs are ported, and so are the two `Mojo*` functions
//! as the trait [`QuotaFunctions`], which the core implements.

use chromeos_ash_s1::mojo_types::{MojoHandle, MojoResult};

/// `MojoSetQuotaFlags`.
pub type MojoSetQuotaFlags = u32;
/// `MOJO_LEGACY_SET_QUOTA_FLAG_NONE`.
pub const MOJO_LEGACY_SET_QUOTA_FLAG_NONE: MojoSetQuotaFlags = 0;

/// `struct MojoSetQuotaOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoSetQuotaOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoSetQuotaFlags,
}

/// `MojoQueryQuotaFlags`.
pub type MojoQueryQuotaFlags = u32;
/// `MOJO_LEGACY_QUERY_QUOTA_FLAG_NONE`.
pub const MOJO_LEGACY_QUERY_QUOTA_FLAG_NONE: MojoQueryQuotaFlags = 0;

/// `struct MojoQueryQuotaOptions`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MojoQueryQuotaOptions {
    /// `struct_size`.
    pub struct_size: u32,
    /// `flags`.
    pub flags: MojoQueryQuotaFlags,
}

/// `MOJO_LEGACY_QUOTA_LIMIT_NONE`: no limit.
pub const MOJO_LEGACY_QUOTA_LIMIT_NONE: u64 = u64::MAX;

/// `MojoQuotaType`.
pub type MojoQuotaType = u32;
/// `MOJO_LEGACY_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH`.
pub const MOJO_LEGACY_QUOTA_TYPE_RECEIVE_QUEUE_LENGTH: MojoQuotaType = 0;
/// `MOJO_LEGACY_QUOTA_TYPE_RECEIVE_QUEUE_MEMORY_SIZE`.
pub const MOJO_LEGACY_QUOTA_TYPE_RECEIVE_QUEUE_MEMORY_SIZE: MojoQuotaType = 1;
/// `MOJO_LEGACY_QUOTA_TYPE_UNREAD_MESSAGE_COUNT`.
pub const MOJO_LEGACY_QUOTA_TYPE_UNREAD_MESSAGE_COUNT: MojoQuotaType = 2;

/// The `Mojo*` quota functions. The core implements them.
pub trait QuotaFunctions {
    /// `MojoSetQuota`.
    fn mojo_set_quota(
        &self,
        handle: MojoHandle,
        quota_type: MojoQuotaType,
        limit: u64,
        options: Option<&MojoSetQuotaOptions>,
    ) -> Result<(), MojoResult>;

    /// `MojoQueryQuota`: returns `(limit, usage)`.
    fn mojo_query_quota(
        &self,
        handle: MojoHandle,
        quota_type: MojoQuotaType,
        options: Option<&MojoQueryQuotaOptions>,
    ) -> Result<(u64, u64), MojoResult>;
}
