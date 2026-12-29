// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `mojo::SimpleWatcher` and of the writable `net::IOBuffer` that
//! the readers of data pipes need.
//!
//! The data pipes of `chromium-mojom` have no readiness signal. So the watcher
//! is supplied by the caller through [`SimpleWatcherFactory`], and the caller
//! is the part that writes into the other end of the pipe, so it knows when the
//! pipe is ready. The watcher works as `mojo::SimpleWatcher` with
//! `ArmingPolicy::MANUAL`: [`SimpleWatcher::arm_or_notify`] asks for one call of
//! the callback once the pipe is ready, and when the pipe is ready already, the
//! call is made later, not inside `arm_or_notify`.
//!
//! Dropping the watcher is the C++ `Cancel()` and destructor: a dropped watcher
//! makes no more calls.

use std::rc::Rc;

use chromium_mojom::bindings::DataPipeConsumer;

/// The signal that woke a watcher: `MojoResult` of `OnHandleReadable`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeSignal {
    /// `MOJO_RESULT_OK`: the pipe has data to read.
    Readable,
    /// `MOJO_RESULT_FAILED_PRECONDITION`: the other end is closed.
    PeerClosed,
}

/// `mojo::SimpleWatcher` with `ArmingPolicy::MANUAL`, on the readable and
/// peer-closed signals of a data pipe consumer.
pub trait SimpleWatcher {
    /// `ArmOrNotify()`: arranges for the callback to run once with the pipe's
    /// signal. If the signal is there already, the callback is queued, and it
    /// does not run inside this call.
    fn arm_or_notify(&mut self);
}

/// Creates the watchers of this crate.
pub trait SimpleWatcherFactory {
    /// Watches `pipe` for readable and peer-closed. `on_signal` runs with the
    /// signal when the watcher is armed and the signal arrives.
    fn watch(
        &self,
        pipe: &DataPipeConsumer,
        on_signal: Rc<dyn Fn(PipeSignal)>,
    ) -> Box<dyn SimpleWatcher>;
}

/// The writable part of a `net::IOBuffer`. A pending read keeps the buffer, and
/// the data arrives later, so the buffer writes through a shared reference.
pub trait WritableIOBuffer {
    /// The size of the buffer, as `size()` of `net::IOBuffer`.
    fn size(&self) -> i32;

    /// `span().copy_prefix_from(src)`: copies `src` to the start of the buffer.
    /// `src` is no longer than the buffer.
    fn copy_prefix_from(&self, src: &[u8]);
}
