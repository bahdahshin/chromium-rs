// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/components/cdm_factory_daemon/cdm_storage_adapter.h` and
//! `.cc`.
//!
//! [`CdmStorageAdapter`] adapts the daemon's [`CdmStorage`] interface, whose
//! methods are all synchronous, to the browser's [`MediaCdmStorage`] and
//! [`MediaCdmFile`] interfaces. The browser interfaces, the daemon interface
//! and the frame interfaces are not generated in `chromium-mojom`, so they are
//! the traits of this module. The mojo bindings (the receiver that makes the
//! adapter a pipe endpoint, and the associated remotes) belong to the caller:
//! the caller calls the adapter through the [`CdmStorage`] trait.
//!
//! ## Differences from the C++
//!
//! - The frame interfaces are passed as `&dyn FrameInterfaceFactory`, so the
//!   `CHECK` on a null pointer is not needed.
//! - `MediaCdmStorage::open` is called with a callback. A success status
//!   without a file is reported as a failure. The C++ binds a null remote and
//!   then calls it.
//! - A callback that is dropped before it runs (because the adapter is gone,
//!   or the browser drops it) runs with the failure values, as
//!   `mojo::WrapCallbackWithDefaultInvokeIfNotRun` does.
//! - `LOG` and `DVLOG` calls are not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// `media::mojom::CdmStorage::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCdmStorageStatus {
    /// `kSuccess`: the file was opened.
    Success,
    /// `kInUse`: the file is already open by another client.
    InUse,
    /// `kFailure`: the file could not be opened.
    Failure,
}

/// `media::mojom::CdmFile::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCdmFileStatus {
    /// `kSuccess`.
    Success,
    /// `kFailure`.
    Failure,
}

/// The callback of [`MediaCdmStorage::open`]. The file is `None` on failure.
pub type MediaCdmOpenCallback =
    Box<dyn FnOnce(MediaCdmStorageStatus, Option<Box<dyn MediaCdmFile>>)>;

/// The callback of [`MediaCdmFile::read`].
pub type MediaCdmReadCallback = Box<dyn FnOnce(MediaCdmFileStatus, Vec<u8>)>;

/// The callback of [`MediaCdmFile::write`].
pub type MediaCdmWriteCallback = Box<dyn FnOnce(MediaCdmFileStatus)>;

/// `media::mojom::CdmStorage`: the browser side that the adapter calls.
pub trait MediaCdmStorage {
    /// `Open(string file_name) => (Status status, CdmFile? cdm_file)`.
    fn open(&self, file_name: &str, callback: MediaCdmOpenCallback);
}

/// `media::mojom::CdmFile`: an open file of the browser side.
pub trait MediaCdmFile {
    /// `Read() => (Status status, array<uint8> data)`.
    fn read(&self, callback: MediaCdmReadCallback);

    /// `Write(array<uint8> data) => (Status status)`.
    fn write(&self, data: Vec<u8>, callback: MediaCdmWriteCallback);
}

/// `media::mojom::FrameInterfaceFactory`, as far as the adapter uses it.
pub trait FrameInterfaceFactory {
    /// `CreateCdmStorage`: the storage of the frame.
    fn create_cdm_storage(&self) -> Box<dyn MediaCdmStorage>;
}

/// The callback of [`CdmStorage::read`]: success and the contents.
pub type ReadCallback = Box<dyn FnOnce(bool, Vec<u8>)>;

/// The callback of [`CdmStorage::write`], of [`CdmStorage::remove`], and of
/// the success of [`CdmStorage::exists`] and [`CdmStorage::get_size`]: success.
pub type SuccessCallback = Box<dyn FnOnce(bool)>;

/// The callback of [`CdmStorage::get_size`]: success and the size.
pub type GetSizeCallback = Box<dyn FnOnce(bool, u64)>;

/// `chromeos::cdm::mojom::CdmStorage`: the daemon's interface, which the
/// adapter implements. Every method is synchronous in the mojom, so two calls
/// never overlap.
pub trait CdmStorage {
    /// `Read`: success and the contents of the file.
    fn read(&self, file_name: &str, callback: ReadCallback);

    /// `Write`: creates or overwrites the file with `data`.
    fn write(&self, file_name: &str, data: Vec<u8>, callback: SuccessCallback);

    /// `Exists`: true if the file is non-empty.
    fn exists(&self, file_name: &str, callback: SuccessCallback);

    /// `GetSize`: success and the size of the file.
    fn get_size(&self, file_name: &str, callback: GetSizeCallback);

    /// `Remove`: removes the file, by writing an empty array to it.
    fn remove(&self, file_name: &str, callback: SuccessCallback);
}

/// `mojo::WrapCallbackWithDefaultInvokeIfNotRun` for a [`ReadCallback`].
struct ReadCallbackGuard {
    callback: Option<ReadCallback>,
}

impl ReadCallbackGuard {
    fn new(callback: ReadCallback) -> Self {
        Self {
            callback: Some(callback),
        }
    }

    fn run(mut self, success: bool, data: Vec<u8>) {
        if let Some(callback) = self.callback.take() {
            callback(success, data);
        }
    }
}

impl Drop for ReadCallbackGuard {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(false, Vec::new());
        }
    }
}

/// `mojo::WrapCallbackWithDefaultInvokeIfNotRun` for a [`SuccessCallback`].
struct SuccessCallbackGuard {
    callback: Option<SuccessCallback>,
}

impl SuccessCallbackGuard {
    fn new(callback: SuccessCallback) -> Self {
        Self {
            callback: Some(callback),
        }
    }

    fn run(mut self, success: bool) {
        if let Some(callback) = self.callback.take() {
            callback(success);
        }
    }
}

impl Drop for SuccessCallbackGuard {
    fn drop(&mut self) {
        if let Some(callback) = self.callback.take() {
            callback(false);
        }
    }
}

/// The state that the adapter and the callbacks of the browser share. The
/// callbacks hold a `Weak` pointer to it, as the C++ `WeakPtrFactory` does.
struct Shared {
    cdm_storage_remote: Box<dyn MediaCdmStorage>,
    /// The file that is open, if any. It is released when the file is closed,
    /// so that the browser can tell that it is no longer used.
    cdm_file: RefCell<Option<Rc<dyn MediaCdmFile>>>,
}

/// `chromeos::CdmStorageAdapter`.
pub struct CdmStorageAdapter {
    shared: Rc<Shared>,
}

impl CdmStorageAdapter {
    /// Creates the adapter, with the storage that `frame_interfaces` creates.
    pub fn new(frame_interfaces: &dyn FrameInterfaceFactory) -> Self {
        Self {
            shared: Rc::new(Shared {
                cdm_storage_remote: frame_interfaces.create_cdm_storage(),
                cdm_file: RefCell::new(None),
            }),
        }
    }
}

impl CdmStorage for CdmStorageAdapter {
    /// `Read`.
    ///
    /// # Panics
    ///
    /// Panics if a file is already open (`CHECK(!cdm_file_)`).
    fn read(&self, file_name: &str, callback: ReadCallback) {
        assert!(self.shared.cdm_file.borrow().is_none());
        let callback = ReadCallbackGuard::new(callback);
        let weak = Rc::downgrade(&self.shared);
        self.shared.cdm_storage_remote.open(
            file_name,
            Box::new(move |status, cdm_file| {
                on_open_for_read(&weak, callback, status, cdm_file);
            }),
        );
    }

    /// `Write`.
    ///
    /// # Panics
    ///
    /// Panics if a file is already open (`CHECK(!cdm_file_)`).
    fn write(&self, file_name: &str, data: Vec<u8>, callback: SuccessCallback) {
        assert!(self.shared.cdm_file.borrow().is_none());
        let callback = SuccessCallbackGuard::new(callback);
        let weak = Rc::downgrade(&self.shared);
        self.shared.cdm_storage_remote.open(
            file_name,
            Box::new(move |status, cdm_file| {
                on_open_for_write(&weak, data, callback, status, cdm_file);
            }),
        );
    }

    /// `Exists`: reads the file, and it exists if it is non-empty.
    fn exists(&self, file_name: &str, callback: SuccessCallback) {
        self.read(
            file_name,
            Box::new(move |success: bool, data: Vec<u8>| {
                callback(success && !data.is_empty());
            }),
        );
    }

    /// `GetSize`: reads the file, and its size is the length of the contents.
    fn get_size(&self, file_name: &str, callback: GetSizeCallback) {
        self.read(
            file_name,
            Box::new(move |success: bool, data: Vec<u8>| {
                callback(success, data.len() as u64);
            }),
        );
    }

    /// `Remove`: writes an empty array.
    fn remove(&self, file_name: &str, callback: SuccessCallback) {
        self.write(file_name, Vec::new(), callback);
    }
}

/// `OnOpenForRead`.
fn on_open_for_read(
    weak: &Weak<Shared>,
    callback: ReadCallbackGuard,
    status: MediaCdmStorageStatus,
    cdm_file: Option<Box<dyn MediaCdmFile>>,
) {
    // The callback is dropped if the adapter is gone, and then runs with the
    // failure values.
    let Some(shared) = weak.upgrade() else {
        return;
    };
    let cdm_file = match (status, cdm_file) {
        (MediaCdmStorageStatus::Success, Some(cdm_file)) => cdm_file,
        _ => {
            callback.run(false, Vec::new());
            return;
        }
    };
    let cdm_file: Rc<dyn MediaCdmFile> = Rc::from(cdm_file);
    *shared.cdm_file.borrow_mut() = Some(cdm_file.clone());
    let weak = weak.clone();
    cdm_file.read(Box::new(move |status, data| {
        on_read_complete(&weak, callback, status, data);
    }));
}

/// `OnReadComplete`.
fn on_read_complete(
    weak: &Weak<Shared>,
    callback: ReadCallbackGuard,
    status: MediaCdmFileStatus,
    data: Vec<u8>,
) {
    let Some(shared) = weak.upgrade() else {
        return;
    };
    // The file is released before the callback runs. The borrow ends first,
    // since the file may call back when it is dropped.
    let released = shared.cdm_file.borrow_mut().take();
    drop(released);
    if status != MediaCdmFileStatus::Success {
        callback.run(false, Vec::new());
        return;
    }
    callback.run(true, data);
}

/// `OnOpenForWrite`.
fn on_open_for_write(
    weak: &Weak<Shared>,
    data: Vec<u8>,
    callback: SuccessCallbackGuard,
    status: MediaCdmStorageStatus,
    cdm_file: Option<Box<dyn MediaCdmFile>>,
) {
    let Some(shared) = weak.upgrade() else {
        return;
    };
    let cdm_file = match (status, cdm_file) {
        (MediaCdmStorageStatus::Success, Some(cdm_file)) => cdm_file,
        _ => {
            callback.run(false);
            return;
        }
    };
    let cdm_file: Rc<dyn MediaCdmFile> = Rc::from(cdm_file);
    *shared.cdm_file.borrow_mut() = Some(cdm_file.clone());
    let weak = weak.clone();
    cdm_file.write(
        data,
        Box::new(move |status| {
            on_write_complete(&weak, callback, status);
        }),
    );
}

/// `OnWriteComplete`.
fn on_write_complete(
    weak: &Weak<Shared>,
    callback: SuccessCallbackGuard,
    status: MediaCdmFileStatus,
) {
    let Some(shared) = weak.upgrade() else {
        return;
    };
    let released = shared.cdm_file.borrow_mut().take();
    drop(released);
    callback.run(status == MediaCdmFileStatus::Success);
}

#[cfg(test)]
mod tests;
