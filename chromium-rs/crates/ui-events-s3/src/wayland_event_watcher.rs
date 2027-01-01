// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/platform/wayland/wayland_event_watcher.h` and `.cc`: reads the
//! Wayland events of a display in the prepare, read and dispatch steps, and
//! reports fatal Wayland errors.
//!
//! libwayland is a third-party library that is in no crate. It is the trait
//! [`WaylandDisplay`], which has the calls that the watcher makes. The event
//! loop that watches the file descriptor is the trait [`FdWatch`]. The
//! implementation for GLib is in `wayland_event_watcher_glib`.
//!
//! Threaded polling (`use_threaded_polling`) watches the file descriptor on a
//! thread of its own. That thread shares the display with the UI thread, so it
//! needs a display that is `Send + Sync`: the type [`ThreadedWaylandEventWatcher`]
//! takes one. [`WaylandEventWatcher`] keeps the display in an `Rc`, and it
//! panics when it is asked for threaded polling.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle, ThreadId};
use std::time::Duration;

use chromium_base::task::{RemotePoster, TaskQueue};
use components_crash_s1::crash_key::CrashKeyString;

/// `EPIPE` of the generic Linux errno values, as used on x86, Arm and RISC-V.
pub const EPIPE: i32 = 32;
/// `EPROTO` of the generic Linux errno values.
pub const EPROTO: i32 = 71;
/// `ECONNRESET` of the generic Linux errno values.
pub const ECONNRESET: i32 = 104;

/// The environment variable of the desktop, which names the compositor.
/// `base::nix::kXdgCurrentDesktopEnvVar`.
pub const XDG_CURRENT_DESKTOP_ENV_VAR: &str = "XDG_CURRENT_DESKTOP";

/// The protocol error that libwayland reports: `wl_display_get_protocol_error`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    /// The error code.
    pub code: u32,
    /// The name of the interface of the object that failed, if known.
    pub interface: Option<String>,
    /// The id of the object that failed.
    pub object_id: u32,
}

/// The `wl_display` of libwayland, with the event queue of the watcher.
pub trait WaylandDisplay {
    /// `wl_display_get_fd()`.
    fn fd(&self) -> i32;

    /// `wl_display_prepare_read_queue()`. Returns 0 on success.
    fn prepare_read_queue(&self) -> i32;

    /// `wl_display_read_events()`.
    fn read_events(&self);

    /// `wl_display_cancel_read()`.
    fn cancel_read(&self);

    /// `wl_display_dispatch_queue_pending()`. Returns a negative value on
    /// failure.
    fn dispatch_queue_pending(&self) -> i32;

    /// `wl_display_flush()`.
    fn flush(&self);

    /// `wl_display_roundtrip_queue()`.
    fn roundtrip_queue(&self);

    /// `wl_display_get_error()`: the error of the display, or 0.
    fn get_error(&self) -> i32;

    /// `wl_display_get_protocol_error()`.
    fn get_protocol_error(&self) -> ProtocolError;

    /// `wl_log_set_handler_client()`. The handler gets each message of
    /// libwayland, formatted.
    fn set_log_handler(&self, handler: fn(&str));
}

/// Starts and stops watching the file descriptor of the display. The
/// `WaylandEventWatcher::StartWatchingFD` and `StopWatchingFD` of C++.
pub trait FdWatch {
    /// Starts watching `fd`. Returns true on success.
    fn start_watching_fd(&mut self, fd: i32) -> bool;

    /// Stops watching the fd that was passed to `start_watching_fd`.
    fn stop_watching_fd(&mut self);
}

/// The events that a poll reported for the fd: the `revents` of the GLib poll,
/// which the GLib check reads with `G_IO_IN`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PollEvents {
    /// `G_IO_IN`: the fd is readable.
    pub input: bool,
    /// `G_IO_ERR` or `G_IO_HUP`.
    pub error_or_hangup: bool,
}

impl PollEvents {
    /// Whether the poll reported any event. The GLib source dispatches then.
    pub fn any(self) -> bool {
        self.input || self.error_or_hangup
    }
}

/// Waits until the fd of the display has events, for at most `timeout`. This is
/// the `poll(2)` that the GLib source of the C++ watch does on the thread of the
/// watch. The caller supplies it, because no std call polls a fd.
pub trait FdReadiness: Send + Sync {
    /// Polls `fd` for input, error and hang-up, waiting at most `timeout`.
    fn poll_events(&self, fd: i32, timeout: Duration) -> PollEvents;
}

/// The error log that libwayland writes, kept until the display fails.
static ERROR_LOG: Mutex<Option<String>> = Mutex::new(None);

static WAYLAND_ERROR: CrashKeyString<256> = CrashKeyString::new("wayland_error");
static WAYLAND_COMPOSITOR: CrashKeyString<32> = CrashKeyString::new("wayland_compositor");

/// Removes the object ids (`#` or `@` followed by digits), so that errors group
/// together in crash reports. Also removes new lines, tabs and carriage
/// returns. The steps are the same as the C++ `RE2::GlobalReplace` steps.
fn format_error_message(message: &mut String) {
    message.retain(|c| c != '\n');
    message.retain(|c| c != '\r');
    message.retain(|c| c != '\t');

    let mut kept = String::with_capacity(message.len());
    let mut chars = message.chars().peekable();
    while let Some(c) = chars.next() {
        if (c == '@' || c == '#') && chars.peek().is_some_and(char::is_ascii_digit) {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            continue;
        }
        kept.push(c);
    }
    *message = kept;
}

/// Receives a message of libwayland. The message is stored, formatted, for
/// the error that follows it. The C++ also logs the message, which is left out.
pub fn wayland_log(message: &str) {
    let mut formatted = message.to_owned();
    format_error_message(&mut formatted);

    let mut log = ERROR_LOG.lock().unwrap_or_else(PoisonError::into_inner);
    match log.as_mut() {
        Some(existing) => {
            existing.push('\n');
            existing.push_str(&formatted);
        }
        None => *log = Some(formatted),
    }
}

/// Takes the stored error log of libwayland, if there is one.
fn take_error_log() -> Option<String> {
    ERROR_LOG
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

/// Records the error and the compositor name into crash keys.
fn record_crash_keys(error_string: &str) {
    WAYLAND_ERROR.set(error_string.as_bytes());

    let compositor = match std::env::var_os(XDG_CURRENT_DESKTOP_ENV_VAR) {
        Some(value) => value.into_encoded_bytes(),
        None => b"Unknown".to_vec(),
    };
    WAYLAND_COMPOSITOR.set(&compositor);
}

/// The text of `strerror(err)`. The text of `io::Error` from an OS error is the
/// C library text, followed by the error number, which is removed.
fn strerror(err: i32) -> String {
    let text = io::Error::from_raw_os_error(err).to_string();
    match text.rfind(" (os error ") {
        Some(index) => text[..index].to_owned(),
        None => text,
    }
}

/// `WaylandEventWatcher::GetWaylandProtocolError()`: a formatted error for the
/// error `err` of `display`.
pub fn get_wayland_protocol_error(err: i32, display: &dyn WaylandDisplay) -> String {
    let mut error_string = if err == EPROTO {
        let error = display.get_protocol_error();
        match error.interface {
            Some(interface) => format!(
                "Fatal Wayland protocol error {} on interface {} (object {}). Shutting down..",
                error.code, interface, error.object_id
            ),
            None => format!(
                "Fatal Wayland protocol error {}. Shutting down..",
                error.code
            ),
        }
    } else {
        format!("Fatal Wayland communication error: {}.", strerror(err))
    };
    format_error_message(&mut error_string);
    error_string
}

/// `ui::WaylandEventWatcher`. Holds the display, the state of the prepare and
/// read steps, and the callback that shuts the browser down.
pub struct WaylandEventWatcher<W: FdWatch> {
    /// The display is owned by the Wayland connection.
    display: Rc<dyn WaylandDisplay>,
    watch: W,
    watching: bool,
    prepared: bool,
    shutdown_cb: Option<Box<dyn FnOnce()>>,
    use_threaded_polling: bool,
}

impl<W: FdWatch> WaylandEventWatcher<W> {
    /// `WaylandEventWatcher(wl_display*, wl_event_queue*, bool)`. The event
    /// queue is part of `display`.
    pub fn new(display: Rc<dyn WaylandDisplay>, use_threaded_polling: bool, watch: W) -> Self {
        Self {
            display,
            watch,
            watching: false,
            prepared: false,
            shutdown_cb: None,
            use_threaded_polling,
        }
    }

    /// `SetShutdownCb()`. Can only be set once.
    ///
    /// # Panics
    ///
    /// If a callback was set before.
    pub fn set_shutdown_cb(&mut self, shutdown_cb: Box<dyn FnOnce()>) {
        assert!(self.shutdown_cb.is_none(), "the shutdown callback is set");
        self.shutdown_cb = Some(shutdown_cb);
    }

    /// `StartProcessingEvents()`: starts watching the file descriptor of the
    /// display.
    ///
    /// # Panics
    ///
    /// If threaded polling is on. The display is an `Rc`, which cannot be used
    /// from the watch thread: use [`ThreadedWaylandEventWatcher`]. Also if the fd
    /// cannot be watched.
    pub fn start_processing_events(&mut self) {
        if self.watching {
            return;
        }
        assert!(
            !self.use_threaded_polling,
            "threaded polling needs a Send display: use ThreadedWaylandEventWatcher::new_threaded"
        );
        self.start_processing_events_internal();
    }

    /// `StartProcessingEventsInternal()`.
    fn start_processing_events_internal(&mut self) {
        // Set the log handler right before watching, so that libwayland sends
        // formatted error messages.
        self.display.set_log_handler(wayland_log);

        self.watching = self.watch.start_watching_fd(self.display.fd());
        assert!(
            self.watching,
            "Unable to start watching the wl_display's file descriptor."
        );
    }

    /// `StopProcessingEvents()`: stops watching the file descriptor.
    ///
    /// # Panics
    ///
    /// If threaded polling is on, which is not ported.
    pub fn stop_processing_events(&mut self) {
        if !self.watching {
            return;
        }
        assert!(
            !self.use_threaded_polling,
            "threaded polling needs a Send display: use ThreadedWaylandEventWatcher::new_threaded"
        );
        self.stop_processing_events_internal();
    }

    /// `StopProcessingEventsInternal()`: cancels a read, then stops watching.
    fn stop_processing_events_internal(&mut self) {
        if self.prepared {
            self.wl_display_cancel_read();
        }
        self.watch.stop_watching_fd();
        self.watching = false;
    }

    /// `Flush()`: `wl_display_flush`.
    pub fn flush(&self) {
        self.display.flush();
    }

    /// `RoundTripQueue()`: `wl_display_roundtrip_queue`. Cancels a read first,
    /// because the round trip reads events too.
    pub fn round_trip_queue(&mut self) {
        if !self.use_threaded_polling {
            self.wl_display_cancel_read();
        }
        self.display.roundtrip_queue();
    }

    /// `WlDisplayPrepareToRead()`. Returns false if there are events to
    /// dispatch first.
    pub fn wl_display_prepare_to_read(&mut self) -> bool {
        if self.prepared {
            return true;
        }
        // Nothing to read. The caller must dispatch the events.
        if self.display.prepare_read_queue() != 0 {
            return false;
        }
        self.prepared = true;
        // Automatic flush.
        self.flush();
        true
    }

    /// `WlDisplayReadEvents()`. Only after `wl_display_prepare_to_read`.
    pub fn wl_display_read_events(&mut self) {
        if !self.prepared {
            return;
        }
        self.prepared = false;
        self.display.read_events();
    }

    /// `WlDisplayCancelRead()`.
    pub fn wl_display_cancel_read(&mut self) {
        if !self.prepared {
            return;
        }
        self.prepared = false;
        self.display.cancel_read();
    }

    /// `WlDisplayDispatchPendingQueue()`: dispatches the events that were read,
    /// then checks the display for errors.
    ///
    /// # Panics
    ///
    /// If threaded polling is on, which is not ported.
    pub fn wl_display_dispatch_pending_queue(&mut self) {
        assert!(
            !self.use_threaded_polling,
            "threaded polling needs a Send display: use ThreadedWaylandEventWatcher::new_threaded"
        );
        self.wl_display_dispatch_pending_queue_internal();
    }

    /// `WlDisplayDispatchPendingQueueInternal()`.
    fn wl_display_dispatch_pending_queue_internal(&mut self) {
        // A failed dispatch sets errno. Check the display, because the error is
        // not recoverable.
        if self.display.dispatch_queue_pending() < 0 {
            self.wl_display_check_for_errors();
        }
    }

    /// `WlDisplayCheckForErrors()`. On an error: stores the error, runs the
    /// shutdown callback, and stops watching. Other errors than a lost
    /// compositor make a crash.
    ///
    /// # Panics
    ///
    /// If the error is not EPIPE or ECONNRESET, and a shutdown callback is set.
    fn wl_display_check_for_errors(&mut self) {
        let err = self.display.get_error();
        if err == 0 {
            return;
        }
        // libwayland normally stores its own log. Without it, the protocol
        // error of the display is used.
        let error_string = match take_error_log() {
            Some(log) => log,
            None => get_wayland_protocol_error(err, self.display.as_ref()),
        };

        // The compositor name and the error go into the crash keys.
        record_crash_keys(&error_string);

        // The callback is null in tests.
        if let Some(shutdown_cb) = self.shutdown_cb.take() {
            // If the compositor died, the browser shuts down gracefully. In all
            // other cases the process must crash, to make a crash report.
            assert!(err == EPIPE || err == ECONNRESET, "Wayland protocol error.");
            shutdown_cb();
        }
        self.stop_processing_events();
    }

    /// The watch, for the event source binding that needs its state.
    pub fn watch_mut(&mut self) -> &mut W {
        &mut self.watch
    }

    /// Whether the watcher watches the file descriptor.
    pub fn is_watching(&self) -> bool {
        self.watching
    }
}

impl<W: FdWatch> Drop for WaylandEventWatcher<W> {
    /// `~WaylandEventWatcher()`: `CHECK(!watching_)` is not written. The Rust
    /// drop stops a watch that is still running, on the calling thread, so
    /// `watching` is false after it. The threaded watcher has its own `Drop`.
    fn drop(&mut self) {
        if self.watching {
            self.stop_processing_events_internal();
        }
    }
}

/// The display of the threaded watcher, used from the UI thread and from the
/// watch thread.
pub type SharedWaylandDisplay = Arc<dyn WaylandDisplay + Send + Sync>;

/// How long the watch thread waits for a task before it looks at `closing`.
const WATCH_THREAD_POLL: Duration = Duration::from_millis(10);

thread_local! {
    /// The shutdown callbacks of the threaded watchers of this UI thread, by
    /// watcher key. The callbacks are not `Send`, so they stay on this thread.
    static UI_SHUTDOWN_CBS: RefCell<HashMap<u64, Box<dyn FnOnce()>>> =
        RefCell::new(HashMap::new());
}

/// The key of the next threaded watcher.
static NEXT_WATCHER_KEY: AtomicU64 = AtomicU64::new(1);

/// The state that the UI thread and the watch thread both change.
struct WatchState<W> {
    /// The watch of the file descriptor. Only the watch thread calls it.
    watch: W,
    /// The fd is watched.
    watching: bool,
    /// A read was prepared and is not yet read or cancelled.
    prepared: bool,
    /// Posts tasks to the watch thread: `watching_thread_task_runner_`.
    watch_poster: Option<RemotePoster>,
    /// The thread that watches the fd. C++ asks `BelongsToCurrentThread()`.
    watch_thread: Option<ThreadId>,
}

/// What the threaded watcher shares between the threads.
struct Shared<W> {
    display: SharedWaylandDisplay,
    /// The key of the watcher, which finds its shutdown callback on the UI
    /// thread.
    key: u64,
    state: Mutex<WatchState<W>>,
    /// Posts tasks to the UI thread: `ui_thread_task_runner_`.
    ui_poster: RemotePoster,
    /// Set when the watcher is dropped. A watch thread that waits for the UI
    /// thread then gives up, so that the thread can end.
    closing: AtomicBool,
    /// How the watch thread polls the fd. Set before the thread starts.
    readiness: Mutex<Option<Arc<dyn FdReadiness>>>,
}

impl<W: FdWatch> Shared<W> {
    fn lock(&self) -> MutexGuard<'_, WatchState<W>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// An event that the watch thread waits for, `base::WaitableEvent`.
#[derive(Default)]
struct Signal {
    signaled: Mutex<bool>,
    changed: Condvar,
}

impl Signal {
    fn signal(&self) {
        *self.signaled.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.changed.notify_all();
    }

    /// Waits until the event is signaled. Returns early when `closing` is set.
    fn wait(&self, closing: &AtomicBool) {
        let mut signaled = self.signaled.lock().unwrap_or_else(PoisonError::into_inner);
        while !*signaled {
            if closing.load(Ordering::Acquire) {
                return;
            }
            signaled = self
                .changed
                .wait_timeout(signaled, WATCH_THREAD_POLL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// The body of the watch thread: `WaylandEventWatcherThread`. The start
/// callback runs first, as `Init()` does. Then the thread polls the fd while it
/// watches, as the GLib watch source does on the C++ thread, and runs its tasks
/// until the watcher is dropped.
fn watch_thread_main<W: FdWatch + Send + 'static>(
    shared: Arc<Shared<W>>,
    readiness: Arc<dyn FdReadiness>,
) {
    let queue = TaskQueue::default();
    {
        let mut state = shared.lock();
        state.watch_poster = Some(queue.remote_poster());
        state.watch_thread = Some(thread::current().id());
    }
    // If the watcher was dropped before this ran, the drop posted no stop,
    // because nothing was watching then. So the fd must not be started now.
    if shared.closing.load(Ordering::Acquire) {
        return;
    }
    // `StartProcessingEventsThread()`.
    start_processing_events_internal(&shared);
    while !shared.closing.load(Ordering::Acquire) {
        if shared.lock().watching {
            poll_fd_once(&shared, readiness.as_ref());
            queue.run_until_remote_task(Duration::ZERO);
        } else {
            queue.run_until_remote_task(WATCH_THREAD_POLL);
        }
    }
    // `Stop()` of the thread runs the tasks that are left, such as a stop.
    queue.run_until_idle();
}

/// One pass of the GLib watch source, run on the watch thread:
/// `WatchSourcePrepare()`, the poll of the fd, `WatchSourceCheck()` and, when
/// the poll reported events, `WatchSourceDispatch()`.
fn poll_fd_once<W: FdWatch + Send + 'static>(shared: &Arc<Shared<W>>, readiness: &dyn FdReadiness) {
    if !threaded_prepare_to_read(shared) {
        // The queue has events to dispatch first. The source is ready without a
        // poll, so there is no check.
        dispatch_pending_queue(shared);
        return;
    }
    let events = readiness.poll_events(shared.display.fd(), WATCH_THREAD_POLL);
    // `WatchSourceCheck()`: the events are read only with `G_IO_IN`. Otherwise
    // the prepared read is cancelled, also for an error or a hang-up alone.
    if events.input {
        threaded_read_events(shared);
    } else {
        threaded_cancel_read(shared);
    }
    // `WatchSourceDispatch()` runs when the check reported any event.
    if events.any() {
        dispatch_pending_queue(shared);
    }
}

/// `WlDisplayPrepareToRead()` of the threaded watcher. Returns false if there
/// are events to dispatch first.
fn threaded_prepare_to_read<W: FdWatch>(shared: &Shared<W>) -> bool {
    let mut state = shared.lock();
    if state.prepared {
        return true;
    }
    if shared.display.prepare_read_queue() != 0 {
        return false;
    }
    state.prepared = true;
    // Automatic flush.
    shared.display.flush();
    true
}

/// `WlDisplayReadEvents()` of the threaded watcher. Only after a prepare.
fn threaded_read_events<W: FdWatch>(shared: &Shared<W>) {
    let mut state = shared.lock();
    if !state.prepared {
        return;
    }
    state.prepared = false;
    shared.display.read_events();
}

/// `WlDisplayCancelRead()` of the threaded watcher.
fn threaded_cancel_read<W: FdWatch>(shared: &Shared<W>) {
    let mut state = shared.lock();
    if !state.prepared {
        return;
    }
    state.prepared = false;
    shared.display.cancel_read();
}

/// `WaylandEventWatcher::StartProcessingEventsInternal()`, on the watch thread.
fn start_processing_events_internal<W: FdWatch>(shared: &Shared<W>) {
    // Set the log handler right before watching, so that Wayland sends formatted
    // error messages.
    shared.display.set_log_handler(wayland_log);
    let fd = shared.display.fd();
    let mut state = shared.lock();
    state.watching = state.watch.start_watching_fd(fd);
    assert!(
        state.watching,
        "Unable to start watching the wl_display's file descriptor."
    );
}

/// `WaylandEventWatcher::StopProcessingEventsInternal()`, on the watch thread.
fn stop_processing_events_internal<W: FdWatch>(shared: &Shared<W>) {
    let mut state = shared.lock();
    // Cancel the read before stopping to watch.
    if state.prepared {
        state.prepared = false;
        shared.display.cancel_read();
    }
    state.watch.stop_watching_fd();
    state.watching = false;
}

/// `WaylandEventWatcher::StopProcessingEvents()` from the UI thread: posts the
/// stop to the watch thread, when it watches.
fn post_stop_processing_events<W: FdWatch + Send + 'static>(shared: &Arc<Shared<W>>) {
    let (watching, poster) = {
        let state = shared.lock();
        (state.watching, state.watch_poster.clone())
    };
    if !watching {
        return;
    }
    if let Some(poster) = poster {
        let shared = Arc::clone(shared);
        poster.post(move || stop_processing_events_internal(&shared));
    }
}

/// `WaylandEventWatcher::WlDisplayDispatchPendingQueueInternal()`, on the UI
/// thread. Signals the event first, as the C++ does, because the dispatch may
/// run a nested loop.
fn dispatch_pending_queue_internal<W: FdWatch + Send + 'static>(
    shared: &Arc<Shared<W>>,
    signal: Option<&Signal>,
) {
    if let Some(signal) = signal {
        signal.signal();
    }
    if shared.display.dispatch_queue_pending() < 0 {
        check_for_errors(shared);
    }
}

/// `WaylandEventWatcher::WlDisplayCheckForErrors()`, on the UI thread. It runs
/// the shutdown callback of the watcher and stops it, when the display failed.
fn check_for_errors<W: FdWatch + Send + 'static>(shared: &Arc<Shared<W>>) {
    let err = shared.display.get_error();
    if err == 0 {
        return;
    }
    let error_string = match take_error_log() {
        Some(log) => log,
        None => get_wayland_protocol_error(err, shared.display.as_ref()),
    };
    record_crash_keys(&error_string);

    let shutdown_cb = UI_SHUTDOWN_CBS.with(|cbs| cbs.borrow_mut().remove(&shared.key));
    if let Some(shutdown_cb) = shutdown_cb {
        assert!(err == EPIPE || err == ECONNRESET, "Wayland protocol error.");
        shutdown_cb();
    }
    post_stop_processing_events(shared);
}

/// Runs `task` on the watch thread of `shared`, if the watch thread has started.
fn post_to_watch_thread<W: FdWatch + Send + 'static>(
    shared: &Arc<Shared<W>>,
    task: impl FnOnce(&Arc<Shared<W>>) + Send + 'static,
) -> bool {
    let poster = shared.lock().watch_poster.clone();
    let Some(poster) = poster else {
        return false;
    };
    let shared = Arc::clone(shared);
    poster.post(move || task(&shared))
}

/// `WaylandEventWatcher::WlDisplayDispatchPendingQueue()`. On the watch thread,
/// the dispatch runs on the UI thread, and the watch thread waits for the UI
/// thread to start it. Elsewhere it runs at once.
fn dispatch_pending_queue<W: FdWatch + Send + 'static>(shared: &Arc<Shared<W>>) {
    let on_watch_thread = shared.lock().watch_thread == Some(thread::current().id());
    if !on_watch_thread {
        dispatch_pending_queue_internal(shared, None);
        return;
    }
    let signal = Arc::new(Signal::default());
    let task_signal = Arc::clone(&signal);
    let posted = shared.ui_poster.post({
        let shared = Arc::clone(shared);
        move || dispatch_pending_queue_internal(&shared, Some(&task_signal))
    });
    if posted {
        signal.wait(&shared.closing);
    }
}

/// `ui::WaylandEventWatcher` with threaded polling. The file descriptor is
/// watched on a thread of its own, named `wayland-fd`, which has its own task
/// queue. The prepare, read and cancel steps run on that thread. The dispatch
/// runs on the UI thread, which the watch thread waits for.
///
/// The display must be `Send + Sync`, because both threads use it. The methods
/// that the watch thread calls take `&self`, and the struct is `Sync`, so the
/// watch thread can use a shared reference.
///
/// The threads share the display and the watch state. The C++ watcher is one
/// object that the two threads use, and its shutdown callback is set on the UI
/// thread.
pub struct ThreadedWaylandEventWatcher<W: FdWatch + Send + 'static> {
    shared: Arc<Shared<W>>,
    /// The watch thread. It starts on the first call of `start_processing_events`.
    thread: Option<JoinHandle<()>>,
}

impl<W: FdWatch + Send + 'static> ThreadedWaylandEventWatcher<W> {
    /// `WaylandEventWatcher(wl_display*, wl_event_queue*, true)`. The UI tasks
    /// run on `ui_queue`, the queue of the thread that creates the watcher.
    /// Creating a watcher on a thread that does not run `ui_queue` is not
    /// supported.
    pub fn new_threaded(display: SharedWaylandDisplay, ui_queue: &TaskQueue, watch: W) -> Self {
        Self {
            shared: Arc::new(Shared {
                display,
                key: NEXT_WATCHER_KEY.fetch_add(1, Ordering::Relaxed),
                state: Mutex::new(WatchState {
                    watch,
                    watching: false,
                    prepared: false,
                    watch_poster: None,
                    watch_thread: None,
                }),
                ui_poster: ui_queue.remote_poster(),
                closing: AtomicBool::new(false),
                readiness: Mutex::new(None),
            }),
            thread: None,
        }
    }

    /// Sets how the watch thread polls the fd, which the C++ GLib source does
    /// with `poll(2)` on the thread. It must be set before the first
    /// `start_processing_events`.
    ///
    /// # Panics
    ///
    /// If the watch thread has started.
    pub fn set_fd_readiness(&mut self, readiness: Arc<dyn FdReadiness>) {
        assert!(self.thread.is_none(), "the watch thread has started");
        *self
            .shared
            .readiness
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(readiness);
    }

    /// `SetShutdownCb()`. Can only be set once, on the UI thread.
    ///
    /// # Panics
    ///
    /// If a callback was set before.
    pub fn set_shutdown_cb(&mut self, shutdown_cb: Box<dyn FnOnce()>) {
        let key = self.shared.key;
        let already_set = UI_SHUTDOWN_CBS.with(|cbs| cbs.borrow().contains_key(&key));
        assert!(!already_set, "the shutdown callback is set");
        UI_SHUTDOWN_CBS.with(|cbs| cbs.borrow_mut().insert(key, shutdown_cb));
    }

    /// `StartProcessingEvents()`. The first call starts the watch thread, which
    /// starts watching the fd. Later calls post the start to that thread.
    ///
    /// # Panics
    ///
    /// If [`set_fd_readiness`](Self::set_fd_readiness) was not called before the
    /// first start. If the watch thread cannot be created (`LOG(FATAL)` in C++).
    /// Also if the fd cannot be watched.
    pub fn start_processing_events(&mut self) {
        if self.is_watching() {
            return;
        }
        if self.thread.is_none() {
            let readiness = self
                .shared
                .readiness
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let Some(readiness) = readiness else {
                panic!("threaded polling needs FdReadiness: call set_fd_readiness first");
            };
            // `WaylandEventWatcherThread()` sets the log handler on this thread,
            // in the C++ `wl_log_set_handler_client(wayland_log);`.
            self.shared.display.set_log_handler(wayland_log);
            let shared = Arc::clone(&self.shared);
            let handle = thread::Builder::new()
                .name("wayland-fd".to_owned())
                .spawn(move || watch_thread_main(shared, readiness));
            match handle {
                Ok(handle) => self.thread = Some(handle),
                Err(_) => panic!("Failed to create input thread"),
            }
        } else {
            let shared = Arc::clone(&self.shared);
            post_to_watch_thread(&shared, |shared| start_processing_events_internal(shared));
        }
    }

    /// `StopProcessingEvents()`. Posts the stop to the watch thread.
    pub fn stop_processing_events(&mut self) {
        post_stop_processing_events(&self.shared);
    }

    /// Whether the fd is watched.
    pub fn is_watching(&self) -> bool {
        self.shared.lock().watching
    }

    /// `Flush()`: `wl_display_flush`.
    pub fn flush(&self) {
        self.shared.display.flush();
    }

    /// `RoundTripQueue()`. Unlike the single-thread watcher, it does not cancel
    /// a read first: the read runs on the watch thread, and libwayland allows
    /// several preparations from several threads.
    pub fn round_trip_queue(&self) {
        self.shared.display.roundtrip_queue();
    }

    /// `WlDisplayPrepareToRead()`. Returns false if there are events to
    /// dispatch first. Called on the watch thread.
    pub fn wl_display_prepare_to_read(&self) -> bool {
        threaded_prepare_to_read(&self.shared)
    }

    /// `WlDisplayReadEvents()`. Only after `wl_display_prepare_to_read`.
    pub fn wl_display_read_events(&self) {
        threaded_read_events(&self.shared);
    }

    /// `WlDisplayCancelRead()`.
    pub fn wl_display_cancel_read(&self) {
        threaded_cancel_read(&self.shared);
    }

    /// `WlDisplayDispatchPendingQueue()`. Called on the watch thread, the
    /// dispatch runs on the UI thread, and this call returns once the UI thread
    /// has started it. The UI thread must run its queue.
    pub fn wl_display_dispatch_pending_queue(&self) {
        dispatch_pending_queue(&self.shared);
    }

    /// Runs `task` on the watch thread. Returns false if the watch thread has
    /// not started.
    pub fn post_to_watch_thread(
        &self,
        task: impl FnOnce(&WatchSide<'_, W>) + Send + 'static,
    ) -> bool {
        post_to_watch_thread(&self.shared, move |shared| task(&WatchSide(shared)))
    }
}

/// The watch of [`ThreadedWaylandEventWatcher`]. The watch thread polls the fd
/// with [`FdReadiness`], so no GLib source is attached: this watch only accepts
/// the fd.
#[derive(Debug, Default, Clone, Copy)]
pub struct ThreadFdWatch;

impl FdWatch for ThreadFdWatch {
    /// Accepts `fd`. No source is attached.
    fn start_watching_fd(&mut self, _fd: i32) -> bool {
        true
    }

    /// Nothing to stop: no source was attached.
    fn stop_watching_fd(&mut self) {}
}

/// A shared display is a display: the watcher of the UI thread keeps its
/// display in an `Rc`, so the `Arc` of the threaded watcher can be used there.
impl<T: WaylandDisplay + ?Sized> WaylandDisplay for Arc<T> {
    fn fd(&self) -> i32 {
        (**self).fd()
    }

    fn prepare_read_queue(&self) -> i32 {
        (**self).prepare_read_queue()
    }

    fn read_events(&self) {
        (**self).read_events();
    }

    fn cancel_read(&self) {
        (**self).cancel_read();
    }

    fn dispatch_queue_pending(&self) -> i32 {
        (**self).dispatch_queue_pending()
    }

    fn flush(&self) {
        (**self).flush();
    }

    fn roundtrip_queue(&self) {
        (**self).roundtrip_queue();
    }

    fn get_error(&self) -> i32 {
        (**self).get_error()
    }

    fn get_protocol_error(&self) -> ProtocolError {
        (**self).get_protocol_error()
    }

    fn set_log_handler(&self, handler: fn(&str)) {
        (**self).set_log_handler(handler);
    }
}

/// The view of the watch thread of a threaded watcher, as passed to a task that
/// runs on that thread.
pub struct WatchSide<'a, W: FdWatch + Send + 'static>(&'a Arc<Shared<W>>);

impl<W: FdWatch + Send + 'static> WatchSide<'_, W> {
    /// `WlDisplayDispatchPendingQueue()`, from the watch thread.
    pub fn wl_display_dispatch_pending_queue(&self) {
        dispatch_pending_queue(self.0);
    }
}

impl<W: FdWatch + Send + 'static> Drop for ThreadedWaylandEventWatcher<W> {
    /// `~WaylandEventWatcher()` of the derived class: stops watching, then ends
    /// the watch thread, which runs the stop first.
    fn drop(&mut self) {
        let removed = UI_SHUTDOWN_CBS.with(|cbs| cbs.borrow_mut().remove(&self.shared.key));
        drop(removed);
        post_stop_processing_events(&self.shared);
        self.shared.closing.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic on the watch thread has already been reported.
            let _ = thread.join();
        }
        // The watch thread may have started the watch after the stop above saw
        // nothing to stop. The thread is joined now, so this thread is the only
        // one that uses the watch, and it stops the watch itself.
        let watching = self.shared.lock().watching;
        if watching {
            stop_processing_events_internal(&self.shared);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::atomic::AtomicI32;
    use std::sync::mpsc;

    /// A display that both threads use. It records each call with its thread.
    #[derive(Default)]
    struct SharedDisplay {
        calls: Mutex<Vec<(&'static str, ThreadId)>>,
        prepare_result: AtomicI32,
        error: AtomicI32,
        dispatch_result: AtomicI32,
    }

    impl SharedDisplay {
        fn record(&self, name: &'static str) {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((name, thread::current().id()));
        }

        fn names(&self) -> Vec<&'static str> {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .map(|(name, _)| *name)
                .collect()
        }

        fn thread_of(&self, name: &str) -> Option<ThreadId> {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .find(|(call, _)| *call == name)
                .map(|(_, thread)| *thread)
        }
    }

    impl WaylandDisplay for SharedDisplay {
        fn fd(&self) -> i32 {
            42
        }
        fn prepare_read_queue(&self) -> i32 {
            self.record("prepare");
            self.prepare_result.load(Ordering::SeqCst)
        }
        fn read_events(&self) {
            self.record("read");
        }
        fn cancel_read(&self) {
            self.record("cancel");
        }
        fn dispatch_queue_pending(&self) -> i32 {
            self.record("dispatch");
            self.dispatch_result.load(Ordering::SeqCst)
        }
        fn flush(&self) {
            self.record("flush");
        }
        fn roundtrip_queue(&self) {
            self.record("roundtrip");
        }
        fn get_error(&self) -> i32 {
            self.error.load(Ordering::SeqCst)
        }
        fn get_protocol_error(&self) -> ProtocolError {
            ProtocolError {
                code: 0,
                interface: None,
                object_id: 0,
            }
        }
        fn set_log_handler(&self, _handler: fn(&str)) {
            self.record("log");
        }
    }

    /// A watch that records the thread of each call.
    #[derive(Clone, Default)]
    struct SharedWatch {
        started: Arc<Mutex<Vec<(i32, ThreadId)>>>,
        stopped: Arc<Mutex<Vec<ThreadId>>>,
    }

    impl FdWatch for SharedWatch {
        fn start_watching_fd(&mut self, fd: i32) -> bool {
            let mut started = self.started.lock().unwrap_or_else(PoisonError::into_inner);
            started.push((fd, thread::current().id()));
            true
        }
        fn stop_watching_fd(&mut self) {
            let mut stopped = self.stopped.lock().unwrap_or_else(PoisonError::into_inner);
            stopped.push(thread::current().id());
        }
    }

    /// A poll of the fd that reports the events that `report` set, once. Each
    /// other poll waits the timeout and reports nothing, as `poll(2)` does.
    struct FakeReadiness {
        next: Mutex<Option<PollEvents>>,
    }

    impl FakeReadiness {
        fn idle() -> Arc<Self> {
            Arc::new(Self {
                next: Mutex::new(None),
            })
        }

        fn report(&self, events: PollEvents) {
            *self.next.lock().unwrap_or_else(PoisonError::into_inner) = Some(events);
        }
    }

    impl FdReadiness for FakeReadiness {
        fn poll_events(&self, fd: i32, timeout: Duration) -> PollEvents {
            assert_eq!(fd, 42);
            let next = self
                .next
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            if let Some(events) = next {
                return events;
            }
            thread::sleep(timeout);
            PollEvents::default()
        }
    }

    const INPUT: PollEvents = PollEvents {
        input: true,
        error_or_hangup: false,
    };

    /// Waits up to five seconds for `condition`.
    fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !condition() {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(1));
        }
        true
    }

    #[test]
    fn threaded_start_and_stop_run_on_the_watch_thread() {
        let display = Arc::new(SharedDisplay::default());
        let watch = SharedWatch::default();
        let ui = TaskQueue::default();
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, watch.clone());
        watcher.set_fd_readiness(FakeReadiness::idle());
        watcher.start_processing_events();
        assert!(wait_until(|| watcher.is_watching()));
        // A start while watching does nothing.
        watcher.start_processing_events();
        let started = watch
            .started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].0, 42);
        assert_ne!(started[0].1, thread::current().id());
        // The UI thread sets the log handler when it creates the thread, and the
        // watch thread sets it again when it starts watching.
        assert_eq!(display.thread_of("log"), Some(thread::current().id()));
        let calls = display.calls.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(calls
            .iter()
            .any(|(name, thread)| *name == "log" && *thread == started[0].1));
        drop(calls);

        watcher.stop_processing_events();
        assert!(wait_until(|| !watcher.is_watching()));
        let stopped = watch
            .stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert_eq!(stopped, vec![started[0].1]);
    }

    #[test]
    fn dropping_a_threaded_watcher_leaves_nothing_watched() {
        // The drop may come before the watch thread has started the watch, or
        // after it. Either way every start is matched by a stop.
        for _ in 0..20 {
            let display = Arc::new(SharedDisplay::default());
            let watch = SharedWatch::default();
            let ui = TaskQueue::default();
            let mut watcher =
                ThreadedWaylandEventWatcher::new_threaded(display, &ui, watch.clone());
            watcher.set_fd_readiness(FakeReadiness::idle());
            watcher.start_processing_events();
            drop(watcher);
            let started = watch
                .started
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len();
            let stopped = watch
                .stopped
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len();
            assert_eq!(started, stopped);
        }
    }

    #[test]
    fn threaded_dispatch_runs_on_the_ui_thread() {
        let display = Arc::new(SharedDisplay::default());
        let ui = TaskQueue::default();
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, SharedWatch::default());
        watcher.set_fd_readiness(FakeReadiness::idle());
        watcher.start_processing_events();
        assert!(wait_until(|| watcher.is_watching()));

        let (done_tx, done_rx) = mpsc::channel();
        assert!(watcher.post_to_watch_thread(move |side| {
            side.wl_display_dispatch_pending_queue();
            let _ = done_tx.send(());
        }));
        // The watch thread waits until the UI thread runs the dispatch.
        assert!(ui.run_until_remote_task(Duration::from_secs(5)));
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the watch thread got the dispatch back");
        assert_eq!(display.thread_of("dispatch"), Some(thread::current().id()));
    }

    #[test]
    fn threaded_compositor_loss_runs_shutdown_on_the_ui_thread() {
        let _guard = ERROR_LOG_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let display = Arc::new(SharedDisplay::default());
        display.error.store(EPIPE, Ordering::SeqCst);
        display.dispatch_result.store(-1, Ordering::SeqCst);
        let ui = TaskQueue::default();
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, SharedWatch::default());
        let shut = Rc::new(Cell::new(false));
        let shut_clone = shut.clone();
        watcher.set_shutdown_cb(Box::new(move || shut_clone.set(true)));
        watcher.set_fd_readiness(FakeReadiness::idle());
        watcher.start_processing_events();
        assert!(wait_until(|| watcher.is_watching()));

        let (done_tx, done_rx) = mpsc::channel();
        assert!(watcher.post_to_watch_thread(move |side| {
            side.wl_display_dispatch_pending_queue();
            let _ = done_tx.send(());
        }));
        assert!(ui.run_until_remote_task(Duration::from_secs(5)));
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the watch thread got the dispatch back");
        assert!(shut.get());
        // The error stops the watch, on the watch thread.
        assert!(wait_until(|| !watcher.is_watching()));
    }

    #[test]
    fn threaded_fd_events_are_read_on_the_watch_thread() {
        let display = Arc::new(SharedDisplay::default());
        let ui = TaskQueue::default();
        let watch = SharedWatch::default();
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, watch.clone());
        let readiness = FakeReadiness::idle();
        watcher.set_fd_readiness(readiness.clone());
        watcher.start_processing_events();
        assert!(wait_until(|| watcher.is_watching()));
        let watch_thread = watch.started.lock().unwrap_or_else(PoisonError::into_inner)[0].1;

        // The poll of the watch thread sees the fd readable: it reads the
        // events there, then posts the dispatch to the UI thread.
        readiness.report(INPUT);
        assert!(wait_until(|| display.names().contains(&"read")));
        assert_eq!(display.thread_of("read"), Some(watch_thread));
        assert!(ui.run_until_remote_task(Duration::from_secs(5)));
        assert_eq!(display.thread_of("dispatch"), Some(thread::current().id()));

        watcher.stop_processing_events();
        assert!(wait_until(|| !watcher.is_watching()));
    }

    #[test]
    fn threaded_error_without_input_cancels_the_read_then_dispatches() {
        // `WatchSourceCheck()` reads only with `G_IO_IN`. A hang-up alone
        // cancels the prepared read, and the dispatch still runs, because the C++
        // check returns the flags and the source dispatches on any flag.
        let display = Arc::new(SharedDisplay::default());
        let ui = TaskQueue::default();
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, SharedWatch::default());
        let readiness = FakeReadiness::idle();
        watcher.set_fd_readiness(readiness.clone());
        watcher.start_processing_events();
        assert!(wait_until(|| watcher.is_watching()));

        readiness.report(PollEvents {
            input: false,
            error_or_hangup: true,
        });
        // A dispatch comes only from a poll that reported events, because the
        // prepare never fails here. So the dispatch on the UI thread shows the
        // report was handled, and no read ran.
        assert!(ui.run_until_remote_task(Duration::from_secs(5)));
        assert_eq!(display.thread_of("dispatch"), Some(thread::current().id()));
        assert!(!display.names().contains(&"read"));

        watcher.stop_processing_events();
        assert!(wait_until(|| !watcher.is_watching()));
    }

    #[test]
    #[should_panic(expected = "threaded polling needs FdReadiness")]
    fn threaded_start_without_fd_readiness_panics() {
        let display = Arc::new(SharedDisplay::default());
        let ui = TaskQueue::default();
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display, &ui, SharedWatch::default());
        watcher.start_processing_events();
    }

    #[test]
    fn threaded_read_steps_follow_the_order_of_the_c_code() {
        let display = Arc::new(SharedDisplay::default());
        let ui = TaskQueue::default();
        let watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, SharedWatch::default());
        assert!(watcher.wl_display_prepare_to_read());
        // A second prepare is already prepared.
        assert!(watcher.wl_display_prepare_to_read());
        watcher.wl_display_read_events();
        // Nothing is prepared now, so a cancel does nothing.
        watcher.wl_display_cancel_read();
        assert_eq!(display.names(), vec!["prepare", "flush", "read"]);
    }

    #[test]
    fn threaded_prepare_failure_is_reported() {
        let display = Arc::new(SharedDisplay::default());
        display.prepare_result.store(1, Ordering::SeqCst);
        let ui = TaskQueue::default();
        let watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, SharedWatch::default());
        assert!(!watcher.wl_display_prepare_to_read());
        assert_eq!(display.names(), vec!["prepare"]);
    }

    #[test]
    fn dispatch_off_the_watch_thread_runs_at_once() {
        let _guard = ERROR_LOG_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let display = Arc::new(SharedDisplay::default());
        display.error.store(ECONNRESET, Ordering::SeqCst);
        display.dispatch_result.store(-1, Ordering::SeqCst);
        let ui = TaskQueue::default();
        let mut watcher =
            ThreadedWaylandEventWatcher::new_threaded(display.clone(), &ui, SharedWatch::default());
        let shut = Rc::new(Cell::new(false));
        let shut_clone = shut.clone();
        watcher.set_shutdown_cb(Box::new(move || shut_clone.set(true)));
        // The watch thread has not started, so this runs here.
        watcher.wl_display_dispatch_pending_queue();
        assert!(shut.get());
        assert_eq!(display.names(), vec!["dispatch"]);
    }

    #[test]
    fn object_ids_and_newlines_are_removed() {
        let mut message = "invalid object #12\nwl_surface@7\tend\r".to_owned();
        format_error_message(&mut message);
        assert_eq!(message, "invalid object wl_surfaceend");
    }

    #[test]
    fn lone_markers_stay() {
        let mut message = "a # b @ c".to_owned();
        format_error_message(&mut message);
        assert_eq!(message, "a # b @ c");
    }

    /// The error log is process-wide, so the tests that use it run one at a
    /// time.
    static ERROR_LOG_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn log_lines_are_joined_by_a_newline() {
        let _guard = ERROR_LOG_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let _ = take_error_log();
        wayland_log("first");
        wayland_log("second #4");
        assert_eq!(take_error_log().as_deref(), Some("first\nsecond "));
        assert_eq!(take_error_log(), None);
    }

    #[test]
    fn protocol_error_text() {
        struct Display(ProtocolError);
        impl WaylandDisplay for Display {
            fn fd(&self) -> i32 {
                0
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
                EPROTO
            }
            fn get_protocol_error(&self) -> ProtocolError {
                self.0.clone()
            }
            fn set_log_handler(&self, _handler: fn(&str)) {}
        }
        let with_interface = Display(ProtocolError {
            code: 2,
            interface: Some("wl_surface".to_owned()),
            object_id: 9,
        });
        assert_eq!(
            get_wayland_protocol_error(EPROTO, &with_interface),
            "Fatal Wayland protocol error 2 on interface wl_surface (object 9). Shutting down.."
        );
        let without = Display(ProtocolError {
            code: 3,
            interface: None,
            object_id: 0,
        });
        assert_eq!(
            get_wayland_protocol_error(EPROTO, &without),
            "Fatal Wayland protocol error 3. Shutting down.."
        );
    }

    #[test]
    fn strerror_text_has_no_error_number() {
        assert!(!strerror(EPIPE).contains("os error"));
        assert!(!strerror(EPIPE).is_empty());
    }

    struct FakeWatch {
        started: Rc<Cell<i32>>,
        stopped: Rc<Cell<u32>>,
    }

    impl FdWatch for FakeWatch {
        fn start_watching_fd(&mut self, fd: i32) -> bool {
            self.started.set(fd);
            true
        }
        fn stop_watching_fd(&mut self) {
            self.stopped.set(self.stopped.get() + 1);
        }
    }

    #[derive(Default)]
    struct FakeDisplay {
        calls: RefCell<Vec<&'static str>>,
        prepare_result: Cell<i32>,
        error: Cell<i32>,
        dispatch_result: Cell<i32>,
    }

    impl WaylandDisplay for FakeDisplay {
        fn fd(&self) -> i32 {
            42
        }
        fn prepare_read_queue(&self) -> i32 {
            self.calls.borrow_mut().push("prepare");
            self.prepare_result.get()
        }
        fn read_events(&self) {
            self.calls.borrow_mut().push("read");
        }
        fn cancel_read(&self) {
            self.calls.borrow_mut().push("cancel");
        }
        fn dispatch_queue_pending(&self) -> i32 {
            self.calls.borrow_mut().push("dispatch");
            self.dispatch_result.get()
        }
        fn flush(&self) {
            self.calls.borrow_mut().push("flush");
        }
        fn roundtrip_queue(&self) {
            self.calls.borrow_mut().push("roundtrip");
        }
        fn get_error(&self) -> i32 {
            self.error.get()
        }
        fn get_protocol_error(&self) -> ProtocolError {
            ProtocolError {
                code: 0,
                interface: None,
                object_id: 0,
            }
        }
        fn set_log_handler(&self, _handler: fn(&str)) {
            self.calls.borrow_mut().push("log");
        }
    }

    #[test]
    fn prepare_read_and_dispatch_steps() {
        let display = Rc::new(FakeDisplay::default());
        let started = Rc::new(Cell::new(0));
        let stopped = Rc::new(Cell::new(0));
        let watch = FakeWatch {
            started: started.clone(),
            stopped: stopped.clone(),
        };
        let mut watcher = WaylandEventWatcher::new(display.clone(), false, watch);
        watcher.start_processing_events();
        assert_eq!(started.get(), 42);
        assert!(watcher.wl_display_prepare_to_read());
        watcher.wl_display_read_events();
        watcher.wl_display_dispatch_pending_queue();
        assert_eq!(
            *display.calls.borrow(),
            vec!["log", "prepare", "flush", "read", "dispatch"]
        );
        watcher.stop_processing_events();
        assert_eq!(stopped.get(), 1);
    }

    #[test]
    fn shutdown_callback_runs_on_compositor_loss() {
        let _guard = ERROR_LOG_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let display = Rc::new(FakeDisplay::default());
        display.error.set(EPIPE);
        let shut = Rc::new(Cell::new(false));
        let shut_clone = shut.clone();
        let watch = FakeWatch {
            started: Rc::new(Cell::new(0)),
            stopped: Rc::new(Cell::new(0)),
        };
        let mut watcher = WaylandEventWatcher::new(display.clone(), false, watch);
        watcher.set_shutdown_cb(Box::new(move || shut_clone.set(true)));
        watcher.start_processing_events();
        display.dispatch_result.set(-1);
        watcher.wl_display_dispatch_pending_queue();
        assert!(shut.get());
        assert!(!watcher.is_watching());
    }

    #[test]
    fn prepare_failure_is_reported() {
        let display = Rc::new(FakeDisplay::default());
        display.prepare_result.set(1);
        let watch = FakeWatch {
            started: Rc::new(Cell::new(0)),
            stopped: Rc::new(Cell::new(0)),
        };
        let mut watcher = WaylandEventWatcher::new(display, false, watch);
        assert!(!watcher.wl_display_prepare_to_read());
    }
}
