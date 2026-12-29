// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/mojo_proxy/mojo_core/public/c/system/functions.h`.
//!
//! The C header declares the functions of the Mojo system, which the Mojo core
//! library defines. The export macros are left out. This is an interface only: the
//! implementation is not in this crate.

use chromeos_ash_s1::mojo_types::{
    MojoHandle, MojoHandleSignalsState, MojoInitializeOptions, MojoResult, MojoShutdownOptions,
    MojoTimeTicks,
};

/// The functions of `mojo_legacy` in `functions.h`. A null C pointer is `None`.
pub trait MojoLegacySystem {
    /// `MojoInitialize`.
    fn mojo_initialize(&mut self, options: Option<&MojoInitializeOptions>) -> MojoResult;

    /// `MojoShutdown`.
    fn mojo_shutdown(&mut self, options: Option<&MojoShutdownOptions>) -> MojoResult;

    /// `MojoGetTimeTicksNow`.
    fn mojo_get_time_ticks_now(&self) -> MojoTimeTicks;

    /// `MojoClose`.
    fn mojo_close(&mut self, handle: MojoHandle) -> MojoResult;

    /// `MojoQueryHandleSignalsState`: writes the state of `handle` into
    /// `signals_state`, if it is given.
    fn mojo_query_handle_signals_state(
        &self,
        handle: MojoHandle,
        signals_state: Option<&mut MojoHandleSignalsState>,
    ) -> MojoResult;
}
