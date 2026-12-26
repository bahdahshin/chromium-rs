// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/pipewire_mouse_cursor_monitor.{h,cc}`.
//!
//! `PipewireMouseCursorCapturer` is ported in `remoting-host-s8`, which is not
//! ported yet, so the part of it that this monitor calls is the trait
//! [`PipewireMouseCursorCapturer`], which the caller supplies. The cursor type
//! `webrtc::MouseCursor` is a type parameter, as in `remoting-base-s2`.
//!
//! The C++ `base::SequencedTaskRunner::GetCurrentDefault()` is the
//! [`TaskQueue`] that the constructor takes.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;
use remoting_base_s2::protocol::mouse_cursor_monitor::{MouseCursorCallback, MouseCursorMonitor};

/// The subscription of an observer, `PipewireMouseCursorCapturer::Observer::Subscription`.
/// The observer stays registered until the subscription is dropped.
pub trait ObserverSubscription {}

/// `PipewireMouseCursorCapturer`: the part of the capturer that the monitor uses.
pub trait PipewireMouseCursorCapturer<Cursor: ?Sized> {
    /// `AddObserver`. The capturer keeps only a weak reference to `observer`.
    fn add_observer(
        &self,
        observer: Weak<dyn PipewireMouseCursorCapturerObserver<Cursor>>,
    ) -> Box<dyn ObserverSubscription>;

    /// `GetLatestCursor`.
    fn get_latest_cursor(&self) -> Option<Box<Cursor>>;

    /// `GetLatestFractionalCursorPosition`.
    fn get_latest_fractional_cursor_position(&self) -> Option<FractionalCoordinate>;
}

/// `PipewireMouseCursorCapturer::Observer`.
pub trait PipewireMouseCursorCapturerObserver<Cursor: ?Sized> {
    /// Called when the cursor shape has changed.
    fn on_cursor_shape_changed(&self, capturer: &dyn PipewireMouseCursorCapturer<Cursor>);

    /// Called when the cursor position has changed.
    fn on_cursor_position_changed(&self, capturer: &dyn PipewireMouseCursorCapturer<Cursor>);
}

/// The observer part of the monitor. It is shared, so that the capturer can
/// hold it weakly, as the C++ capturer holds the monitor pointer.
struct Observer<Cursor: ?Sized + 'static> {
    // `raw_ptr<Callback> callback_` in C++. The monitor owns the callback.
    callback: RefCell<Option<Box<dyn MouseCursorCallback<Cursor>>>>,
    capturer: Weak<dyn PipewireMouseCursorCapturer<Cursor>>,
}

impl<Cursor: ?Sized + 'static> Observer<Cursor> {
    /// `ReportInitialCursorInfo`.
    fn report_initial_cursor_info(&self) {
        let Some(capturer) = self.capturer.upgrade() else {
            return;
        };
        self.on_cursor_shape_changed(&*capturer);
        self.on_cursor_position_changed(&*capturer);
    }
}

impl<Cursor: ?Sized + 'static> PipewireMouseCursorCapturerObserver<Cursor> for Observer<Cursor> {
    fn on_cursor_shape_changed(&self, capturer: &dyn PipewireMouseCursorCapturer<Cursor>) {
        // The callback is taken out while it runs, so that the borrow of the
        // state does not last while client code runs.
        let Some(mut callback) = self.callback.borrow_mut().take() else {
            return;
        };
        if let Some(cursor) = capturer.get_latest_cursor() {
            callback.on_mouse_cursor(cursor);
        }
        *self.callback.borrow_mut() = Some(callback);
    }

    fn on_cursor_position_changed(&self, capturer: &dyn PipewireMouseCursorCapturer<Cursor>) {
        let Some(mut callback) = self.callback.borrow_mut().take() else {
            return;
        };
        if let Some(position) = capturer.get_latest_fractional_cursor_position() {
            callback.on_mouse_cursor_fractional_position(&position);
        }
        *self.callback.borrow_mut() = Some(callback);
    }
}

/// `PipewireMouseCursorMonitor`: reports the cursor of a Pipewire capturer.
pub struct PipewireMouseCursorMonitor<Cursor: ?Sized + 'static> {
    observer: Rc<Observer<Cursor>>,
    // Declared before `capturer`, so that the observer is removed from the
    // capturer when the monitor is dropped, as the C++ `subscription_` is.
    subscription: Option<Box<dyn ObserverSubscription>>,
    queue: TaskQueue,
}

impl<Cursor: ?Sized + 'static> PipewireMouseCursorMonitor<Cursor> {
    /// `PipewireMouseCursorMonitor::PipewireMouseCursorMonitor`. `queue` runs
    /// the initial report, in place of the C++ current sequence.
    pub fn new(capturer: Weak<dyn PipewireMouseCursorCapturer<Cursor>>, queue: TaskQueue) -> Self {
        Self {
            observer: Rc::new(Observer {
                callback: RefCell::new(None),
                capturer,
            }),
            subscription: None,
            queue,
        }
    }
}

impl<Cursor: ?Sized + 'static> MouseCursorMonitor for PipewireMouseCursorMonitor<Cursor> {
    type Cursor = Cursor;

    /// `PipewireMouseCursorMonitor::Init`.
    fn init(&mut self, callback: Box<dyn MouseCursorCallback<Cursor>>) {
        let Some(capturer) = self.observer.capturer.upgrade() else {
            return;
        };
        *self.observer.callback.borrow_mut() = Some(callback);
        let shared: Rc<dyn PipewireMouseCursorCapturerObserver<Cursor>> = self.observer.clone();
        self.subscription = Some(capturer.add_observer(Rc::downgrade(&shared)));
        let weak = Rc::downgrade(&self.observer);
        self.queue.post(move || {
            if let Some(observer) = weak.upgrade() {
                observer.report_initial_cursor_info();
            }
        });
    }

    /// `PipewireMouseCursorMonitor::SetPreferredCaptureInterval`. Does nothing,
    /// since the callback runs when the cursor changes.
    fn set_preferred_capture_interval(&mut self, _interval: TimeDelta) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Subscription;
    impl ObserverSubscription for Subscription {}

    /// A capturer with a fixed cursor and position, which keeps its observers.
    #[derive(Default)]
    struct FakeCapturer {
        cursor: Option<String>,
        position: Option<FractionalCoordinate>,
        observers: RefCell<Vec<Weak<dyn PipewireMouseCursorCapturerObserver<String>>>>,
    }

    impl PipewireMouseCursorCapturer<String> for FakeCapturer {
        fn add_observer(
            &self,
            observer: Weak<dyn PipewireMouseCursorCapturerObserver<String>>,
        ) -> Box<dyn ObserverSubscription> {
            self.observers.borrow_mut().push(observer);
            Box::new(Subscription)
        }

        fn get_latest_cursor(&self) -> Option<Box<String>> {
            self.cursor.clone().map(Box::new)
        }

        fn get_latest_fractional_cursor_position(&self) -> Option<FractionalCoordinate> {
            self.position.clone()
        }
    }

    /// Records the calls of the callback.
    #[derive(Default)]
    struct Recorder {
        calls: Rc<RefCell<Vec<String>>>,
    }

    impl MouseCursorCallback<String> for Recorder {
        fn on_mouse_cursor(&mut self, cursor: Box<String>) {
            self.calls.borrow_mut().push(format!("cursor {cursor}"));
        }

        fn on_mouse_cursor_fractional_position(&mut self, position: &FractionalCoordinate) {
            self.calls
                .borrow_mut()
                .push(format!("position {:?} {:?}", position.x, position.y));
        }
    }

    fn position(x: f32, y: f32) -> FractionalCoordinate {
        FractionalCoordinate {
            x: Some(x),
            y: Some(y),
            ..FractionalCoordinate::default()
        }
    }

    #[test]
    fn init_reports_shape_then_position_after_the_queue_runs() {
        let capturer: Rc<dyn PipewireMouseCursorCapturer<String>> = Rc::new(FakeCapturer {
            cursor: Some("arrow".to_string()),
            position: Some(position(0.5, 0.25)),
            ..FakeCapturer::default()
        });
        let queue = TaskQueue::default();
        let mut monitor = PipewireMouseCursorMonitor::new(Rc::downgrade(&capturer), queue.clone());
        let recorder = Recorder::default();
        let calls = recorder.calls.clone();
        monitor.init(Box::new(recorder));
        assert!(calls.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(
            *calls.borrow(),
            vec!["cursor arrow", "position Some(0.5) Some(0.25)"]
        );
    }

    #[test]
    fn init_does_nothing_without_a_capturer() {
        let capturer: Rc<dyn PipewireMouseCursorCapturer<String>> =
            Rc::new(FakeCapturer::default());
        let queue = TaskQueue::default();
        let mut monitor = PipewireMouseCursorMonitor::new(Rc::downgrade(&capturer), queue.clone());
        drop(capturer);
        let recorder = Recorder::default();
        let calls = recorder.calls.clone();
        monitor.init(Box::new(recorder));
        queue.run_until_idle();
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn cursor_change_is_forwarded_to_the_callback() {
        let fake = Rc::new(FakeCapturer {
            cursor: Some("hand".to_string()),
            ..FakeCapturer::default()
        });
        let capturer: Rc<dyn PipewireMouseCursorCapturer<String>> = fake.clone();
        let queue = TaskQueue::default();
        let mut monitor = PipewireMouseCursorMonitor::new(Rc::downgrade(&capturer), queue.clone());
        let recorder = Recorder::default();
        let calls = recorder.calls.clone();
        monitor.init(Box::new(recorder));
        queue.run_until_idle();
        assert_eq!(*calls.borrow(), vec!["cursor hand"]);
        let observers = fake.observers.borrow().clone();
        for observer in observers.iter().filter_map(Weak::upgrade) {
            observer.on_cursor_shape_changed(&*capturer);
        }
        assert_eq!(*calls.borrow(), vec!["cursor hand", "cursor hand"]);
    }
}
