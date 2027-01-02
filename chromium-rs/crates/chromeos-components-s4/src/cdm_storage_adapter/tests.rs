// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`CdmStorageAdapter`]. The C++ tests use mock mojo interfaces and
//! run the message loop. Here the browser side is a fake that answers each
//! call when it is made, so each test checks the calls and the results.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{
    CdmStorage, CdmStorageAdapter, FrameInterfaceFactory, MediaCdmFile, MediaCdmFileStatus,
    MediaCdmOpenCallback, MediaCdmReadCallback, MediaCdmStorage, MediaCdmStorageStatus,
    MediaCdmWriteCallback,
};

const FAKE_FILENAME: &str = "filename";

#[derive(Default)]
struct FileState {
    /// The answer to the next read. A read without an answer fails the test.
    read_result: Option<(MediaCdmFileStatus, Vec<u8>)>,
    /// The answer to the next write.
    write_result: Option<MediaCdmFileStatus>,
    read_calls: u32,
    /// The data of each write, in order.
    writes: Vec<Vec<u8>>,
}

/// A file of the fake browser storage. The test keeps a clone to read its
/// state.
#[derive(Clone, Default)]
struct FakeFile {
    state: Rc<RefCell<FileState>>,
}

impl FakeFile {
    fn with_read(status: MediaCdmFileStatus, data: Vec<u8>) -> Self {
        let file = Self::default();
        file.state.borrow_mut().read_result = Some((status, data));
        file
    }

    fn with_write(status: MediaCdmFileStatus) -> Self {
        let file = Self::default();
        file.state.borrow_mut().write_result = Some(status);
        file
    }

    fn read_calls(&self) -> u32 {
        self.state.borrow().read_calls
    }

    fn writes(&self) -> Vec<Vec<u8>> {
        self.state.borrow().writes.clone()
    }
}

impl MediaCdmFile for FakeFile {
    fn read(&self, callback: MediaCdmReadCallback) {
        let result = {
            let mut state = self.state.borrow_mut();
            state.read_calls += 1;
            state.read_result.take()
        };
        let (status, data) = result.expect("Read was not expected");
        callback(status, data);
    }

    fn write(&self, data: Vec<u8>, callback: MediaCdmWriteCallback) {
        let result = {
            let mut state = self.state.borrow_mut();
            state.writes.push(data);
            state.write_result.take()
        };
        let status = result.expect("Write was not expected");
        callback(status);
    }
}

#[derive(Default)]
struct StorageState {
    /// The status that the next open answers with.
    open_status: Option<MediaCdmStorageStatus>,
    /// The file that the next open answers with.
    file: Option<FakeFile>,
    /// If set, the open callbacks are kept here instead of being answered.
    deferred_opens: Option<Vec<MediaCdmOpenCallback>>,
    /// The file names that were opened, in order.
    opened: Vec<String>,
}

/// The fake browser storage. It answers each open when the adapter opens the
/// file, as the C++ mock does in its action.
#[derive(Clone, Default)]
struct FakeStorage {
    state: Rc<RefCell<StorageState>>,
}

impl FakeStorage {
    fn expect_open(&self, status: MediaCdmStorageStatus, file: Option<FakeFile>) {
        let mut state = self.state.borrow_mut();
        state.open_status = Some(status);
        state.file = file;
    }

    fn opened(&self) -> Vec<String> {
        self.state.borrow().opened.clone()
    }
}

impl MediaCdmStorage for FakeStorage {
    fn open(&self, file_name: &str, callback: MediaCdmOpenCallback) {
        // The C++ mock expects `Open(kFakeFilename, _)` in every test.
        assert_eq!(
            file_name, FAKE_FILENAME,
            "Open was called with another file"
        );
        let mut state = self.state.borrow_mut();
        state.opened.push(file_name.to_string());
        if let Some(held) = state.deferred_opens.as_mut() {
            // The callback is kept, and the test answers it later.
            held.push(callback);
            return;
        }
        let status = state.open_status.take().expect("Open was not expected");
        let file = state
            .file
            .take()
            .map(|file| Box::new(file) as Box<dyn MediaCdmFile>);
        // The borrow ends before the callback, which may open another file.
        drop(state);
        callback(status, file);
    }
}

struct FakeFrameInterfaces {
    storage: FakeStorage,
    created: Cell<u32>,
}

impl FrameInterfaceFactory for FakeFrameInterfaces {
    fn create_cdm_storage(&self) -> Box<dyn MediaCdmStorage> {
        self.created.set(self.created.get() + 1);
        Box::new(self.storage.clone())
    }
}

struct Fixture {
    storage: FakeStorage,
    adapter: CdmStorageAdapter,
}

fn make_fixture() -> Fixture {
    let storage = FakeStorage::default();
    let frame_interfaces = FakeFrameInterfaces {
        storage: storage.clone(),
        created: Cell::new(0),
    };
    let adapter = CdmStorageAdapter::new(&frame_interfaces);
    // The C++ fixture expects CreateCdmStorage once.
    assert_eq!(frame_interfaces.created.get(), 1);
    Fixture { storage, adapter }
}

/// A callback that records what it gets. The success and data are recorded in
/// one list.
type Recorded = Rc<RefCell<Vec<(bool, Vec<u8>)>>>;

fn recorder() -> Recorded {
    Rc::new(RefCell::new(Vec::new()))
}

fn read_recorder(recorded: &Recorded) -> super::ReadCallback {
    let recorded = recorded.clone();
    Box::new(move |success: bool, data: Vec<u8>| {
        recorded.borrow_mut().push((success, data));
    })
}

fn success_recorder(recorded: &Recorded) -> super::SuccessCallback {
    let recorded = recorded.clone();
    Box::new(move |success: bool| {
        recorded.borrow_mut().push((success, Vec::new()));
    })
}

/// The results of `get_size`: success and the size.
type SizeRecorded = Rc<RefCell<Vec<(bool, u64)>>>;

fn size_recorder(recorded: &SizeRecorded) -> super::GetSizeCallback {
    let recorded = recorded.clone();
    Box::new(move |success: bool, size: u64| {
        recorded.borrow_mut().push((success, size));
    })
}

#[test]
fn read_success() {
    let fixture = make_fixture();
    let expected_data = vec![1, 2, 3];
    let file = FakeFile::with_read(MediaCdmFileStatus::Success, expected_data.clone());
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture
        .adapter
        .read(FAKE_FILENAME, read_recorder(&recorded));

    assert_eq!(fixture.storage.opened(), vec![FAKE_FILENAME.to_string()]);
    assert_eq!(file.read_calls(), 1);
    assert_eq!(*recorded.borrow(), vec![(true, expected_data)]);
}

#[test]
fn read_open_failure() {
    let fixture = make_fixture();
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Failure, None);

    let recorded = recorder();
    fixture
        .adapter
        .read(FAKE_FILENAME, read_recorder(&recorded));

    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn read_read_failure() {
    let fixture = make_fixture();
    let file = FakeFile::with_read(MediaCdmFileStatus::Failure, Vec::new());
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture
        .adapter
        .read(FAKE_FILENAME, read_recorder(&recorded));

    assert_eq!(file.read_calls(), 1);
    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn write_success() {
    let fixture = make_fixture();
    let expected_data = vec![1, 2, 3];
    let file = FakeFile::with_write(MediaCdmFileStatus::Success);
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture.adapter.write(
        FAKE_FILENAME,
        expected_data.clone(),
        success_recorder(&recorded),
    );

    assert_eq!(file.writes(), vec![expected_data]);
    assert_eq!(*recorded.borrow(), vec![(true, Vec::new())]);
}

#[test]
fn write_open_failure() {
    let fixture = make_fixture();
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Failure, None);

    let recorded = recorder();
    fixture
        .adapter
        .write(FAKE_FILENAME, vec![1], success_recorder(&recorded));

    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn write_write_failure() {
    let fixture = make_fixture();
    let expected_data = vec![1, 2, 3];
    let file = FakeFile::with_write(MediaCdmFileStatus::Failure);
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture.adapter.write(
        FAKE_FILENAME,
        expected_data.clone(),
        success_recorder(&recorded),
    );

    assert_eq!(file.writes(), vec![expected_data]);
    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn exists_success() {
    let fixture = make_fixture();
    let file = FakeFile::with_read(MediaCdmFileStatus::Success, vec![1]);
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture
        .adapter
        .exists(FAKE_FILENAME, success_recorder(&recorded));

    assert_eq!(file.read_calls(), 1);
    assert_eq!(*recorded.borrow(), vec![(true, Vec::new())]);
}

#[test]
fn exists_open_failure() {
    let fixture = make_fixture();
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Failure, None);

    let recorded = recorder();
    fixture
        .adapter
        .exists(FAKE_FILENAME, success_recorder(&recorded));

    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn exists_read_failure() {
    let fixture = make_fixture();
    let file = FakeFile::with_read(MediaCdmFileStatus::Failure, Vec::new());
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture
        .adapter
        .exists(FAKE_FILENAME, success_recorder(&recorded));

    assert_eq!(file.read_calls(), 1);
    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn exists_empty_file() {
    let fixture = make_fixture();
    let file = FakeFile::with_read(MediaCdmFileStatus::Success, Vec::new());
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture
        .adapter
        .exists(FAKE_FILENAME, success_recorder(&recorded));

    assert_eq!(file.read_calls(), 1);
    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn get_size_success() {
    const FAKE_SIZE: usize = 42;
    let fixture = make_fixture();
    let file = FakeFile::with_read(MediaCdmFileStatus::Success, vec![0; FAKE_SIZE]);
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded: SizeRecorded = Rc::new(RefCell::new(Vec::new()));
    fixture
        .adapter
        .get_size(FAKE_FILENAME, size_recorder(&recorded));

    assert_eq!(file.read_calls(), 1);
    assert_eq!(*recorded.borrow(), vec![(true, FAKE_SIZE as u64)]);
}

#[test]
fn get_size_open_failure() {
    let fixture = make_fixture();
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Failure, None);

    let recorded: SizeRecorded = Rc::new(RefCell::new(Vec::new()));
    fixture
        .adapter
        .get_size(FAKE_FILENAME, size_recorder(&recorded));

    assert_eq!(*recorded.borrow(), vec![(false, 0)]);
}

#[test]
fn get_size_read_failure() {
    let fixture = make_fixture();
    let file = FakeFile::with_read(MediaCdmFileStatus::Failure, Vec::new());
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded: SizeRecorded = Rc::new(RefCell::new(Vec::new()));
    fixture
        .adapter
        .get_size(FAKE_FILENAME, size_recorder(&recorded));

    assert_eq!(file.read_calls(), 1);
    assert_eq!(*recorded.borrow(), vec![(false, 0)]);
}

#[test]
fn remove_success() {
    let fixture = make_fixture();
    let file = FakeFile::with_write(MediaCdmFileStatus::Success);
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture
        .adapter
        .remove(FAKE_FILENAME, success_recorder(&recorded));

    // Writing an empty array removes the file.
    assert_eq!(file.writes(), vec![Vec::<u8>::new()]);
    assert_eq!(*recorded.borrow(), vec![(true, Vec::new())]);
}

#[test]
fn remove_open_failure() {
    let fixture = make_fixture();
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Failure, None);

    let recorded = recorder();
    fixture
        .adapter
        .remove(FAKE_FILENAME, success_recorder(&recorded));

    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

#[test]
fn remove_write_failure() {
    let fixture = make_fixture();
    let file = FakeFile::with_write(MediaCdmFileStatus::Failure);
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    fixture
        .adapter
        .remove(FAKE_FILENAME, success_recorder(&recorded));

    assert_eq!(file.writes(), vec![Vec::<u8>::new()]);
    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}

/// A read whose open is answered after the adapter is gone. The callback is
/// dropped without running, so it gets the failure values, and the file is not
/// read. This is the default of `WrapCallbackWithDefaultInvokeIfNotRun`.
#[test]
fn read_after_adapter_is_dropped_reports_failure() {
    let fixture = make_fixture();
    fixture.storage.state.borrow_mut().deferred_opens = Some(Vec::new());
    let file = FakeFile::with_read(MediaCdmFileStatus::Success, vec![9]);
    fixture
        .storage
        .expect_open(MediaCdmStorageStatus::Success, Some(file.clone()));

    let recorded = recorder();
    let storage = fixture.storage.clone();
    fixture
        .adapter
        .read(FAKE_FILENAME, read_recorder(&recorded));
    let Fixture { adapter, .. } = fixture;
    drop(adapter);

    let held = storage
        .state
        .borrow_mut()
        .deferred_opens
        .take()
        .expect("the open was deferred");
    for open_callback in held {
        let file: Box<dyn MediaCdmFile> = Box::new(file.clone());
        open_callback(MediaCdmStorageStatus::Success, Some(file));
    }

    assert_eq!(file.read_calls(), 0);
    assert_eq!(*recorded.borrow(), vec![(false, Vec::new())]);
}
