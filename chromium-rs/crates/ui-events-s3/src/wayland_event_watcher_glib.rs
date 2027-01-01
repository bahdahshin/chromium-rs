// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/platform/wayland/wayland_event_watcher_glib.h` and `.cc`: watches
//! the Wayland file descriptor with a GLib event source.
//!
//! GLib is a third-party library that is in no crate. The trait
//! [`GlibMainContext`] has the calls that this file makes. The GLib main loop
//! calls the three `watch_source_*` methods in the order prepare, check,
//! dispatch. See <https://bit.ly/3tCjobF> for the steps.

use std::rc::Rc;
use std::sync::Arc;

use chromium_base::task::TaskQueue;

use super::wayland_event_watcher::{
    FdReadiness, FdWatch, SharedWaylandDisplay, ThreadFdWatch, ThreadedWaylandEventWatcher,
    WaylandDisplay, WaylandEventWatcher,
};

/// `G_PRIORITY_DEFAULT_IDLE` of `glib/gmain.h`.
pub const G_PRIORITY_DEFAULT_IDLE: i32 = 200;

/// The priority of the fd watch. It is the one that the GLib message pump uses
/// for fd watching, so that the GTK sources can process their events.
const PRIORITY_FD_WATCH: i32 = G_PRIORITY_DEFAULT_IDLE - 10;

/// `G_IO_IN`, the `GIOCondition` value that equals `POLLIN`.
pub const G_IO_IN: u16 = 0x001;
/// `G_IO_ERR`, which equals `POLLERR`.
pub const G_IO_ERR: u16 = 0x008;
/// `G_IO_HUP`, which equals `POLLHUP`.
pub const G_IO_HUP: u16 = 0x010;

/// An opaque handle to a GLib source.
pub type SourceId = u64;

/// The GLib calls of the watch: creating, attaching and destroying a source
/// that polls a file descriptor.
pub trait GlibMainContext {
    /// Creates a source that polls `fd` for `events` and attaches it to the
    /// current main context at `priority`. The source can recurse. The binding
    /// calls the `watch_source_*` methods of the watcher, with the revents of
    /// the poll.
    fn attach_poll_source(&mut self, fd: i32, events: u16, priority: i32) -> SourceId;

    /// Destroys the source, and releases the last reference to it.
    fn destroy_source(&mut self, source: SourceId);
}

/// The fd watch of the GLib event source. The C++ `started_`, `wayland_source_`
/// and `wayland_poll_` are `source`: it is set while watching.
pub struct GlibWatch<L: GlibMainContext> {
    main_context: L,
    source: Option<SourceId>,
}

impl<L: GlibMainContext> FdWatch for GlibWatch<L> {
    /// `WaylandEventWatcherGlib::StartWatchingFD()`.
    fn start_watching_fd(&mut self, fd: i32) -> bool {
        if self.source.is_some() {
            return true;
        }
        let events = G_IO_IN | G_IO_ERR | G_IO_HUP;
        self.source = Some(
            self.main_context
                .attach_poll_source(fd, events, PRIORITY_FD_WATCH),
        );
        true
    }

    /// `WaylandEventWatcherGlib::StopWatchingFD()`.
    fn stop_watching_fd(&mut self) {
        if let Some(source) = self.source.take() {
            self.main_context.destroy_source(source);
        }
    }
}

/// `WaylandEventWatcherGlib`: a watcher that uses the GLib event source.
pub type WaylandEventWatcherGlib<L> = WaylandEventWatcher<GlibWatch<L>>;

impl<L: GlibMainContext> WaylandEventWatcher<GlibWatch<L>> {
    /// `WaylandEventWatcherGlib(wl_display*, wl_event_queue*, bool)`.
    pub fn new_glib(
        display: Rc<dyn WaylandDisplay>,
        use_threaded_polling: bool,
        main_context: L,
    ) -> Self {
        WaylandEventWatcher::new(
            display,
            use_threaded_polling,
            GlibWatch {
                main_context,
                source: None,
            },
        )
    }

    /// `HandlePrepare()`. Returns true if the events must be dispatched first.
    pub fn handle_prepare(&mut self) -> bool {
        self.wl_display_prepare_to_read()
    }

    /// `HandleCheck()`. Reads the events if the fd is readable, and cancels the
    /// read otherwise.
    pub fn handle_check(&mut self, is_io_in: bool) {
        if is_io_in {
            self.wl_display_read_events();
        } else {
            self.wl_display_cancel_read();
        }
    }

    /// `HandleDispatch()`.
    pub fn handle_dispatch(&mut self) {
        self.wl_display_dispatch_pending_queue();
    }

    /// `WatchSourcePrepare()`. The timeout is infinite. Returns true if the
    /// source is ready, which is the case when there are events to dispatch.
    pub fn watch_source_prepare(&mut self) -> bool {
        !self.handle_prepare()
    }

    /// `WatchSourceCheck()`. Returns true if there are poll events (`revents`).
    pub fn watch_source_check(&mut self, revents: u16) -> bool {
        self.handle_check(revents & G_IO_IN != 0);
        revents != 0
    }

    /// `WatchSourceFinalize()`. GLib frees the source without calling the
    /// destructors, so the source is already gone when this runs. The watch
    /// forgets its handle, without destroying the source again.
    pub fn watch_source_finalize(&mut self) {
        self.watch_mut().source = None;
    }

    /// `WatchSourceDispatch()`. Always returns true, which keeps the source.
    pub fn watch_source_dispatch(&mut self) -> bool {
        self.handle_dispatch();
        true
    }
}

/// `WaylandEventWatcher::CreateWaylandEventWatcher()` of the GLib build. It
/// makes the watcher of the UI thread only. [`create_wayland_event_watcher_for_mode`]
/// is the entry point for both modes.
pub fn create_wayland_event_watcher<L: GlibMainContext>(
    display: Rc<dyn WaylandDisplay>,
    use_threaded_polling: bool,
    main_context: L,
) -> WaylandEventWatcherGlib<L> {
    WaylandEventWatcher::new_glib(display, use_threaded_polling, main_context)
}

/// The watcher that [`create_wayland_event_watcher_for_mode`] makes. C++ has one
/// class for both modes, selected by `use_threaded_polling_`. Here the threaded
/// mode is a second type, because its display and watch are shared with the
/// watch thread.
pub enum AnyWaylandEventWatcher<L: GlibMainContext> {
    /// `use_threaded_polling` is false: the fd is watched on the UI thread.
    SingleThread(WaylandEventWatcherGlib<L>),
    /// `use_threaded_polling` is true: the fd is polled on a thread of its own.
    Threaded(ThreadedWaylandEventWatcher<ThreadFdWatch>),
}

impl<L: GlibMainContext> AnyWaylandEventWatcher<L> {
    /// Whether the fd is polled on a thread of its own.
    pub fn is_threaded(&self) -> bool {
        matches!(self, Self::Threaded(_))
    }

    /// `SetShutdownCb()`.
    pub fn set_shutdown_cb(&mut self, shutdown_cb: Box<dyn FnOnce()>) {
        match self {
            Self::SingleThread(watcher) => watcher.set_shutdown_cb(shutdown_cb),
            Self::Threaded(watcher) => watcher.set_shutdown_cb(shutdown_cb),
        }
    }

    /// `StartProcessingEvents()`.
    pub fn start_processing_events(&mut self) {
        match self {
            Self::SingleThread(watcher) => watcher.start_processing_events(),
            Self::Threaded(watcher) => watcher.start_processing_events(),
        }
    }

    /// `StopProcessingEvents()`.
    pub fn stop_processing_events(&mut self) {
        match self {
            Self::SingleThread(watcher) => watcher.stop_processing_events(),
            Self::Threaded(watcher) => watcher.stop_processing_events(),
        }
    }

    /// Whether the fd is watched.
    pub fn is_watching(&self) -> bool {
        match self {
            Self::SingleThread(watcher) => watcher.is_watching(),
            Self::Threaded(watcher) => watcher.is_watching(),
        }
    }

    /// `Flush()`.
    pub fn flush(&self) {
        match self {
            Self::SingleThread(watcher) => watcher.flush(),
            Self::Threaded(watcher) => watcher.flush(),
        }
    }

    /// `RoundTripQueue()`.
    pub fn round_trip_queue(&mut self) {
        match self {
            Self::SingleThread(watcher) => watcher.round_trip_queue(),
            Self::Threaded(watcher) => watcher.round_trip_queue(),
        }
    }

    /// `WlDisplayPrepareToRead()`.
    pub fn wl_display_prepare_to_read(&mut self) -> bool {
        match self {
            Self::SingleThread(watcher) => watcher.wl_display_prepare_to_read(),
            Self::Threaded(watcher) => watcher.wl_display_prepare_to_read(),
        }
    }

    /// `WlDisplayReadEvents()`.
    pub fn wl_display_read_events(&mut self) {
        match self {
            Self::SingleThread(watcher) => watcher.wl_display_read_events(),
            Self::Threaded(watcher) => watcher.wl_display_read_events(),
        }
    }

    /// `WlDisplayCancelRead()`.
    pub fn wl_display_cancel_read(&mut self) {
        match self {
            Self::SingleThread(watcher) => watcher.wl_display_cancel_read(),
            Self::Threaded(watcher) => watcher.wl_display_cancel_read(),
        }
    }

    /// `WlDisplayDispatchPendingQueue()`. In the threaded mode it runs on the UI
    /// thread, which the watch thread waits for.
    pub fn wl_display_dispatch_pending_queue(&mut self) {
        match self {
            Self::SingleThread(watcher) => watcher.wl_display_dispatch_pending_queue(),
            Self::Threaded(watcher) => watcher.wl_display_dispatch_pending_queue(),
        }
    }
}

/// `WaylandEventWatcher::CreateWaylandEventWatcher(display, event_queue,
/// use_threaded_polling)`: one entry for both modes.
///
/// With `use_threaded_polling` the watcher is a [`ThreadedWaylandEventWatcher`]:
/// its UI tasks run on `ui_queue`, and its watch thread polls the fd with
/// `readiness`. `main_context` is not used in that mode, because no GLib source
/// is attached. Without it, `readiness` is not used and the watcher is a
/// [`WaylandEventWatcherGlib`] on `main_context`.
pub fn create_wayland_event_watcher_for_mode<L: GlibMainContext>(
    display: SharedWaylandDisplay,
    use_threaded_polling: bool,
    ui_queue: &TaskQueue,
    main_context: L,
    readiness: Arc<dyn FdReadiness>,
) -> AnyWaylandEventWatcher<L> {
    if use_threaded_polling {
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display, ui_queue, ThreadFdWatch);
        watcher.set_fd_readiness(readiness);
        AnyWaylandEventWatcher::Threaded(watcher)
    } else {
        let display: Rc<dyn WaylandDisplay> = Rc::new(display);
        AnyWaylandEventWatcher::SingleThread(create_wayland_event_watcher(
            display,
            false,
            main_context,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wayland_event_watcher::{PollEvents, ProtocolError};
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct FakeContext {
        attached: RefCell<Vec<(i32, u16, i32)>>,
        destroyed: Cell<u32>,
    }

    impl GlibMainContext for Rc<FakeContext> {
        fn attach_poll_source(&mut self, fd: i32, events: u16, priority: i32) -> SourceId {
            self.attached.borrow_mut().push((fd, events, priority));
            7
        }
        fn destroy_source(&mut self, source: SourceId) {
            assert_eq!(source, 7);
            self.destroyed.set(self.destroyed.get() + 1);
        }
    }

    #[derive(Default)]
    struct FakeDisplay {
        reads: Cell<u32>,
        cancels: Cell<u32>,
    }

    impl WaylandDisplay for FakeDisplay {
        fn fd(&self) -> i32 {
            5
        }
        fn prepare_read_queue(&self) -> i32 {
            0
        }
        fn read_events(&self) {
            self.reads.set(self.reads.get() + 1);
        }
        fn cancel_read(&self) {
            self.cancels.set(self.cancels.get() + 1);
        }
        fn dispatch_queue_pending(&self) -> i32 {
            0
        }
        fn flush(&self) {}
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

    #[test]
    fn priority_is_the_fd_watch_priority() {
        assert_eq!(PRIORITY_FD_WATCH, 190);
        assert_eq!(G_IO_IN | G_IO_ERR | G_IO_HUP, 0x019);
    }

    #[test]
    fn watching_attaches_and_destroys_one_source() {
        let context = Rc::new(FakeContext::default());
        let display = Rc::new(FakeDisplay::default());
        let mut watcher = create_wayland_event_watcher(display, false, context.clone());
        watcher.start_processing_events();
        watcher.start_processing_events();
        assert!(watcher.is_watching());
        assert_eq!(*context.attached.borrow(), vec![(5, 0x019, 190)]);

        watcher.stop_processing_events();
        assert_eq!(context.destroyed.get(), 1);
        assert!(!watcher.is_watching());
    }

    #[test]
    fn finalize_forgets_the_source_without_destroying_it() {
        let context = Rc::new(FakeContext::default());
        let display = Rc::new(FakeDisplay::default());
        let mut watcher = create_wayland_event_watcher(display, false, context.clone());
        watcher.start_processing_events();
        watcher.watch_source_finalize();
        assert_eq!(context.destroyed.get(), 0);
        assert!(!watcher.watch_source_check(0));
        watcher.stop_processing_events();
        assert_eq!(context.destroyed.get(), 0);
    }

    #[test]
    fn check_reads_only_when_readable() {
        let context = Rc::new(FakeContext::default());
        let display = Rc::new(FakeDisplay::default());
        let mut watcher = create_wayland_event_watcher(display.clone(), false, context);
        // The read was prepared, so the source polls instead of dispatching.
        assert!(!watcher.watch_source_prepare());
        assert!(watcher.watch_source_check(G_IO_IN));
        assert_eq!(display.reads.get(), 1);
        assert!(watcher.watch_source_dispatch());

        // Nothing readable: the prepared read is cancelled.
        assert!(!watcher.watch_source_prepare());
        assert!(!watcher.watch_source_check(0));
        assert_eq!(display.cancels.get(), 1);
        assert_eq!(display.reads.get(), 1);
    }

    /// A display that both threads can use.
    struct SyncDisplay;

    impl WaylandDisplay for SyncDisplay {
        fn fd(&self) -> i32 {
            42
        }
        fn prepare_read_queue(&self) -> i32 {
            0
        }
        fn read_events(&self) {}
        fn cancel_read(&self) {}
        fn dispatch_queue_pending(&self) -> i32 {
            0
        }
        fn flush(&self) {}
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

    /// Polls like `poll(2)` with nothing to report: waits the timeout.
    struct IdleReadiness;

    impl FdReadiness for IdleReadiness {
        fn poll_events(&self, fd: i32, timeout: std::time::Duration) -> PollEvents {
            assert_eq!(fd, 42);
            std::thread::sleep(timeout);
            PollEvents::default()
        }
    }

    /// The threaded mode never attaches a GLib source.
    struct NoContext;

    impl GlibMainContext for NoContext {
        fn attach_poll_source(&mut self, _fd: i32, _events: u16, _priority: i32) -> SourceId {
            panic!("threaded polling attaches no GLib source");
        }
        fn destroy_source(&mut self, _source: SourceId) {
            panic!("threaded polling attaches no GLib source");
        }
    }

    #[test]
    fn factory_selects_the_mode() {
        let ui = TaskQueue::default();
        let readiness: Arc<dyn FdReadiness> = Arc::new(IdleReadiness);
        let display: SharedWaylandDisplay = Arc::new(SyncDisplay);

        let single = create_wayland_event_watcher_for_mode(
            display.clone(),
            false,
            &ui,
            NoContext,
            readiness.clone(),
        );
        assert!(!single.is_threaded());
        assert!(matches!(single, AnyWaylandEventWatcher::SingleThread(_)));

        let threaded =
            create_wayland_event_watcher_for_mode(display, true, &ui, NoContext, readiness);
        assert!(threaded.is_threaded());
        assert!(!threaded.is_watching());
    }

    #[test]
    fn factory_single_thread_watches_on_the_ui_thread() {
        let ui = TaskQueue::default();
        let context = Rc::new(FakeContext::default());
        let display: SharedWaylandDisplay = Arc::new(SyncDisplay);
        let mut watcher = create_wayland_event_watcher_for_mode(
            display,
            false,
            &ui,
            context.clone(),
            Arc::new(IdleReadiness),
        );
        watcher.start_processing_events();
        assert!(watcher.is_watching());
        assert_eq!(*context.attached.borrow(), vec![(42, 0x019, 190)]);
        watcher.stop_processing_events();
        assert!(!watcher.is_watching());
        assert_eq!(context.destroyed.get(), 1);
    }

    #[test]
    fn factory_threaded_watches_on_the_watch_thread() {
        let ui = TaskQueue::default();
        let display: SharedWaylandDisplay = Arc::new(SyncDisplay);
        let mut watcher = create_wayland_event_watcher_for_mode(
            display,
            true,
            &ui,
            NoContext,
            Arc::new(IdleReadiness),
        );
        watcher.start_processing_events();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !watcher.is_watching() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(watcher.is_watching());
        // Dropping the watcher stops the watch and joins the watch thread.
        drop(watcher);
    }
}
