// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/viz/host/compositing_mode_reporter_impl.h` and `.cc`.

use crate::compositing_mode_watcher::{CompositingModeReporter, CompositingModeWatcher};
use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, RemoteSet};
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// `viz::CompositingModeReporterImpl`.
///
/// The C++ binds its receivers to `this`. Here a receiver is bound to a small
/// target that holds a `Weak` reference to the reporter, so the receivers do not
/// keep the reporter alive. Bind through [`CompositingModeReporterImpl::bind_receiver`].
#[derive(Default)]
pub struct CompositingModeReporterImpl {
    /// True until `set_using_software_compositing` is called. It is never set
    /// back.
    gpu: Cell<bool>,
    receivers: ReceiverSet<dyn CompositingModeReporter>,
    watchers: RemoteSet<dyn CompositingModeWatcher>,
}

impl CompositingModeReporterImpl {
    /// `CompositingModeReporterImpl()`: GPU compositing is in use until told
    /// otherwise.
    pub fn new() -> Self {
        Self {
            gpu: Cell::new(true),
            receivers: ReceiverSet::default(),
            watchers: RemoteSet::default(),
        }
    }

    /// `BindReceiver`: adds a receiver for another consumer of the interface.
    pub fn bind_receiver(self: &Rc<Self>, receiver: PendingReceiver<dyn CompositingModeReporter>) {
        let target: Rc<dyn CompositingModeReporter> = Rc::new(ReporterTarget(Rc::downgrade(self)));
        self.receivers.add(target, receiver);
    }

    /// `SetUsingSoftwareCompositing`: a one-way change. Every registered watcher
    /// is told.
    pub fn set_using_software_compositing(&self) {
        self.gpu.set(false);
        self.watchers
            .call_all(|watcher| watcher.compositing_mode_fallback_to_software());
    }

    /// Whether GPU compositing is still in use.
    pub fn is_using_gpu(&self) -> bool {
        self.gpu.get()
    }

    /// `AddCompositingModeWatcher`.
    fn add_compositing_mode_watcher(&self, watcher: PendingRemote<dyn CompositingModeWatcher>) {
        let watcher_remote = watcher.bind();
        if !self.gpu.get() {
            watcher_remote.call(|watcher| watcher.compositing_mode_fallback_to_software());
        }
        self.watchers.add(watcher_remote.unbind());
    }
}

/// The target of the receivers. It holds only a `Weak` reference to the
/// reporter. A call that arrives after the reporter is gone is dropped.
struct ReporterTarget(Weak<CompositingModeReporterImpl>);

impl CompositingModeReporter for ReporterTarget {
    fn add_compositing_mode_watcher(&self, watcher: PendingRemote<dyn CompositingModeWatcher>) {
        if let Some(reporter) = self.0.upgrade() {
            reporter.add_compositing_mode_watcher(watcher);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use std::cell::RefCell;

    /// Counts the fallback calls that a watcher receives.
    struct FakeWatcher {
        fallbacks: Rc<RefCell<u32>>,
    }

    impl CompositingModeWatcher for FakeWatcher {
        fn compositing_mode_fallback_to_software(&self) {
            *self.fallbacks.borrow_mut() += 1;
        }
    }

    /// Registers a watcher through the reporter. Returns its call count and
    /// its receiver, which must stay alive for the watcher to get calls.
    fn add_watcher(
        queue: &TaskQueue,
        reporter: &Rc<CompositingModeReporterImpl>,
    ) -> (Rc<RefCell<u32>>, Receiver<dyn CompositingModeWatcher>) {
        let fallbacks = Rc::new(RefCell::new(0));
        let (remote, receiver) = pipe::<dyn CompositingModeWatcher>(queue);
        let target: Rc<dyn CompositingModeWatcher> = Rc::new(FakeWatcher {
            fallbacks: Rc::clone(&fallbacks),
        });
        let bound = receiver.bind(target);
        let reporter_remote = client_remote(queue, reporter);
        reporter_remote.call(move |reporter| reporter.add_compositing_mode_watcher(remote));
        queue.run_until_idle();
        (fallbacks, bound)
    }

    fn client_remote(
        queue: &TaskQueue,
        reporter: &Rc<CompositingModeReporterImpl>,
    ) -> chromium_mojom::bindings::Remote<dyn CompositingModeReporter> {
        let (remote, receiver) = pipe::<dyn CompositingModeReporter>(queue);
        reporter.bind_receiver(receiver);
        remote.bind()
    }

    #[test]
    fn gpu_is_the_default() {
        let reporter = Rc::new(CompositingModeReporterImpl::new());
        assert!(reporter.is_using_gpu());
    }

    #[test]
    fn watcher_added_after_software_fallback_is_told_at_once() {
        let queue = TaskQueue::default();
        let reporter = Rc::new(CompositingModeReporterImpl::new());
        reporter.set_using_software_compositing();
        assert!(!reporter.is_using_gpu());
        let (fallbacks, _watcher) = add_watcher(&queue, &reporter);
        assert_eq!(*fallbacks.borrow(), 1);
    }

    #[test]
    fn watcher_added_on_gpu_is_told_only_on_fallback() {
        let queue = TaskQueue::default();
        let reporter = Rc::new(CompositingModeReporterImpl::new());
        let (fallbacks, _watcher) = add_watcher(&queue, &reporter);
        assert_eq!(*fallbacks.borrow(), 0);
        reporter.set_using_software_compositing();
        queue.run_until_idle();
        assert_eq!(*fallbacks.borrow(), 1);
        // The change is one-way: a second call tells the watchers again.
        reporter.set_using_software_compositing();
        queue.run_until_idle();
        assert_eq!(*fallbacks.borrow(), 2);
    }

    #[test]
    fn receiver_does_not_keep_the_reporter_alive() {
        let queue = TaskQueue::default();
        let reporter = Rc::new(CompositingModeReporterImpl::new());
        let _remote = client_remote(&queue, &reporter);
        assert_eq!(Rc::strong_count(&reporter), 1);
        let weak = Rc::downgrade(&reporter);
        drop(reporter);
        assert!(weak.upgrade().is_none());
    }
}
