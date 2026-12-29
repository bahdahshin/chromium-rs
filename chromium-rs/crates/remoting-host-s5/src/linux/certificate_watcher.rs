// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/certificate_watcher.{h,cc}`.
//!
//! The watcher restarts the host when the NSS certificate database changes. It
//! is split over two task queues, as in C++: `io_task_runner` runs the file
//! watcher and the read timer, and `caller_task_runner` runs everything else.
//!
//! The OS file watcher is not in any crate, so it is the [`FilePathWatcher`]
//! trait, and the caller passes a factory for it. The factory replaces
//! `std::make_unique<base::FilePathWatcher>()`.
//!
//! Differences from the C++:
//! - The home directory is passed in, where the C++ gets it from `PathService`.
//! - An error from the file watcher is a panic, where the C++ has `LOG(FATAL)`.
//! - The C++ `WeakPtr`s are `Weak` pointers to the shared state.
//! - Logging is left out.
//! - The hash of each file is the `base::PersistentHash` of its contents. The
//!   hash of the files is only compared with the previous one.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::hash::hash_ints64;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use remoting_host_s2::host_status_monitor::HostStatusMonitor;
use remoting_host_s2::host_status_observer::HostStatusObserver;

use crate::persistent_hash::persistent_hash;

/// The delay before the certificate database is read again after a change.
const READ_DELAY_IN_SECONDS: i64 = 2;

/// The certificate directory, under the home directory.
const CERT_DIRECTORY_PATH: &str = ".pki/nssdb";

/// The files of the certificate database.
const CERT_FILES: [&str; 3] = ["cert9.db", "key4.db", "pkcs11.txt"];

/// The callback of a file watcher: the changed path, and whether there was an
/// error.
pub type WatchCallback = Box<dyn Fn(&Path, bool)>;

/// `base::FilePathWatcher`: watches a path for changes.
pub trait FilePathWatcher {
    /// Watches `path`, and calls `callback` with the changed path and whether
    /// there was an error. Returns false if watching failed.
    fn watch(&mut self, path: &Path, recursive: bool, callback: WatchCallback) -> bool;
}

/// Creates a file watcher. Replaces `std::make_unique<base::FilePathWatcher>()`.
pub type FilePathWatcherFactory = Rc<dyn Fn() -> Box<dyn FilePathWatcher>>;

/// `base::DelayTimer`: runs a function once, `delay` after the last `reset()`.
struct DelayTimer {
    queue: TaskQueue,
    delay: TimeDelta,
    pending: Option<TaskId>,
    on_timer: Rc<dyn Fn()>,
}

impl DelayTimer {
    /// `Reset()`: starts the timer again. The function runs `delay` from now,
    /// and only once for the last reset.
    fn reset(&mut self) {
        if let Some(id) = self.pending.take() {
            self.queue.cancel(id);
        }
        let on_timer = self.on_timer.clone();
        self.pending = Some(self.queue.post_delayed(self.delay, move || on_timer()));
    }
}

/// `CertDbContentWatcher`: watches the certificate directory, on the IO thread.
struct CertDbContentWatcher {
    watcher: Weak<RefCell<Inner>>,
    /// The task queue that is notified of any change.
    caller_task_runner: TaskQueue,
    io_task_runner: TaskQueue,
    file_watcher_factory: FilePathWatcherFactory,
    /// The file watcher, which is kept while the watcher is started.
    file_watcher: Option<Box<dyn FilePathWatcher>>,
    cert_watch_path: PathBuf,
    /// Waits before the files are read after a change. This avoids a
    /// notification for each write to the database, and a false notification
    /// when the database is changed and then changed back.
    read_timer: Option<DelayTimer>,
    /// The time to wait before the files are read after a change.
    delay: TimeDelta,
    /// The hash of the database contents, from the last read.
    current_hash: u64,
}

impl CertDbContentWatcher {
    /// `CertDbContentWatcher::CertDbContentWatcher()`.
    fn new(
        watcher: Weak<RefCell<Inner>>,
        caller_task_runner: TaskQueue,
        io_task_runner: TaskQueue,
        file_watcher_factory: FilePathWatcherFactory,
        cert_watch_path: PathBuf,
        delay: TimeDelta,
    ) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            watcher,
            caller_task_runner,
            io_task_runner,
            file_watcher_factory,
            file_watcher: None,
            cert_watch_path,
            read_timer: None,
            delay,
            current_hash: 0,
        }))
    }

    /// Starts watching, and reads the initial hash. Runs on the IO queue.
    fn start_watching(this: &Rc<RefCell<Self>>) {
        let (path, factory) = {
            let me = this.borrow();
            (me.cert_watch_path.clone(), me.file_watcher_factory.clone())
        };
        // Initializes the hash, before the first change can be seen.
        let current_hash = compute_hash(&path);
        let mut file_watcher = factory();
        let weak = Rc::downgrade(this);
        let callback: WatchCallback = Box::new(move |changed_path, error| {
            if let Some(this) = weak.upgrade() {
                CertDbContentWatcher::on_cert_directory_changed(&this, changed_path, error);
            }
        });
        // The watch is recursive, as in C++. The result is not checked there.
        let _ = file_watcher.watch(&path, true, callback);

        let weak = Rc::downgrade(this);
        let on_timer: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                CertDbContentWatcher::on_timer(&this);
            }
        });
        let mut me = this.borrow_mut();
        me.current_hash = current_hash;
        me.file_watcher = Some(file_watcher);
        me.read_timer = Some(DelayTimer {
            queue: me.io_task_runner.clone(),
            delay: me.delay,
            pending: None,
            on_timer,
        });
    }

    /// Called by the file watcher when it detects a change. Runs on the IO
    /// queue.
    ///
    /// # Panics
    ///
    /// Panics if the watcher reports an error, as the C++ `LOG(FATAL)` does.
    fn on_cert_directory_changed(this: &Rc<RefCell<Self>>, _path: &Path, error: bool) {
        // The C++ DCHECKs that `path` is the watched directory.
        // LOG(FATAL) in C++: without the watcher, a changed certificate would go
        // unnoticed.
        assert!(!error, "error while watching the certificate directory");
        let mut me = this.borrow_mut();
        if let Some(timer) = me.read_timer.as_mut() {
            timer.reset();
        }
    }

    /// Called by the read timer. Runs on the IO queue.
    fn on_timer(this: &Rc<RefCell<Self>>) {
        let path = this.borrow().cert_watch_path.clone();
        let new_hash = compute_hash(&path);
        let (changed, caller, watcher) = {
            let mut me = this.borrow_mut();
            let changed = new_hash != me.current_hash;
            if changed {
                me.current_hash = new_hash;
            }
            (changed, me.caller_task_runner.clone(), me.watcher.clone())
        };
        if changed {
            caller.post(move || {
                if let Some(inner) = watcher.upgrade() {
                    CertificateWatcher::database_changed(&inner);
                }
            });
        }
    }
}

/// The hash of the certificate database files in `path`. A file that cannot be
/// read adds 0 to the hash, so a file that appears or disappears changes it.
fn compute_hash(path: &Path) -> u64 {
    let mut result: u64 = 0;
    for file in CERT_FILES {
        let file_hash = match std::fs::read(path.join(file)) {
            Ok(content) => u64::from(persistent_hash(&content)),
            Err(_) => 0,
        };
        result = hash_ints64(result, file_hash);
    }
    result
}

/// The state of a `CertificateWatcher`, shared with its posted tasks and its
/// status observer.
struct Inner {
    /// The monitor that the watcher observes, with the observer it added to it.
    monitor: Option<Rc<HostStatusMonitor>>,
    observer: Option<Rc<dyn HostStatusObserver>>,
    /// Called when a restart is needed.
    restart_action: Rc<dyn Fn()>,
    caller_task_runner: TaskQueue,
    io_task_runner: TaskQueue,
    file_watcher_factory: FilePathWatcherFactory,
    inhibit_mode: bool,
    restart_pending: bool,
    /// The path of the certificate directory.
    cert_watch_path: PathBuf,
    /// Present while the watcher is started.
    content_watcher: Option<Rc<RefCell<CertDbContentWatcher>>>,
    /// The time to wait before reading the files after a change.
    delay: TimeDelta,
}

/// `CertificateWatcher`. It implements `HostStatusObserver`, through
/// [`CertificateWatcher::on_client_connected`] and its disconnect partner, and
/// the observer that it adds to the monitor.
pub struct CertificateWatcher {
    inner: Rc<RefCell<Inner>>,
}

/// The observer that is added to the monitor. It is held weakly by the
/// watcher, so that the watcher is not kept alive by the monitor.
struct StatusObserver(Weak<RefCell<Inner>>);

impl HostStatusObserver for StatusObserver {
    fn on_client_access_denied(&self, _signaling_id: String) {}

    fn on_client_authenticated(&self, _signaling_id: String) {}

    fn on_client_connected(&self, _signaling_id: String) {
        if let Some(inner) = self.0.upgrade() {
            CertificateWatcher::connected(&inner);
        }
    }

    fn on_client_disconnected(&self, _signaling_id: String) {
        if let Some(inner) = self.0.upgrade() {
            CertificateWatcher::disconnected(&inner);
        }
    }

    fn on_client_route_change(
        &self,
        _signaling_id: String,
        _channel_name: String,
        _route: chromium_mojom::remoting::host::mojom::common::TransportRoute,
    ) {
    }

    fn on_host_started(&self, _owner_email: String) {}

    fn on_host_shutdown(&self) {}
}

impl CertificateWatcher {
    /// `CertificateWatcher(restart_action, io_task_runner)`. The caller's task
    /// queue is `caller_task_runner`, and `home_dir` is the home directory, in
    /// which the certificate directory is.
    pub fn new(
        restart_action: Rc<dyn Fn()>,
        io_task_runner: TaskQueue,
        caller_task_runner: TaskQueue,
        home_dir: &Path,
        file_watcher_factory: FilePathWatcherFactory,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                monitor: None,
                observer: None,
                restart_action,
                caller_task_runner,
                io_task_runner,
                file_watcher_factory,
                inhibit_mode: false,
                restart_pending: false,
                cert_watch_path: home_dir.join(CERT_DIRECTORY_PATH),
                content_watcher: None,
                delay: TimeDelta::from_secs(READ_DELAY_IN_SECONDS),
            })),
        }
    }

    /// Starts watching the file changes. Calls the restart action when the host
    /// needs to restart.
    pub fn start(&self) {
        let (content, io_task_runner) = {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(!inner.cert_watch_path.as_os_str().is_empty());
            let content = CertDbContentWatcher::new(
                Rc::downgrade(&self.inner),
                inner.caller_task_runner.clone(),
                inner.io_task_runner.clone(),
                inner.file_watcher_factory.clone(),
                inner.cert_watch_path.clone(),
                inner.delay,
            );
            inner.content_watcher = Some(content.clone());
            (content, inner.io_task_runner.clone())
        };
        let weak = Rc::downgrade(&content);
        io_task_runner.post(move || {
            if let Some(content) = weak.upgrade() {
                CertDbContentWatcher::start_watching(&content);
            }
        });
    }

    /// Sets the monitor to observe the connections, which toggles the inhibit
    /// mode. Must be called after `start()`. The watcher is removed from the old
    /// monitor, if there is one.
    pub fn set_monitor(&self, monitor: Rc<HostStatusMonitor>) {
        debug_assert!(self.is_started());
        // The monitor is called with no borrow of the state held.
        let old = {
            let mut inner = self.inner.borrow_mut();
            inner.monitor.take().zip(inner.observer.take())
        };
        if let Some((old, observer)) = old {
            old.remove_status_observer(&observer);
        }
        let observer: Rc<dyn HostStatusObserver> =
            Rc::new(StatusObserver(Rc::downgrade(&self.inner)));
        monitor.add_status_observer(&observer);
        let mut inner = self.inner.borrow_mut();
        inner.monitor = Some(monitor);
        inner.observer = Some(observer);
    }

    /// `OnClientConnected()`: defers a restart while a client is connected.
    pub fn on_client_connected(&self, _jid: &str) {
        Self::connected(&self.inner);
    }

    /// `OnClientDisconnected()`: runs a deferred restart.
    pub fn on_client_disconnected(&self, _jid: &str) {
        Self::disconnected(&self.inner);
    }

    /// Sets the delay before the database is read. Only works before `start()`.
    pub fn set_delay_for_tests(&self, delay: TimeDelta) {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.content_watcher.is_none());
        inner.delay = delay;
    }

    /// Sets the path that is watched. Only works before `start()`.
    pub fn set_watch_path_for_tests(&self, watch_path: &Path) {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.content_watcher.is_none());
        inner.cert_watch_path = watch_path.to_path_buf();
    }

    /// True if the watcher has started.
    fn is_started(&self) -> bool {
        self.inner.borrow().content_watcher.is_some()
    }

    fn connected(inner: &Rc<RefCell<Inner>>) {
        inner.borrow_mut().inhibit_mode = true;
    }

    fn disconnected(inner: &Rc<RefCell<Inner>>) {
        let restart = {
            let mut me = inner.borrow_mut();
            me.inhibit_mode = false;
            if me.restart_pending {
                me.restart_pending = false;
                Some(me.restart_action.clone())
            } else {
                None
            }
        };
        // The action runs with no borrow held, since it may use the watcher.
        if let Some(restart) = restart {
            restart();
        }
    }

    /// `DatabaseChanged()`: restarts, or defers the restart while a client is
    /// connected.
    fn database_changed(inner: &Rc<RefCell<Inner>>) {
        let restart = {
            let mut me = inner.borrow_mut();
            if me.inhibit_mode {
                me.restart_pending = true;
                None
            } else {
                Some(me.restart_action.clone())
            }
        };
        if let Some(restart) = restart {
            restart();
        }
    }
}

impl Drop for CertificateWatcher {
    fn drop(&mut self) {
        // Nothing is removed unless the watcher was started.
        let (monitor, io_task_runner, content) = {
            let mut inner = self.inner.borrow_mut();
            if inner.content_watcher.is_none() {
                return;
            }
            let observers = inner.monitor.take().zip(inner.observer.take());
            let content = inner.content_watcher.take();
            (observers, inner.io_task_runner.clone(), content)
        };
        // The monitor is called with no borrow of the state held.
        if let Some((monitor, observer)) = monitor {
            monitor.remove_status_observer(&observer);
        }
        // The content watcher is deleted on the IO queue, after the tasks that
        // are already posted to it.
        if let Some(content) = content {
            io_task_runner.post(move || drop(content));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io::Write;

    static NEXT_DIR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A temporary directory that is removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let n = NEXT_DIR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("remoting-host-s5-cert-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).ok();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A file watcher that the test fires, instead of the OS.
    struct FakeFileWatcher {
        slot: Rc<RefCell<Option<WatchCallback>>>,
    }

    impl FilePathWatcher for FakeFileWatcher {
        fn watch(&mut self, _path: &Path, _recursive: bool, callback: WatchCallback) -> bool {
            *self.slot.borrow_mut() = Some(callback);
            true
        }
    }

    /// Runs both queues until neither has tasks left.
    fn pump(queues: &[&TaskQueue]) {
        loop {
            let before: usize = queues.iter().map(|q| q.pending_count()).sum();
            for queue in queues {
                queue.run_until_idle();
            }
            let after: usize = queues.iter().map(|q| q.pending_count()).sum();
            if after == 0 || after == before {
                break;
            }
        }
    }

    struct Fixture {
        io: TaskQueue,
        caller: TaskQueue,
        dir: TempDir,
        restart_count: Rc<Cell<u32>>,
        watch_slot: Rc<RefCell<Option<WatchCallback>>>,
        watcher: CertificateWatcher,
        counter: Cell<u32>,
    }

    impl Fixture {
        fn new() -> Self {
            let io = TaskQueue::default();
            let caller = TaskQueue::default();
            let dir = TempDir::new();
            let restart_count = Rc::new(Cell::new(0));
            let counter = restart_count.clone();
            let restart: Rc<dyn Fn()> = Rc::new(move || counter.set(counter.get() + 1));
            let watch_slot: Rc<RefCell<Option<WatchCallback>>> = Rc::new(RefCell::new(None));
            let slot = watch_slot.clone();
            let factory: FilePathWatcherFactory = Rc::new(move || {
                Box::new(FakeFileWatcher { slot: slot.clone() }) as Box<dyn FilePathWatcher>
            });
            let watcher =
                CertificateWatcher::new(restart, io.clone(), caller.clone(), &dir.0, factory);
            // The database is in `<home>/.pki/nssdb`; the tests use the
            // directory directly.
            watcher.set_delay_for_tests(TimeDelta::from_secs(0));
            watcher.set_watch_path_for_tests(&dir.0);
            Self {
                io,
                caller,
                dir,
                restart_count,
                watch_slot,
                watcher,
                counter: Cell::new(0),
            }
        }

        fn pump(&self) {
            pump(&[&self.io, &self.caller]);
        }

        /// Writes `filename`, creating or appending to it, then fires the watch
        /// callback as the OS does for a change in the directory.
        fn touch(&self, filename: &str, append: bool) {
            let n = self.counter.get() + 1;
            self.counter.set(n);
            let path = self.dir.0.join(filename);
            let content = format!("{n}");
            if append {
                let mut file = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(&path)
                    .expect("open for append");
                file.write_all(content.as_bytes()).expect("append");
            } else {
                std::fs::write(&path, content).expect("write");
            }
            if let Some(callback) = self.watch_slot.borrow().as_ref() {
                callback(&self.dir.0, false);
            }
        }

        fn restarts(&self) -> u32 {
            self.restart_count.get()
        }
    }

    #[test]
    #[should_panic(expected = "error while watching the certificate directory")]
    fn watcher_error_is_fatal() {
        let fixture = Fixture::new();
        fixture.watcher.start();
        fixture.pump();
        let callback = fixture.watch_slot.borrow_mut().take().expect("a watch");
        callback(&fixture.dir.0, true);
    }

    #[test]
    fn one_touch() {
        let f = Fixture::new();
        assert_eq!(f.restarts(), 0);
        f.watcher.start();
        f.pump();
        assert_eq!(f.restarts(), 0);
        f.touch("cert9.db", false);
        f.pump();
        assert_eq!(f.restarts(), 1);
    }

    #[test]
    fn one_touch_append() {
        let f = Fixture::new();
        f.touch("key4.db", false);
        assert_eq!(f.restarts(), 0);
        f.watcher.start();
        f.pump();
        assert_eq!(f.restarts(), 0);
        // Appends to the existing file.
        f.touch("key4.db", true);
        f.pump();
        assert_eq!(f.restarts(), 1);
    }

    #[test]
    fn inhibit_defer_restart() {
        let f = Fixture::new();
        f.watcher.start();
        f.pump();
        assert_eq!(f.restarts(), 0);
        f.watcher.on_client_connected("");
        assert_eq!(f.restarts(), 0);
        f.touch("pkcs11.txt", false);
        // The restart is deferred while a client is connected.
        f.pump();
        assert_eq!(f.restarts(), 0);
        f.watcher.on_client_disconnected("");
        f.pump();
        assert_eq!(f.restarts(), 1);
    }

    #[test]
    fn uninhibit_and_restart() {
        let f = Fixture::new();
        f.watcher.start();
        f.pump();
        assert_eq!(f.restarts(), 0);
        f.watcher.on_client_connected("");
        f.watcher.on_client_disconnected("");
        f.pump();
        assert_eq!(f.restarts(), 0);
        f.touch("cert9.db", false);
        f.pump();
        assert_eq!(f.restarts(), 1);
    }

    #[test]
    fn touch_other_file() {
        // The watcher does not restart for changes that do not affect the
        // database contents.
        let f = Fixture::new();
        assert_eq!(f.restarts(), 0);
        f.watcher.start();
        f.pump();
        assert_eq!(f.restarts(), 0);
        f.touch("testfile.txt", false);
        f.pump();
        assert_eq!(f.restarts(), 0);
    }
}
