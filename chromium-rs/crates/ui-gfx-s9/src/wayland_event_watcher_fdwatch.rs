// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/platform/wayland/wayland_event_watcher_fdwatch.{h,cc}`: watches
//! the Wayland file descriptor with the file descriptor watch of the UI run
//! loop.
//!
//! The C++ class is a `base::MessagePumpForUI::FdWatcher`, and the run loop calls
//! it back. The run loop is the trait [`UiRunLoopFdWatch`], which has the calls
//! that the class makes. The owner of the watcher calls
//! [`WaylandEventWatcherFdWatch::on_file_can_read_without_blocking`] when the
//! run loop reports that the fd can be read. The watcher does not hold the
//! run loop's callback, so it is not owned by the object that it calls.
//!
//! The C++ `StartWatchingFD` prepares the read before it registers the fd. Here
//! the base watcher registers the fd first, and the class prepares the read
//! right after that. Nothing can run in between, since the run loop is not
//! entered in the call, so the two orders have the same effect.

use std::rc::Rc;

use ui_events_s3::wayland_event_watcher::{FdWatch, WaylandDisplay, WaylandEventWatcher};

/// The file descriptor watch of the UI run loop: `CurrentUIThread` and
/// `MessagePumpForUI::FdWatchController`.
pub trait UiRunLoopFdWatch {
    /// `base::CurrentUIThread::IsSet()`.
    fn current_ui_thread_is_set(&self) -> bool;

    /// `base::CurrentUIThread::Get()->WatchFileDescriptor(fd, true,
    /// WATCH_READ, &controller_, this)`. Returns true on success. Until
    /// [`stop_watching_file_descriptor`](Self::stop_watching_file_descriptor),
    /// the owner calls `on_file_can_read_without_blocking` when `fd` is readable.
    fn watch_file_descriptor_for_read(&mut self, fd: i32) -> bool;

    /// `controller_.StopWatchingFileDescriptor()`. Returns true on success.
    fn stop_watching_file_descriptor(&mut self) -> bool;
}

/// The fd watch of the class: `WaylandEventWatcherFdWatch::StartWatchingFD()` and
/// `StopWatchingFD()`. The C++ `controller_` is the run loop's controller.
pub struct FdWatchController<R: UiRunLoopFdWatch> {
    run_loop: R,
}

impl<R: UiRunLoopFdWatch> FdWatch for FdWatchController<R> {
    /// `StartWatchingFD(fd)`, without the read preparation, which the class
    /// does after the base registers the fd.
    ///
    /// # Panics
    ///
    /// If the current thread is not the UI thread: the C++ `CHECK`.
    fn start_watching_fd(&mut self, fd: i32) -> bool {
        assert!(
            self.run_loop.current_ui_thread_is_set(),
            "the Wayland event watcher must run on the UI thread"
        );
        self.run_loop.watch_file_descriptor_for_read(fd)
    }

    /// `StopWatchingFD()`.
    ///
    /// # Panics
    ///
    /// If the current thread is not the UI thread, or if the controller does not
    /// stop watching: the C++ `CHECK`s.
    fn stop_watching_fd(&mut self) {
        assert!(
            self.run_loop.current_ui_thread_is_set(),
            "the Wayland event watcher must run on the UI thread"
        );
        assert!(
            self.run_loop.stop_watching_file_descriptor(),
            "Unable to stop watching the Wayland display fd."
        );
    }
}

/// `ui::WaylandEventWatcherFdWatch`: a watcher that uses the file descriptor
/// watch of the UI run loop.
pub struct WaylandEventWatcherFdWatch<R: UiRunLoopFdWatch> {
    base: WaylandEventWatcher<FdWatchController<R>>,
}

impl<R: UiRunLoopFdWatch> WaylandEventWatcherFdWatch<R> {
    /// `WaylandEventWatcherFdWatch(wl_display*, wl_event_queue*, bool)`. The
    /// event queue is part of `display`.
    pub fn new(display: Rc<dyn WaylandDisplay>, use_threaded_polling: bool, run_loop: R) -> Self {
        Self {
            base: WaylandEventWatcher::new(
                display,
                use_threaded_polling,
                FdWatchController { run_loop },
            ),
        }
    }

    /// The base watcher, which the caller uses for the other methods of
    /// `WaylandEventWatcher`.
    pub fn base(&self) -> &WaylandEventWatcher<FdWatchController<R>> {
        &self.base
    }

    /// The base watcher, for mutable calls.
    pub fn base_mut(&mut self) -> &mut WaylandEventWatcher<FdWatchController<R>> {
        &mut self.base
    }

    /// `StartProcessingEvents()`. The base registers the fd with the run loop
    /// through `StartWatchingFD`. When that started the watch, the read is
    /// prepared, as `StartWatchingFD` does in C++.
    pub fn start_processing_events(&mut self) {
        let was_watching = self.base.is_watching();
        self.base.start_processing_events();
        if !was_watching && self.base.is_watching() {
            // The result is ignored, as in C++: a failed prepare is
            // handled by the next read.
            let _prepared = self.base.wl_display_prepare_to_read();
        }
    }

    /// `StopProcessingEvents()`.
    pub fn stop_processing_events(&mut self) {
        self.base.stop_processing_events();
    }

    /// `OnFileCanReadWithoutBlocking(fd)`: reads the events, and dispatches
    /// them. If the read cannot be prepared, the queued events are dispatched
    /// once more.
    pub fn on_file_can_read_without_blocking(&mut self, _fd: i32) {
        self.base.wl_display_read_events();
        self.base.wl_display_dispatch_pending_queue();
        // If the prepare failed, dispatch the events once again.
        if !self.base.wl_display_prepare_to_read() {
            self.base.wl_display_dispatch_pending_queue();
        }
    }

    /// `OnFileCanWriteWithoutBlocking(fd)`. The watch never asks for writes.
    ///
    /// # Panics
    ///
    /// Always: the C++ `NOTREACHED()`.
    pub fn on_file_can_write_without_blocking(&mut self, _fd: i32) {
        unreachable!("the Wayland event watcher never watches for writes");
    }
}

impl<R: UiRunLoopFdWatch> Drop for WaylandEventWatcherFdWatch<R> {
    /// `~WaylandEventWatcherFdWatch()`: `StopProcessingEvents()`.
    fn drop(&mut self) {
        self.base.stop_processing_events();
    }
}

/// `WaylandEventWatcher::CreateWaylandEventWatcher()` of the run loop build.
pub fn create_wayland_event_watcher<R: UiRunLoopFdWatch>(
    display: Rc<dyn WaylandDisplay>,
    use_threaded_polling: bool,
    run_loop: R,
) -> WaylandEventWatcherFdWatch<R> {
    WaylandEventWatcherFdWatch::new(display, use_threaded_polling, run_loop)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use ui_events_s3::wayland_event_watcher::ProtocolError;

    use super::*;

    /// The Wayland display, which counts the calls that the watcher makes.
    #[derive(Default)]
    struct FakeDisplay {
        prepare_calls: Cell<u32>,
        read_calls: Cell<u32>,
        flush_calls: Cell<u32>,
    }

    impl WaylandDisplay for FakeDisplay {
        fn fd(&self) -> i32 {
            7
        }
        fn prepare_read_queue(&self) -> i32 {
            self.prepare_calls.set(self.prepare_calls.get() + 1);
            0
        }
        fn read_events(&self) {
            self.read_calls.set(self.read_calls.get() + 1);
        }
        fn cancel_read(&self) {}
        fn dispatch_queue_pending(&self) -> i32 {
            0
        }
        fn flush(&self) {
            self.flush_calls.set(self.flush_calls.get() + 1);
        }
        fn roundtrip_queue(&self) {}
        fn get_error(&self) -> i32 {
            0
        }
        fn get_protocol_error(&self) -> ProtocolError {
            ProtocolError {
                code: 0,
                interface: None,
                object_id: 0,
            }
        }
        fn set_log_handler(&self, _handler: fn(&str)) {}
    }

    /// The UI run loop, which records the fds that it watches.
    struct FakeRunLoop {
        on_ui_thread: bool,
        watched: Rc<RefCell<Vec<i32>>>,
        stops: Rc<Cell<u32>>,
    }

    impl UiRunLoopFdWatch for FakeRunLoop {
        fn current_ui_thread_is_set(&self) -> bool {
            self.on_ui_thread
        }
        fn watch_file_descriptor_for_read(&mut self, fd: i32) -> bool {
            self.watched.borrow_mut().push(fd);
            true
        }
        fn stop_watching_file_descriptor(&mut self) -> bool {
            self.stops.set(self.stops.get() + 1);
            true
        }
    }

    /// The watcher, and the fds and the stops that its run loop records.
    type Watcher = (
        WaylandEventWatcherFdWatch<FakeRunLoop>,
        Rc<RefCell<Vec<i32>>>,
        Rc<Cell<u32>>,
    );

    fn watcher(display: &Rc<FakeDisplay>, on_ui_thread: bool) -> Watcher {
        let watched = Rc::new(RefCell::new(Vec::new()));
        let stops = Rc::new(Cell::new(0));
        let run_loop = FakeRunLoop {
            on_ui_thread,
            watched: Rc::clone(&watched),
            stops: Rc::clone(&stops),
        };
        let display: Rc<dyn WaylandDisplay> = Rc::clone(display) as Rc<dyn WaylandDisplay>;
        (
            create_wayland_event_watcher(display, false, run_loop),
            watched,
            stops,
        )
    }

    #[test]
    fn start_watches_the_fd_and_prepares_the_read() {
        let display = Rc::new(FakeDisplay::default());
        let (mut watcher, watched, _) = watcher(&display, true);
        watcher.start_processing_events();
        assert_eq!(*watched.borrow(), vec![7]);
        assert_eq!(display.prepare_calls.get(), 1);
        assert_eq!(display.flush_calls.get(), 1);
        assert!(watcher.base().is_watching());
    }

    #[test]
    fn start_again_does_not_watch_twice() {
        let display = Rc::new(FakeDisplay::default());
        let (mut watcher, watched, _) = watcher(&display, true);
        watcher.start_processing_events();
        watcher.start_processing_events();
        assert_eq!(*watched.borrow(), vec![7]);
        assert_eq!(display.prepare_calls.get(), 1);
    }

    #[test]
    fn readable_fd_reads_then_prepares_again() {
        let display = Rc::new(FakeDisplay::default());
        let (mut watcher, _, _) = watcher(&display, true);
        watcher.start_processing_events();
        watcher.on_file_can_read_without_blocking(7);
        assert_eq!(display.read_calls.get(), 1);
        // The read prepares the next read, which succeeds, so there is no
        // second dispatch of the queue.
        assert_eq!(display.prepare_calls.get(), 2);
    }

    #[test]
    fn stop_stops_the_run_loop_watch() {
        let display = Rc::new(FakeDisplay::default());
        let (mut watcher, _, stops) = watcher(&display, true);
        watcher.start_processing_events();
        watcher.stop_processing_events();
        assert_eq!(stops.get(), 1);
        assert!(!watcher.base().is_watching());
    }

    #[test]
    #[should_panic(expected = "the Wayland event watcher must run on the UI thread")]
    fn start_off_the_ui_thread_panics() {
        let display = Rc::new(FakeDisplay::default());
        let (mut watcher, _, _) = watcher(&display, false);
        watcher.start_processing_events();
    }

    #[test]
    #[should_panic(expected = "the Wayland event watcher never watches for writes")]
    fn writable_fd_is_not_reached() {
        let display = Rc::new(FakeDisplay::default());
        let (mut watcher, _, _) = watcher(&display, true);
        watcher.on_file_can_write_without_blocking(7);
    }
}
