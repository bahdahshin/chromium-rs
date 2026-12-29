// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `chrome/updater/out_of_process_unzipper_unittest.cc`.
//!
//! The C++ tests start the real updater as the unzip worker. The fake host
//! here keeps the file system in memory, so the same two failures happen:
//! the input does not exist, and the output cannot be created because a
//! directory is in its place.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chrome_updater_s1::updater_scope::UpdaterScope;
use chromium_base::task::TaskQueue;

use crate::out_of_process_unzipper::{
    OutOfProcessUnzipper, UnzipSymlinkOption, UnzipWorkerHost, UnzipWorkerRemote,
};
use components_update_client_s1::unzipper::Unzipper;

/// The updater path that the fake host reports.
const UPDATER_PATH: &str = "/fake/updater";

/// The file system of the fake host: the existing files and directories.
#[derive(Default)]
struct FakeFileSystem {
    files: BTreeSet<PathBuf>,
    directories: BTreeSet<PathBuf>,
}

/// The fake worker. It answers `true` for a decode of an input file that exists.
struct FakeRemote {
    files: Rc<RefCell<FakeFileSystem>>,
    disconnect_handler: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl UnzipWorkerRemote for FakeRemote {
    fn set_disconnect_handler(&self, handler: Box<dyn FnOnce()>) {
        *self.disconnect_handler.borrow_mut() = Some(handler);
    }

    fn decode_xz(&self, in_path: &Path, _out_path: &Path, callback: Box<dyn FnOnce(bool)>) {
        let exists = self.files.borrow().files.contains(in_path);
        callback(exists);
    }
}

/// The fake host: one updater that is installed, and a worker that launches.
struct FakeHost {
    files: Rc<RefCell<FakeFileSystem>>,
    /// The switches of each launch, to check the command line.
    launches: RefCell<Vec<Vec<String>>>,
    deleted: RefCell<Vec<PathBuf>>,
    remote: RefCell<Option<Rc<FakeRemote>>>,
    unzip_calls: Cell<i32>,
}

impl FakeHost {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            files: Rc::new(RefCell::new(FakeFileSystem::default())),
            launches: RefCell::new(Vec::new()),
            deleted: RefCell::new(Vec::new()),
            remote: RefCell::new(None),
            unzip_calls: Cell::new(0),
        })
    }

    fn add_file(&self, path: &str) {
        self.files.borrow_mut().files.insert(PathBuf::from(path));
    }

    fn add_directory(&self, path: &str) {
        self.files
            .borrow_mut()
            .directories
            .insert(PathBuf::from(path));
    }
}

impl UnzipWorkerHost for FakeHost {
    fn updater_executable_path(&self, _scope: UpdaterScope) -> Option<PathBuf> {
        Some(PathBuf::from(UPDATER_PATH))
    }

    fn launch_unzip_worker(
        &self,
        updater_path: &Path,
        switches: &[&str],
    ) -> Option<Rc<dyn UnzipWorkerRemote>> {
        assert_eq!(updater_path, Path::new(UPDATER_PATH));
        self.launches
            .borrow_mut()
            .push(switches.iter().map(|s| s.to_string()).collect());
        let remote = Rc::new(FakeRemote {
            files: Rc::clone(&self.files),
            disconnect_handler: RefCell::new(None),
        });
        *self.remote.borrow_mut() = Some(Rc::clone(&remote));
        Some(remote as Rc<dyn UnzipWorkerRemote>)
    }

    fn open_input_file(&self, path: &Path) -> bool {
        self.files.borrow().files.contains(path)
    }

    fn create_output_file(&self, path: &Path) -> bool {
        let fs = self.files.borrow();
        if fs.files.contains(path) || fs.directories.contains(path) {
            return false;
        }
        drop(fs);
        self.files.borrow_mut().files.insert(path.to_path_buf());
        true
    }

    fn delete_file(&self, path: &Path) {
        self.deleted.borrow_mut().push(path.to_path_buf());
        self.files.borrow_mut().files.remove(path);
    }

    fn unzip_in_process(
        &self,
        _zip_path: &Path,
        _output_path: &Path,
        _symlink_option: UnzipSymlinkOption,
    ) -> bool {
        self.unzip_calls.set(self.unzip_calls.get() + 1);
        true
    }
}

/// `TEST_F(OutOfProcessUnzipperTest, DecodeXz_InputFileNotFound)`: the input
/// does not exist, so the result is false.
#[test]
fn decode_xz_input_file_not_found() {
    let host = FakeHost::new();
    let queue = TaskQueue::default();
    let mut unzipper = OutOfProcessUnzipper::new(
        UpdaterScope::User,
        Rc::clone(&host) as Rc<dyn UnzipWorkerHost>,
        queue.clone(),
    );

    let result: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    let _cancel = unzipper.decode_xz(
        Path::new("/work/non_existent_file.xz"),
        Path::new("/work/output.dat"),
        Box::new(move |value: bool| sink.set(Some(value))),
    );
    queue.run_until_idle();

    assert_eq!(result.get(), Some(false));
    // The worker was launched without the system switch.
    assert_eq!(
        host.launches.borrow().as_slice(),
        [vec!["unzip-worker".to_string()]]
    );
}

/// `TEST_F(OutOfProcessUnzipperTest, DecodeXz_OutputCannotBeCreated)`: a
/// directory is where the output should be, so the result is false.
#[test]
fn decode_xz_output_cannot_be_created() {
    let host = FakeHost::new();
    host.add_file("/work/input.xz");
    host.add_directory("/work/output.dat");
    let queue = TaskQueue::default();
    let mut unzipper = OutOfProcessUnzipper::new(
        UpdaterScope::User,
        Rc::clone(&host) as Rc<dyn UnzipWorkerHost>,
        queue.clone(),
    );

    let result: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
    let sink = Rc::clone(&result);
    let _cancel = unzipper.decode_xz(
        Path::new("/work/input.xz"),
        Path::new("/work/output.dat"),
        Box::new(move |value: bool| sink.set(Some(value))),
    );
    queue.run_until_idle();

    assert_eq!(result.get(), Some(false));
    // The failed decode asks the host to delete the output path, since the
    // worker was bound before the output was opened.
    assert_eq!(
        host.deleted.borrow().as_slice(),
        [PathBuf::from("/work/output.dat")]
    );
}
