// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/thumbnail/cc/thumbnail_capture_tracker.{h,cc}`.
//!
//! The tracker follows a thumbnail while it is captured and written to disk.
//! It lives in an `Rc`, because the C++ weak pointer is a weak reference to the
//! tracker: [`ThumbnailCaptureTracker::get_weak_ptr`] gives a `Weak` that stops
//! working when the last `Rc` is dropped. The callbacks that are posted in C++
//! are posted to the [`TaskQueue`] given to [`ThumbnailCaptureTracker::new`].
//! Everything runs on the thread of that queue. The C++ sequence checks are not
//! ported.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;

/// The callback that runs when the tracker is deleted.
type OnDeleted = Box<dyn FnOnce(&ThumbnailCaptureTracker)>;

/// A callback that runs with whether the JPEG was written.
type OnJpegFinished = Box<dyn FnOnce(bool)>;

/// Tracks the status of a thumbnail as it is captured and written to disk.
pub struct ThumbnailCaptureTracker {
    queue: TaskQueue,
    /// Run when the tracker is dropped, with the tracker. `None` after it ran.
    on_deleted: RefCell<Option<OnDeleted>>,
    on_jpeg_finished_callbacks: RefCell<Vec<OnJpegFinished>>,
    wrote_jpeg: Cell<bool>,
    capture_failed: Cell<bool>,
    jpeg_failed: Cell<bool>,
}

impl ThumbnailCaptureTracker {
    /// `on_deleted` is run when the tracker is finished, that is, when the last
    /// `Rc` to it is dropped.
    pub fn new(
        queue: TaskQueue,
        on_deleted: impl FnOnce(&ThumbnailCaptureTracker) + 'static,
    ) -> Rc<Self> {
        Rc::new(Self {
            queue,
            on_deleted: RefCell::new(Some(Box::new(on_deleted))),
            on_jpeg_finished_callbacks: RefCell::new(Vec::new()),
            wrote_jpeg: Cell::new(false),
            capture_failed: Cell::new(false),
            jpeg_failed: Cell::new(false),
        })
    }

    /// Sets a callback to be run once a JPEG is available. The callback is run
    /// with `true` if the JPEG was written, and with `false` if the capture or the
    /// JPEG creation failed. If that is already known, the callback is posted.
    pub fn add_on_jpeg_finished_callback(&self, on_jpeg_finished: impl FnOnce(bool) + 'static) {
        if self.wrote_jpeg.get() {
            self.queue.post(move || on_jpeg_finished(true));
        } else if self.jpeg_failed.get() || self.capture_failed.get() {
            self.queue.post(move || on_jpeg_finished(false));
        } else {
            self.on_jpeg_finished_callbacks
                .borrow_mut()
                .push(Box::new(on_jpeg_finished));
        }
    }

    /// Marks this thumbnail as having written its JPEG to disk.
    pub fn set_wrote_jpeg(&self) {
        self.wrote_jpeg.set(true);
        self.run_on_jpeg_finished_callbacks(true);
    }

    /// Marks this thumbnail as having failed during capture.
    pub fn mark_capture_failed(&self) {
        self.capture_failed.set(true);
        self.run_on_jpeg_finished_callbacks(false);
    }

    /// Marks this thumbnail as having failed during JPEG creation.
    pub fn mark_jpeg_failed(&self) {
        self.jpeg_failed.set(true);
        self.run_on_jpeg_finished_callbacks(false);
    }

    /// Returns a weak reference to the tracker.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    fn run_on_jpeg_finished_callbacks(&self, success: bool) {
        // The callbacks are taken out first, so that a callback can add another
        // callback without a borrow conflict.
        let callbacks = std::mem::take(&mut *self.on_jpeg_finished_callbacks.borrow_mut());
        for callback in callbacks {
            callback(success);
        }
    }
}

impl Drop for ThumbnailCaptureTracker {
    fn drop(&mut self) {
        // Callbacks may be left if the capture was interrupted. They run with
        // `true` only if the JPEG was written.
        let success = self.wrote_jpeg.get();
        self.run_on_jpeg_finished_callbacks(success);
        let on_deleted = self.on_deleted.borrow_mut().take();
        if let Some(on_deleted) = on_deleted {
            on_deleted(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output_setter(output: &Rc<Cell<bool>>) -> impl FnOnce(bool) + 'static {
        let output = Rc::clone(output);
        move |input| output.set(input)
    }

    #[test]
    fn run_on_deletion() {
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        let tracker = ThumbnailCaptureTracker::new(TaskQueue::default(), move |_| {
            flag.set(true);
        });
        assert!(!called.get());
        tracker.set_wrote_jpeg();
        drop(tracker);
        assert!(called.get());
    }

    #[test]
    fn run_on_wrote_jpeg() {
        let queue = TaskQueue::default();
        let tracker = ThumbnailCaptureTracker::new(queue.clone(), |_| {});
        let output = Rc::new(Cell::new(false));
        tracker.add_on_jpeg_finished_callback(output_setter(&output));
        assert!(!output.get());
        tracker.set_wrote_jpeg();
        assert!(output.get());

        // Posted, because the JPEG was already written.
        output.set(false);
        tracker.add_on_jpeg_finished_callback(output_setter(&output));
        queue.run_until_idle();
        assert!(output.get());
    }

    #[test]
    fn run_on_mark_capture_failed() {
        let queue = TaskQueue::default();
        let tracker = ThumbnailCaptureTracker::new(queue.clone(), |_| {});
        let output = Rc::new(Cell::new(true));
        tracker.add_on_jpeg_finished_callback(output_setter(&output));
        assert!(output.get());
        tracker.mark_capture_failed();
        assert!(!output.get());

        // Posted, because the capture already failed.
        output.set(true);
        tracker.add_on_jpeg_finished_callback(output_setter(&output));
        queue.run_until_idle();
        assert!(!output.get());
    }

    #[test]
    fn run_on_mark_jpeg_failed() {
        let queue = TaskQueue::default();
        let tracker = ThumbnailCaptureTracker::new(queue.clone(), |_| {});
        let output = Rc::new(Cell::new(true));
        tracker.add_on_jpeg_finished_callback(output_setter(&output));
        assert!(output.get());
        tracker.mark_jpeg_failed();
        assert!(!output.get());

        // Posted, because the JPEG creation already failed.
        output.set(true);
        tracker.add_on_jpeg_finished_callback(output_setter(&output));
        queue.run_until_idle();
        assert!(!output.get());
    }

    #[test]
    fn callbacks_left_at_deletion_get_false_without_a_jpeg() {
        let output = Rc::new(Cell::new(true));
        let tracker = ThumbnailCaptureTracker::new(TaskQueue::default(), |_| {});
        tracker.add_on_jpeg_finished_callback(output_setter(&output));
        drop(tracker);
        assert!(!output.get());
    }

    #[test]
    fn weak_pointer_stops_working_with_the_tracker() {
        let tracker = ThumbnailCaptureTracker::new(TaskQueue::default(), |_| {});
        let weak = tracker.get_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(tracker);
        assert!(weak.upgrade().is_none());
    }
}
