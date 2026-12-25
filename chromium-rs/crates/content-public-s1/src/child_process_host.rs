// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/child_process_host.h`.
//!
//! The header is an interface, so the port is a trait. The static functions
//! `Create`, `GenerateChildProcessUniqueId` and `GetChildPath` are not ported:
//! their bodies are not in this slice, and they start processes. See the crate
//! documentation.

use std::fs::File;
use std::os::fd::OwnedFd;

use crate::content_constants::INVALID_CHILD_PROCESS_UNIQUE_ID;

/// `ChildProcessHost::kInvalidUniqueID`: never the ID of a child process.
pub const INVALID_UNIQUE_ID: i32 = INVALID_CHILD_PROCESS_UNIQUE_ID;

/// `ChildProcessHost::CHILD_NORMAL`: no special behaviour.
pub const CHILD_NORMAL: i32 = 0;
/// `ChildProcessHost::CHILD_ALLOW_SELF` (Linux and ChromeOS): the child may be
/// execed from `/proc/self/exe`.
pub const CHILD_ALLOW_SELF: i32 = 1 << 0;
/// `ChildProcessHost::CHILD_RENDERER` (Linux and ChromeOS): the child is a
/// renderer.
pub const CHILD_RENDERER: i32 = 1 << 1;

/// `content::ChildProcessHost`: the host side of a child process.
pub trait ChildProcessHost {
    /// The `mojo::OutgoingInvitation` of the host.
    type MojoInvitation;

    /// The `mojo::GenericPendingReceiver` of an interface to bind in the child.
    type GenericPendingReceiver;

    /// `ForceShutdown`: sends the shutdown message to the child process.
    fn force_shutdown(&self);

    /// `GetMojoInvitation`: the outgoing invitation. It may be `None` when
    /// someone else has taken ownership of it.
    fn mojo_invitation(&mut self) -> &mut Option<Self::MojoInvitation>;

    /// `CreateChannel`: creates a legacy IPC channel over a Mojo message pipe.
    fn create_channel(&self);

    /// `IsChannelOpening`: `CreateChannel` was called and `OnChannelConnected`
    /// has not run yet.
    fn is_channel_opening(&self) -> bool;

    /// `BindReceiver`: binds an interface exposed by the child process.
    fn bind_receiver(&self, receiver: Self::GenericPendingReceiver);

    /// `SetBatterySaverMode`: asks the child to prioritize energy efficiency.
    fn set_battery_saver_mode(&self, battery_saver_mode_enabled: bool);

    /// `ReinitializeLogging` (Chrome OS): reinitializes the logging of the child
    /// with the given destination and log file.
    fn reinitialize_logging(&self, logging_dest: u32, log_file_descriptor: OwnedFd);

    /// `DumpProfilingData`: writes the accumulated code profile to the
    /// configured file, then calls `callback`.
    fn dump_profiling_data(&self, callback: Box<dyn FnOnce()>);

    /// `SetProfilingFile`: sets the profiling file of the child process.
    fn set_profiling_file(&self, file: File);
}
