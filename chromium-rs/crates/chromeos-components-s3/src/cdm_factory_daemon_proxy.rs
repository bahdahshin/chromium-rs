// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/cdm_factory_daemon/cdm_factory_daemon_proxy.h`
//! and `.cc`.
//!
//! The class is an abstract base: it binds receivers of the
//! `cdm::mojom::BrowserCdmFactory` interface, and a subclass implements the
//! methods. That interface is generated from `browser_cdm_factory.mojom`,
//! which no crate ports. This proxy calls none of its methods, so
//! [`BrowserCdmFactory`] has none here.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};

/// `cdm::mojom::BrowserCdmFactory`. Its methods are generated from the mojom
/// file, and this proxy does not call them.
pub trait BrowserCdmFactory {}

/// `chromeos::CdmFactoryDaemonProxy`.
pub struct CdmFactoryDaemonProxy {
    /// `mojo_task_runner_`: the sequence that the proxy was created on. The C++
    /// takes `SequencedTaskRunner::GetCurrentDefault()`, which is passed in here.
    pub mojo_task_runner: Rc<TaskQueue>,
    receivers: ReceiverSet<dyn BrowserCdmFactory>,
}

impl CdmFactoryDaemonProxy {
    /// Creates the proxy on `mojo_task_runner`.
    pub fn new(mojo_task_runner: Rc<TaskQueue>) -> Self {
        Self {
            mojo_task_runner,
            receivers: ReceiverSet::default(),
        }
    }

    /// `BindReceiver`: serves `receiver` with `target`. `target` must not own
    /// this proxy, or neither is released (see the crate notes on cycles).
    pub fn bind_receiver(
        &self,
        target: Rc<dyn BrowserCdmFactory>,
        receiver: PendingReceiver<dyn BrowserCdmFactory>,
    ) -> u64 {
        self.receivers.add(target, receiver)
    }

    /// The number of receivers that are bound.
    pub fn receiver_count(&self) -> usize {
        self.receivers.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeFactory;
    impl BrowserCdmFactory for FakeFactory {}

    #[test]
    fn bind_receiver_adds_one_receiver() {
        let queue = Rc::new(TaskQueue::default());
        let proxy = CdmFactoryDaemonProxy::new(queue.clone());
        assert_eq!(proxy.receiver_count(), 0);
        let (_remote, receiver) = chromium_mojom::bindings::pipe::<dyn BrowserCdmFactory>(&queue);
        let target: Rc<dyn BrowserCdmFactory> = Rc::new(FakeFactory);
        proxy.bind_receiver(target, receiver);
        assert_eq!(proxy.receiver_count(), 1);
    }
}
