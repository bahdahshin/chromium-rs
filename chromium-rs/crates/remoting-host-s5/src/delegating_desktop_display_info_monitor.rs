// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/delegating_desktop_display_info_monitor.{h,cc}`.
//!
//! The underlying monitor is held as `Weak<RefCell<..>>`, because starting it
//! needs `&mut self`. For the same reason `get_latest_display_info()` cannot
//! return a reference that outlives the borrow: see
//! [`DelegatingDesktopDisplayInfoMonitor::with_latest_display_info`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::TaskQueue;
use remoting_host_s1::desktop_display_info::DesktopDisplayInfo;
use remoting_host_s1::desktop_display_info_monitor::DesktopDisplayInfoMonitor;

/// `DelegatingDesktopDisplayInfoMonitor::OnUnderlyingDisplayInfoChanged()`:
/// notifies the callbacks, if the monitor still exists.
fn on_underlying_display_info_changed(callbacks: &Weak<CallbackList<()>>) {
    if let Some(callbacks) = callbacks.upgrade() {
        callbacks.notify(&());
    }
}

/// `DelegatingDesktopDisplayInfoMonitor`. It shares the underlying monitor, and
/// keeps its own started state and callbacks.
pub struct DelegatingDesktopDisplayInfoMonitor {
    /// The task queue of the current sequence, used where C++ posts to
    /// `SequencedTaskRunner::GetCurrentDefault()`.
    task_queue: TaskQueue,
    underlying: Weak<RefCell<dyn DesktopDisplayInfoMonitor>>,
    started: bool,
    // Shared, so that the subscription to the underlying monitor and the
    // posted task can refer to it weakly, as the C++ WeakPtr does.
    callbacks: Rc<CallbackList<()>>,
    underlying_subscription: Option<Subscription>,
}

impl DelegatingDesktopDisplayInfoMonitor {
    /// `DelegatingDesktopDisplayInfoMonitor(WeakPtr<DesktopDisplayInfoMonitor>)`.
    /// `task_queue` is the queue of the current sequence.
    pub fn new(
        underlying: Weak<RefCell<dyn DesktopDisplayInfoMonitor>>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            task_queue,
            underlying,
            started: false,
            callbacks: Rc::new(CallbackList::default()),
            underlying_subscription: None,
        }
    }

    /// `DesktopDisplayInfoMonitor::Start()`. Does nothing if the monitor is
    /// already started, or if the underlying monitor is gone.
    pub fn start(&mut self) {
        let Some(underlying) = self.underlying.upgrade() else {
            return;
        };
        if self.started {
            return;
        }
        self.started = true;
        let weak_callbacks = Rc::downgrade(&self.callbacks);
        self.underlying_subscription =
            Some(underlying.borrow_mut().add_callback(Rc::new(move || {
                on_underlying_display_info_changed(&weak_callbacks)
            })));
        let underlying_started = underlying.borrow().is_started();
        if underlying_started {
            let has_info = underlying.borrow().get_latest_display_info().is_some();
            if has_info {
                // Notify on the next task, to prevent reentrancy issues.
                let weak_callbacks = Rc::downgrade(&self.callbacks);
                self.task_queue
                    .post(move || on_underlying_display_info_changed(&weak_callbacks));
            }
        } else {
            underlying.borrow_mut().start();
        }
    }

    /// `DesktopDisplayInfoMonitor::IsStarted()`.
    pub fn is_started(&self) -> bool {
        self.started
    }

    /// Calls `f` with the latest display info, as `GetLatestDisplayInfo()`
    /// does. The info is `None` if this monitor is not started, the underlying
    /// monitor is gone, or the underlying monitor has no info yet.
    ///
    /// The underlying monitor stays borrowed while `f` runs, so `f` must not
    /// call back into the underlying monitor.
    pub fn with_latest_display_info<R>(
        &self,
        f: impl FnOnce(Option<&DesktopDisplayInfo>) -> R,
    ) -> R {
        if !self.started {
            return f(None);
        }
        let Some(underlying) = self.underlying.upgrade() else {
            return f(None);
        };
        let underlying = underlying.borrow();
        f(underlying.get_latest_display_info())
    }

    /// `DesktopDisplayInfoMonitor::AddCallback()`. The callback is removed when
    /// the subscription is dropped.
    pub fn add_callback(&mut self, callback: Rc<dyn Fn()>) -> Subscription {
        self.callbacks.add(move |_: &()| callback())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remoting_host_s1::desktop_display_info::DisplayGeometry;
    use std::cell::Cell;

    /// `FakeDesktopDisplayInfoMonitor`.
    #[derive(Default)]
    struct FakeMonitor {
        started: bool,
        info: Option<DesktopDisplayInfo>,
        callbacks: CallbackList<()>,
    }

    impl FakeMonitor {
        fn add_fake_display(&mut self) {
            let info = self.info.get_or_insert_with(DesktopDisplayInfo::default);
            let id = info.displays().len() as ScreenIdAlias;
            info.add_display(DisplayGeometry::new(
                id,
                0,
                0,
                1920,
                1080,
                96,
                32,
                true,
                String::new(),
            ));
        }

        fn notify_change(&self) {
            self.callbacks.notify(&());
        }
    }

    type ScreenIdAlias = remoting_host_s1::webrtc_types::ScreenId;

    impl DesktopDisplayInfoMonitor for FakeMonitor {
        fn start(&mut self) {
            self.started = true;
        }

        fn is_started(&self) -> bool {
            self.started
        }

        fn get_latest_display_info(&self) -> Option<&DesktopDisplayInfo> {
            self.info.as_ref()
        }

        fn add_callback(&mut self, callback: Rc<dyn Fn()>) -> Subscription {
            self.callbacks.add(move |_: &()| callback())
        }
    }

    struct Fixture {
        queue: TaskQueue,
        underlying: Rc<RefCell<FakeMonitor>>,
        monitor: DelegatingDesktopDisplayInfoMonitor,
        notified: Rc<Cell<u32>>,
        subscription: Option<Subscription>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let underlying = Rc::new(RefCell::new(FakeMonitor::default()));
            let as_dyn: Rc<RefCell<dyn DesktopDisplayInfoMonitor>> = underlying.clone();
            let monitor =
                DelegatingDesktopDisplayInfoMonitor::new(Rc::downgrade(&as_dyn), queue.clone());
            Self {
                queue,
                underlying,
                monitor,
                notified: Rc::new(Cell::new(0)),
                subscription: None,
            }
        }

        fn add_callback(&mut self) {
            let notified = self.notified.clone();
            self.subscription = Some(self.monitor.add_callback(Rc::new(move || {
                notified.set(notified.get() + 1);
            })));
        }

        fn latest_num_displays(&self) -> Option<usize> {
            self.monitor
                .with_latest_display_info(|info| info.map(|i| i.num_displays()))
        }
    }

    #[test]
    fn separate_started_state() {
        let f = Fixture::new();
        f.underlying.borrow_mut().started = true;
        f.underlying.borrow_mut().add_fake_display();
        assert!(!f.monitor.is_started());
        assert_eq!(f.latest_num_displays(), None);
    }

    #[test]
    fn start_when_underlying_is_not_started() {
        let mut f = Fixture::new();
        assert!(!f.underlying.borrow().is_started());
        f.monitor.start();
        assert!(f.monitor.is_started());
        assert_eq!(f.latest_num_displays(), None);
        assert!(f.underlying.borrow().is_started());
        assert!(!f.underlying.borrow().callbacks.is_empty());
        assert_eq!(f.notified.get(), 0);
    }

    #[test]
    fn start_when_underlying_is_started_with_no_info_callback_not_notified() {
        let mut f = Fixture::new();
        f.underlying.borrow_mut().started = true;
        f.add_callback();
        f.monitor.start();
        f.queue.run_until_idle();
        assert!(f.monitor.is_started());
        assert_eq!(f.latest_num_displays(), None);
        assert!(f.underlying.borrow().is_started());
        assert!(!f.underlying.borrow().callbacks.is_empty());
        assert_eq!(f.notified.get(), 0);
    }

    #[test]
    fn start_when_underlying_is_started_with_info_callback_notified_on_next_task() {
        let mut f = Fixture::new();
        f.underlying.borrow_mut().started = true;
        f.underlying.borrow_mut().add_fake_display();
        f.add_callback();
        assert!(f.underlying.borrow().is_started());
        f.monitor.start();
        assert_eq!(f.notified.get(), 0);
        f.queue.run_until_idle();
        assert_eq!(f.notified.get(), 1);
        assert!(f.monitor.is_started());
        assert!(f.latest_num_displays().is_some());
        assert!(f.underlying.borrow().is_started());
        assert!(!f.underlying.borrow().callbacks.is_empty());
    }

    #[test]
    fn underlying_update() {
        let mut f = Fixture::new();
        f.underlying.borrow_mut().started = true;
        f.underlying.borrow_mut().add_fake_display();
        f.add_callback();
        f.monitor.start();
        f.queue.run_until_idle();
        assert_eq!(f.notified.get(), 1);
        assert_eq!(f.latest_num_displays(), Some(1));
        f.underlying.borrow_mut().add_fake_display();
        f.underlying.borrow().notify_change();
        assert_eq!(f.notified.get(), 2);
        assert_eq!(f.latest_num_displays(), Some(2));
    }
}
