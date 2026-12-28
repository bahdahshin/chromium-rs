// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/cpp/system/trap.h`
//! and `trap.cc`: the `mojo_legacy::TrapHandle` class and `CreateTrap`.
//!
//! `MojoCreateTrap` is the trait method `mojo_create_trap` of
//! `chromeos_ash_s3::mojo_core::public::c::system::trap::TrapFunctions`, which
//! the caller passes in.

use chromeos_ash_s1::mojo_types::{MojoHandle, MojoResult, MOJO_LEGACY_RESULT_OK};
use chromeos_ash_s3::mojo_core::public::c::system::trap::{MojoTrapEventHandler, TrapFunctions};
use chromeos_ash_s7::handle::{Handle, HandleLike, ScopedHandleBase};

/// `mojo_legacy::TrapHandle`: a `Handle` with the trap type. Copies and
/// assignments are allowed, as in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrapHandle(Handle);

impl TrapHandle {
    /// `TrapHandle(MojoHandle value)`.
    pub fn new(value: MojoHandle) -> Self {
        TrapHandle(Handle::new(value))
    }
}

impl HandleLike for TrapHandle {
    fn from_value(value: MojoHandle) -> Self {
        TrapHandle::new(value)
    }

    fn value(&self) -> MojoHandle {
        self.0.value()
    }
}

/// `ScopedTrapHandle`: `ScopedHandleBase<TrapHandle>`.
pub type ScopedTrapHandle = ScopedHandleBase<TrapHandle>;

/// `mojo_legacy::CreateTrap`. On success the new trap is stored in
/// `trap_handle`, and the result is `MOJO_LEGACY_RESULT_OK`. On failure the
/// result of `MojoCreateTrap` is returned, and `trap_handle` is not changed.
pub fn create_trap(
    system: &dyn TrapFunctions,
    handler: MojoTrapEventHandler,
    trap_handle: &mut ScopedTrapHandle,
) -> MojoResult {
    match system.mojo_create_trap(handler, None) {
        Ok(handle) => {
            trap_handle.reset(Some(TrapHandle::new(handle)));
            MOJO_LEGACY_RESULT_OK
        }
        Err(rv) => rv,
    }
}
