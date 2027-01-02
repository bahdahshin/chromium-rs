// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `patch_impl`, the port of `patch_impl_unittest.cc`.
//!
//! The patch service is a fake that counts the calls. The invalid files are
//! `None`, as the C++ tests pass `base::File()`.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote};
use chromium_mojom::components::services::patch::public::mojom::file_patcher::FilePatcher;
use components_update_client_s1::update_client_errors::UnpackerError;
use components_zucchini_s2::zucchini::status::Code;

use super::{Callback, PatchService, PatcherImpl};

/// Records the calls to the patch service. The tests of this file make no
/// call, since every file is invalid.
#[derive(Default)]
struct FakePatchService {
    puff_calls: Cell<usize>,
    zucchini_calls: Cell<usize>,
}

impl PatchService for FakePatchService {
    fn puff_patch(
        &self,
        _file_patcher: PendingRemote<dyn FilePatcher>,
        _old_file: File,
        _patch_file: File,
        _destination_file: File,
        _callback: Box<dyn FnOnce(i32)>,
    ) {
        self.puff_calls.set(self.puff_calls.get() + 1);
    }

    fn zucchini_patch(
        &self,
        _file_patcher: PendingRemote<dyn FilePatcher>,
        _old_file: File,
        _patch_file: File,
        _destination_file: File,
        _callback: Box<dyn FnOnce(Code)>,
    ) {
        self.zucchini_calls.set(self.zucchini_calls.get() + 1);
    }
}

/// `MakePatcher()`: a remote for the patcher. Its receiver is dropped, so the
/// remote is not connected to anything.
fn make_patcher() -> PendingRemote<dyn FilePatcher> {
    let (remote, _receiver) = pipe(&TaskQueue::default());
    remote
}

/// A fixture: the queue, the fake service and a patcher of the factory.
struct Fixture {
    queue: Rc<TaskQueue>,
    service: Rc<FakePatchService>,
    patcher: PatcherImpl,
}

impl Fixture {
    fn new() -> Self {
        let queue = Rc::new(TaskQueue::default());
        let service = Rc::new(FakePatchService::default());
        let callback: Callback = Rc::new(make_patcher);
        // `Create()` of the factory: the same patcher, with its fields kept
        // here so that the tests can reach the file checks.
        let patcher = PatcherImpl {
            callback,
            service: service.clone(),
            queue: queue.clone(),
        };
        Self {
            queue,
            service,
            patcher,
        }
    }
}

static TEMP_FILE_COUNT: AtomicUsize = AtomicUsize::new(0);

/// `CreateTestFile(content)`: a file with `content`, opened for reading. The
/// name is removed once the file is open.
fn create_test_file(content: &str) -> File {
    let n = TEMP_FILE_COUNT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("patch_impl_test_{}_{n}", std::process::id()));
    let mut file = File::create(&path).expect("create the test file");
    file.write_all(content.as_bytes())
        .expect("write the test file");
    drop(file);
    let opened = File::open(&path).expect("open the test file");
    let _ = std::fs::remove_file(&path);
    opened
}

/// The result of a patch that is given to a callback.
type Outcome = Rc<RefCell<Option<i32>>>;

fn result_callback(result: &Outcome) -> Box<dyn FnOnce(i32)> {
    let result = Rc::clone(result);
    Box::new(move |code| *result.borrow_mut() = Some(code))
}

#[test]
fn puff_patch_invalid_old_file() {
    let fixture = Fixture::new();
    let result: Outcome = Rc::default();
    fixture.patcher.patch_puff_patch_files(
        None,
        Some(create_test_file("patch")),
        Some(create_test_file("")),
        result_callback(&result),
    );
    fixture.queue.run_until_idle();
    assert_eq!(
        *result.borrow(),
        Some(UnpackerError::PatchInvalidOldFile as i32)
    );
    assert_eq!(fixture.service.puff_calls.get(), 0);
}

#[test]
fn puff_patch_invalid_patch_file() {
    let fixture = Fixture::new();
    let result: Outcome = Rc::default();
    fixture.patcher.patch_puff_patch_files(
        Some(create_test_file("old")),
        None,
        Some(create_test_file("")),
        result_callback(&result),
    );
    fixture.queue.run_until_idle();
    assert_eq!(
        *result.borrow(),
        Some(UnpackerError::PatchInvalidPatchFile as i32)
    );
    assert_eq!(fixture.service.puff_calls.get(), 0);
}

#[test]
fn puff_patch_invalid_destination_file() {
    let fixture = Fixture::new();
    let result: Outcome = Rc::default();
    fixture.patcher.patch_puff_patch_files(
        Some(create_test_file("old")),
        Some(create_test_file("patch")),
        None,
        result_callback(&result),
    );
    fixture.queue.run_until_idle();
    assert_eq!(
        *result.borrow(),
        Some(UnpackerError::PatchInvalidNewFile as i32)
    );
    assert_eq!(fixture.service.puff_calls.get(), 0);
}

#[test]
fn zucchini_patch_invalid_old_file() {
    let fixture = Fixture::new();
    let result: Outcome = Rc::default();
    fixture.patcher.patch_zucchini_files(
        None,
        Some(create_test_file("patch")),
        Some(create_test_file("")),
        result_callback(&result),
    );
    fixture.queue.run_until_idle();
    assert_eq!(
        *result.borrow(),
        Some(UnpackerError::PatchInvalidOldFile as i32)
    );
    assert_eq!(fixture.service.zucchini_calls.get(), 0);
}

#[test]
fn zucchini_patch_invalid_patch_file() {
    let fixture = Fixture::new();
    let result: Outcome = Rc::default();
    fixture.patcher.patch_zucchini_files(
        Some(create_test_file("old")),
        None,
        Some(create_test_file("")),
        result_callback(&result),
    );
    fixture.queue.run_until_idle();
    assert_eq!(
        *result.borrow(),
        Some(UnpackerError::PatchInvalidPatchFile as i32)
    );
    assert_eq!(fixture.service.zucchini_calls.get(), 0);
}

#[test]
fn zucchini_patch_invalid_destination_file() {
    let fixture = Fixture::new();
    let result: Outcome = Rc::default();
    fixture.patcher.patch_zucchini_files(
        Some(create_test_file("old")),
        Some(create_test_file("patch")),
        None,
        result_callback(&result),
    );
    fixture.queue.run_until_idle();
    assert_eq!(
        *result.borrow(),
        Some(UnpackerError::PatchInvalidNewFile as i32)
    );
    assert_eq!(fixture.service.zucchini_calls.get(), 0);
}
