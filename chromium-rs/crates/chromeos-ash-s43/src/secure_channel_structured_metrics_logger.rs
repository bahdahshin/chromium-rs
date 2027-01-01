// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/client/secure_channel_structured_metrics_logger.{h,cc}`.
//!
//! The C++ class implements `mojom::SecureChannelStructuredMetricsLogger` and
//! holds its own receiver. The three log methods are not in the C++ class, so
//! the implementation is passed to [`SecureChannelStructuredMetricsLogger::generate_remote`]
//! as an `Rc`. The receiver holds it, and this logger does not own the
//! implementation, so no cycle is made.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::SecureChannelStructuredMetricsLogger as MojomSecureChannelStructuredMetricsLogger;

/// The receiver of the structured metrics logger. It is unbound until
/// [`Self::generate_remote`] is called.
#[derive(Default)]
pub struct SecureChannelStructuredMetricsLogger {
    receiver: RefCell<Option<Receiver<dyn MojomSecureChannelStructuredMetricsLogger>>>,
}

impl SecureChannelStructuredMetricsLogger {
    /// Creates a logger with no receiver.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GenerateRemote()`: binds a new pipe whose receiver calls `implementation`,
    /// and returns the remote end. The previous receiver, if any, is dropped.
    pub fn generate_remote(
        &self,
        queue: &TaskQueue,
        implementation: Rc<dyn MojomSecureChannelStructuredMetricsLogger>,
    ) -> PendingRemote<dyn MojomSecureChannelStructuredMetricsLogger> {
        let (remote, receiver) = pipe::<dyn MojomSecureChannelStructuredMetricsLogger>(queue);
        let previous = self.receiver.replace(Some(receiver.bind(implementation)));
        drop(previous);
        remote
    }

    /// `UnbindReceiver()`: closes the pipe.
    pub fn unbind_receiver(&self) {
        let previous = self.receiver.take();
        drop(previous);
    }
}
