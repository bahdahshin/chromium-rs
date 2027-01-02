// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/enterprise_companion/ipc_support.{h,cc}`.
//!
//! [`ScopedIPCSupportWrapper`] starts Mojo as the broker process, and runs its
//! IPC support on a dedicated thread, for as long as the wrapper lives. There is
//! no Mojo core in this workspace, so [`MojoCore`] stands in for
//! `mojo::core::Init` and `ScopedIPCSupport`. The C++ `IpcThread` is a
//! [`TaskQueue`] here, which the caller pumps on its own thread.

use chromium_base::task::TaskQueue;

/// The part of `mojo::core` that this file uses.
pub trait MojoCore {
    /// `mojo::core::Init({.is_broker_process = true})`.
    fn init(&self, is_broker_process: bool);
    /// `std::make_unique<mojo::core::ScopedIPCSupport>(task_runner, CLEAN)`.
    /// Dropping the returned value shuts the IPC support down.
    fn start_ipc_support(&self, ipc_thread: &TaskQueue) -> Box<dyn ScopedIpcSupport>;
}

/// `mojo::core::ScopedIPCSupport`.
pub trait ScopedIpcSupport {}

/// `enterprise_companion::ScopedIPCSupportWrapper`.
pub struct ScopedIPCSupportWrapper {
    /// `ipc_thread_`: declared before `ipc_support_`, so it outlives it.
    ipc_thread: TaskQueue,
    /// `ipc_support_`: dropped first, as in C++.
    ipc_support: Option<Box<dyn ScopedIpcSupport>>,
}

impl ScopedIPCSupportWrapper {
    /// `ScopedIPCSupportWrapper()`.
    pub fn new(mojo_core: &dyn MojoCore) -> Self {
        mojo_core.init(true);
        let ipc_thread = TaskQueue::default();
        let ipc_support = mojo_core.start_ipc_support(&ipc_thread);
        Self {
            ipc_thread,
            ipc_support: Some(ipc_support),
        }
    }

    /// The IPC thread, which the caller pumps.
    pub fn ipc_thread(&self) -> &TaskQueue {
        &self.ipc_thread
    }
}

impl Drop for ScopedIPCSupportWrapper {
    fn drop(&mut self) {
        self.ipc_support = None;
    }
}
