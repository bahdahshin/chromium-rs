// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-in for `mojo::SimpleWatcher`, which the C++ `BodyReader`, the string
//! upload pipe getter and the body writer use to be told when a data pipe is
//! ready.
//!
//! The Rust `chromium-mojom` data pipes have no readiness signal, so the watcher
//! is supplied by the caller through [`SimpleWatcherFactory`], as
//! `DataPipeDrainerFactory` is in `services-network-s4`. The caller is the part
//! that reads or writes the other end of the pipe, so it is the one that knows
//! when the pipe is ready.
//!
//! The watcher works as in C++ with `ArmingPolicy::MANUAL`: `arm_or_notify`
//! asks for one call of `on_ready` when the pipe becomes ready, and if the pipe
//! is ready already, the call is made later, on the task queue, not inside
//! `arm_or_notify`.

use std::rc::Rc;

use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};

/// `mojo::SimpleWatcher` with `ArmingPolicy::MANUAL`.
pub trait SimpleWatcher {
    /// `ArmOrNotify()`: arranges for `on_ready` to be called once the pipe is
    /// ready. If it is ready now, `on_ready` is posted, not called here.
    fn arm_or_notify(&self);
}

/// Creates the watchers for the pipes of this crate.
pub trait SimpleWatcherFactory {
    /// Watches the readable and peer-closed signals of `pipe`.
    fn watch_consumer(
        &self,
        pipe: &DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher>;

    /// Watches the writable signal of `pipe`.
    fn watch_producer(
        &self,
        pipe: &DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher>;
}
