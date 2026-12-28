// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/out_of_process_unzipper.h` and
//! `chrome/updater/out_of_process_unzipper.cc`.
//!
//! `Unzip` runs in the updater process. `DecodeXz` launches the updater again
//! as an unzip worker, sends it the file to decode over Mojo, and reports the
//! result once. The C++ `DecodeOperation` runs on a sequenced task runner. Here
//! it runs on the [`TaskQueue`] that the caller gives.
//!
//! The process launch, the Mojo connection to the worker, the file handles and
//! the in-process extraction are not in any crate. They are the trait
//! [`UnzipWorkerHost`], which the caller implements, and the trait
//! [`UnzipWorkerRemote`], which is the bound `unzip::mojom::Unzipper`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chrome_updater_s1::constants::{SYSTEM_SWITCH, UNZIP_WORKER_SWITCH};
use chrome_updater_s1::updater_scope::{is_system_install, UpdaterScope};
use chromium_base::task::TaskQueue;
use components_update_client_s1::unzipper::{UnzipCompleteCallback, Unzipper, UnzipperFactory};

/// `zip::UnzipSymlinkOption`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnzipSymlinkOption {
    /// `PRESERVE`: internal symbolic links are kept.
    Preserve,
    /// `DONT_PRESERVE`: symbolic links are written as plain files.
    DontPreserve,
}

/// The bound unzip worker: the `unzip::mojom::Unzipper` remote of the C++ code.
pub trait UnzipWorkerRemote {
    /// `set_disconnect_handler`: `handler` runs once the worker goes away.
    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>);

    /// `Unzipper::DecodeXz(in, out)`. The worker reads `in_path` and writes
    /// `out_path`, and replies with the result. The host opens the two files
    /// for the worker.
    fn decode_xz(&self, in_path: &Path, out_path: &Path, callback: Box<dyn FnOnce(bool)>);
}

/// The operations of the updater process that `out_of_process_unzipper.cc`
/// uses. The caller implements them over the real process and file system.
pub trait UnzipWorkerHost {
    /// `GetUpdaterExecutablePath(scope)`. `None` if the updater is not installed.
    fn updater_executable_path(&self, scope: UpdaterScope) -> Option<PathBuf>;

    /// Launches `updater_path` with `switches` on its command line, with a
    /// Mojo channel to it, and binds the worker. `None` if the process did not
    /// start, the invitation was not sent, or the pipe did not connect.
    fn launch_unzip_worker(
        &self,
        updater_path: &Path,
        switches: &[&str],
    ) -> Option<Rc<dyn UnzipWorkerRemote>>;

    /// `base::File` opened with `FLAG_OPEN | FLAG_READ`. Returns false if the
    /// file cannot be opened.
    fn open_input_file(&self, path: &Path) -> bool;

    /// `base::File` opened with `FLAG_CREATE | FLAG_READ | FLAG_WRITE`. A file
    /// that already exists cannot be created, so this returns false for it.
    fn create_output_file(&self, path: &Path) -> bool;

    /// `base::GetDeleteFileCallback(path)`. The C++ code posts this to the
    /// thread pool. The port runs it when the operation fails.
    fn delete_file(&self, path: &Path);

    /// `zip::Unzip(zip_path, output_path, {}, symlink_option)`: unzips in the
    /// updater process. Returns true on success.
    fn unzip_in_process(
        &self,
        zip_path: &Path,
        output_path: &Path,
        symlink_option: UnzipSymlinkOption,
    ) -> bool;
}

/// The completion of a decode: true on success.
type DecodeCallback = Box<dyn FnOnce(bool)>;

/// `DecodeOperation`: one cancellable call of `DecodeXz`.
///
/// `done` may run more than once, for example when cancellation and the
/// completion both happen. Only the first call reports the result.
struct DecodeOperation {
    host: Rc<dyn UnzipWorkerHost>,
    /// `unzipper_`: bound by `start`, and reset by `done`.
    unzipper: RefCell<Option<Rc<dyn UnzipWorkerRemote>>>,
    out_path: PathBuf,
    /// `callback_`: taken by the first `done`.
    callback: RefCell<Option<DecodeCallback>>,
}

impl DecodeOperation {
    fn new(host: Rc<dyn UnzipWorkerHost>, out_path: &Path, callback: DecodeCallback) -> Rc<Self> {
        Rc::new(Self {
            host,
            unzipper: RefCell::new(None),
            out_path: out_path.to_path_buf(),
            callback: RefCell::new(Some(callback)),
        })
    }

    /// `Start`: launches the worker and decodes `in_path`. Reports failure at
    /// each step, as the C++ does.
    fn start(self: &Rc<Self>, scope: UpdaterScope, in_path: &Path) {
        let Some(updater_path) = self.host.updater_executable_path(scope) else {
            self.done(false);
            return;
        };

        let mut switches = vec![UNZIP_WORKER_SWITCH];
        if is_system_install(scope) {
            switches.push(SYSTEM_SWITCH);
        }

        let Some(remote) = self.host.launch_unzip_worker(&updater_path, &switches) else {
            self.done(false);
            return;
        };

        // The worker is bound before the files are opened. A worker that goes
        // away reports a failure.
        let op = Rc::clone(self);
        remote.set_disconnect_handler(Box::new(move || op.done(false)));
        *self.unzipper.borrow_mut() = Some(Rc::clone(&remote));

        if !self.host.open_input_file(in_path) {
            self.done(false);
            return;
        }
        if !self.host.create_output_file(&self.out_path) {
            self.done(false);
            return;
        }

        let op = Rc::clone(self);
        remote.decode_xz(
            in_path,
            &self.out_path,
            Box::new(move |result: bool| op.done(result)),
        );
    }

    /// `Cancel`: reports failure.
    fn cancel(&self) {
        self.done(false);
    }

    /// `Done`: deletes the output of a failed decode, reports the result once,
    /// and drops the worker.
    fn done(&self, result: bool) {
        let bound = self.unzipper.borrow().is_some();
        if !result && bound {
            self.host.delete_file(&self.out_path);
        }

        let callback = self.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result);
        }
        *self.unzipper.borrow_mut() = None;
    }
}

/// `OutOfProcessUnzipper`.
pub struct OutOfProcessUnzipper {
    scope: UpdaterScope,
    host: Rc<dyn UnzipWorkerHost>,
    task_queue: TaskQueue,
}

impl OutOfProcessUnzipper {
    /// The constructor. `host` does the process and file work, and
    /// `task_queue` runs the decode operation.
    pub fn new(scope: UpdaterScope, host: Rc<dyn UnzipWorkerHost>, task_queue: TaskQueue) -> Self {
        Self {
            scope,
            host,
            task_queue,
        }
    }
}

impl Unzipper for OutOfProcessUnzipper {
    /// `Unzip`. The C++ code runs this in the updater process until the Mojo
    /// call supports symlink preservation and file times on POSIX. Symbolic
    /// links are preserved on POSIX systems.
    fn unzip(&mut self, zip_file: &Path, destination: &Path, callback: UnzipCompleteCallback) {
        let symlinks = if cfg!(unix) {
            UnzipSymlinkOption::Preserve
        } else {
            UnzipSymlinkOption::DontPreserve
        };
        let result = self.host.unzip_in_process(zip_file, destination, symlinks);
        callback(result);
    }

    /// `DecodeXz`. Starts the operation on the task queue, and returns a
    /// cancellation that posts `Cancel` to the queue.
    fn decode_xz(
        &mut self,
        xz_file: &Path,
        destination: &Path,
        callback: UnzipCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        let op = DecodeOperation::new(Rc::clone(&self.host), destination, callback);

        let scope = self.scope;
        let xz_file = xz_file.to_path_buf();
        let start_op = Rc::clone(&op);
        let _ = self.task_queue.post(move || {
            start_op.start(scope, &xz_file);
        });

        let queue = self.task_queue.clone();
        Box::new(move || {
            let _ = queue.post(move || {
                op.cancel();
            });
        })
    }
}

/// `OutOfProcessUnzipperFactory`.
pub struct OutOfProcessUnzipperFactory {
    scope: UpdaterScope,
    host: Rc<dyn UnzipWorkerHost>,
    task_queue: TaskQueue,
}

impl OutOfProcessUnzipperFactory {
    /// The constructor, with the same arguments as [`OutOfProcessUnzipper::new`].
    pub fn new(scope: UpdaterScope, host: Rc<dyn UnzipWorkerHost>, task_queue: TaskQueue) -> Self {
        Self {
            scope,
            host,
            task_queue,
        }
    }
}

impl UnzipperFactory for OutOfProcessUnzipperFactory {
    /// `Create`.
    fn create(&self) -> Box<dyn Unzipper> {
        Box::new(OutOfProcessUnzipper::new(
            self.scope,
            Rc::clone(&self.host),
            self.task_queue.clone(),
        ))
    }
}
