// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sql/streaming_blob_handle.h` and `sql/streaming_blob_handle.cc`.
//!
//! The C++ class wraps a `sqlite3_blob*`. SQLite is not in this crate, so the
//! blob is a [`SqliteBlob`] that the caller supplies. The logic around the calls
//! is all here.
//!
//! The C++ `base::PassKey<sql::Database>` argument of the constructor is not
//! ported. The constructor is public, so any caller can make a handle.

use crate::sqlite_result_code::to_sqlite_result_code;
use crate::sqlite_result_code_values::SqliteResultCode;

/// The calls that the handle makes on a `sqlite3_blob`. Each returns a SQLite
/// result code, as the C functions do. `SQLITE_OK` is 0.
pub trait SqliteBlob {
    /// `sqlite3_blob_read`: reads `into.len()` bytes at `offset`.
    fn read(&mut self, offset: i32, into: &mut [u8]) -> i32;

    /// `sqlite3_blob_write`: writes `from` at `offset`.
    fn write(&mut self, offset: i32, from: &[u8]) -> i32;

    /// `sqlite3_blob_bytes`: the size of the blob in bytes.
    fn bytes(&self) -> i32;

    /// `sqlite3_blob_close`. The blob is not used after this.
    fn close(self: Box<Self>) -> i32;
}

/// The callback that runs when the blob is closed. It gets the result code and a
/// description of the call that failed. See `sql::Database::OnSqliteError()`.
pub type DoneCallback = Box<dyn FnOnce(SqliteResultCode, &str)>;

/// `sql::StreamingBlobHandle`: a blob that can be read and written in pieces.
///
/// The handle closes the blob when it is dropped. On an error it closes the
/// blob at once and runs the callback. After that, the handle cannot be used.
pub struct StreamingBlobHandle {
    /// The blob. It is `None` after it is closed, which is the state C++ calls a
    /// null `blob_handle_`.
    blob: Option<Box<dyn SqliteBlob>>,

    /// Runs when the blob is closed, either due to an error or when the handle is
    /// dropped.
    done_callback: Option<DoneCallback>,
}

/// Panics if `len` does not fit in an `int`, as `base::checked_cast` does.
fn check_fits_in_int(len: usize) {
    assert!(
        i32::try_from(len).is_ok(),
        "size {len} does not fit in an int"
    );
}

impl StreamingBlobHandle {
    /// `StreamingBlobHandle(PassKey, sqlite3_blob* blob, done_callback)`.
    ///
    /// The C++ `CHECK`s that `blob` and `done_callback` are not null. A `Box` and a
    /// function cannot be null, so those checks are not needed.
    pub fn new(blob: Box<dyn SqliteBlob>, done_callback: DoneCallback) -> Self {
        Self {
            blob: Some(blob),
            done_callback: Some(done_callback),
        }
    }

    /// The open blob. This is the `CHECK(blob_handle_)` of each method.
    ///
    /// # Panics
    ///
    /// If the blob is closed: after an error, or after the handle was moved from.
    fn open_blob(&mut self) -> &mut dyn SqliteBlob {
        match self.blob.as_deref_mut() {
            Some(blob) => blob,
            None => panic!("StreamingBlobHandle used after it was closed"),
        }
    }

    /// `Read`: reads `into.len()` bytes at `offset`. Returns false on an error.
    /// The callback has then run, and the handle cannot be used again.
    ///
    /// # Panics
    ///
    /// If the blob is closed, or if the length does not fit in an `int`.
    #[must_use]
    pub fn read(&mut self, offset: i32, into: &mut [u8]) -> bool {
        self.open_blob();
        // Early returning when zero size read case. This is because when a zero size
        // span is passed to sqlite3_blob_read(), SQLite may call memcpy() with NULL.
        // This causes UBSan failure (http://crbug.com/528258777).
        if into.is_empty() {
            return offset <= self.get_size();
        }
        check_fits_in_int(into.len());
        let result = self.open_blob().read(offset, into);
        if result != SqliteResultCode::OK.0 {
            self.close_blob_after_error(result, "-- sqlite3_blob_read()");
            // `self` could be deleted: the callback may drop its owner. So nothing
            // after this touches the handle.
            return false;
        }
        true
    }

    /// `Write`: writes `from` at `offset`. Returns false on an error. The callback
    /// has then run, and the handle cannot be used again.
    ///
    /// # Panics
    ///
    /// If the blob is closed, or if the length does not fit in an `int`.
    #[must_use]
    pub fn write(&mut self, offset: i32, from: &[u8]) -> bool {
        self.open_blob();
        check_fits_in_int(from.len());
        let result = self.open_blob().write(offset, from);
        if result != SqliteResultCode::OK.0 {
            self.close_blob_after_error(result, "-- sqlite3_blob_write()");
            // `self` could be deleted: see `read`.
            return false;
        }
        true
    }

    /// `GetSize`: the size of the blob in bytes. It is never non-positive.
    ///
    /// # Panics
    ///
    /// If the blob is closed: after an error, or after the handle was moved from.
    pub fn get_size(&mut self) -> i32 {
        self.open_blob().bytes()
    }

    /// Closes the blob after a failed `read` or `write`, and runs the callback with
    /// the error. The result of closing the blob is ignored, as in C++.
    fn close_blob_after_error(&mut self, result: i32, operation: &str) {
        if let Some(blob) = self.blob.take() {
            // C++ ignores the result of sqlite3_blob_close() here.
            let _ = blob.close();
        }
        if let Some(done_callback) = self.done_callback.take() {
            done_callback(to_sqlite_result_code(result), operation);
        }
    }

    /// `Close`: closes the blob if it is open, and runs the callback with the result
    /// of closing it.
    fn close(&mut self) {
        if let Some(blob) = self.blob.take() {
            let result = blob.close();
            if let Some(done_callback) = self.done_callback.take() {
                done_callback(to_sqlite_result_code(result), "-- sqlite3_blob_close()");
            }
        }
    }
}

impl Drop for StreamingBlobHandle {
    /// `~StreamingBlobHandle`: closes the blob if it is open.
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A blob in memory. `fail_read` and `fail_write` make the calls return the
    /// given SQLite code. Closing records the close in `log`.
    struct FakeBlob {
        data: Rc<RefCell<Vec<u8>>>,
        fail_read: Option<i32>,
        fail_write: Option<i32>,
        close_result: i32,
        log: Rc<RefCell<Vec<String>>>,
    }

    impl SqliteBlob for FakeBlob {
        fn read(&mut self, offset: i32, into: &mut [u8]) -> i32 {
            if let Some(code) = self.fail_read {
                return code;
            }
            let data = self.data.borrow();
            let Ok(start) = usize::try_from(offset) else {
                return 1;
            };
            let Some(source) = data.get(start..start + into.len()) else {
                return 1;
            };
            into.copy_from_slice(source);
            0
        }

        fn write(&mut self, offset: i32, from: &[u8]) -> i32 {
            if let Some(code) = self.fail_write {
                return code;
            }
            let mut data = self.data.borrow_mut();
            let Ok(start) = usize::try_from(offset) else {
                return 1;
            };
            let Some(target) = data.get_mut(start..start + from.len()) else {
                return 1;
            };
            target.copy_from_slice(from);
            0
        }

        fn bytes(&self) -> i32 {
            i32::try_from(self.data.borrow().len()).unwrap_or(i32::MAX)
        }

        fn close(self: Box<Self>) -> i32 {
            self.log.borrow_mut().push("closed".to_owned());
            self.close_result
        }
    }

    struct Setup {
        data: Rc<RefCell<Vec<u8>>>,
        log: Rc<RefCell<Vec<String>>>,
        calls: Rc<RefCell<Vec<(i32, String)>>>,
    }

    impl Setup {
        fn new(bytes: &[u8]) -> Self {
            Self {
                data: Rc::new(RefCell::new(bytes.to_vec())),
                log: Rc::new(RefCell::new(Vec::new())),
                calls: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn blob(&self) -> FakeBlob {
            FakeBlob {
                data: Rc::clone(&self.data),
                fail_read: None,
                fail_write: None,
                close_result: 0,
                log: Rc::clone(&self.log),
            }
        }

        fn callback(&self) -> DoneCallback {
            let calls = Rc::clone(&self.calls);
            Box::new(move |code: SqliteResultCode, operation: &str| {
                calls.borrow_mut().push((code.0, operation.to_owned()));
            })
        }
    }

    #[test]
    fn read_blob() {
        let setup = Setup::new(b"hello");
        let mut handle = StreamingBlobHandle::new(Box::new(setup.blob()), setup.callback());
        let mut into = [0u8; 3];
        assert!(handle.read(1, &mut into));
        assert_eq!(&into, b"ell");
        assert_eq!(handle.get_size(), 5);
    }

    #[test]
    fn write_blob() {
        let setup = Setup::new(b"hello");
        let mut handle = StreamingBlobHandle::new(Box::new(setup.blob()), setup.callback());
        assert!(handle.write(0, b"J"));
        assert_eq!(setup.data.borrow().as_slice(), b"Jello");
    }

    #[test]
    fn write_and_read_blob_with_same_handle() {
        let setup = Setup::new(b"hello");
        let mut handle = StreamingBlobHandle::new(Box::new(setup.blob()), setup.callback());
        assert!(handle.write(4, b"y"));
        let mut into = [0u8; 5];
        assert!(handle.read(0, &mut into));
        assert_eq!(&into, b"helly");
    }

    #[test]
    fn zero_size_read_checks_offset_only() {
        let setup = Setup::new(b"hello");
        let mut handle = StreamingBlobHandle::new(Box::new(setup.blob()), setup.callback());
        assert!(handle.read(5, &mut []));
        assert!(!handle.read(6, &mut []));
        // A zero size read does not close the blob.
        assert!(setup.log.borrow().is_empty());
    }

    #[test]
    fn dropping_the_handle_closes_the_blob_and_runs_the_callback() {
        let setup = Setup::new(b"hello");
        {
            let _handle = StreamingBlobHandle::new(Box::new(setup.blob()), setup.callback());
        }
        assert_eq!(setup.log.borrow().as_slice(), ["closed"]);
        assert_eq!(
            setup.calls.borrow().as_slice(),
            [(0, "-- sqlite3_blob_close()".to_owned())]
        );
    }

    #[test]
    fn close_reports_the_result_of_closing() {
        let setup = Setup::new(b"hello");
        let mut blob = setup.blob();
        blob.close_result = 11;
        {
            let _handle = StreamingBlobHandle::new(Box::new(blob), setup.callback());
        }
        assert_eq!(
            setup.calls.borrow().as_slice(),
            [(11, "-- sqlite3_blob_close()".to_owned())]
        );
    }

    #[test]
    fn read_error_closes_blob_and_runs_callback_once() {
        let setup = Setup::new(b"hello");
        let mut blob = setup.blob();
        blob.fail_read = Some(266);
        let mut handle = StreamingBlobHandle::new(Box::new(blob), setup.callback());
        let mut into = [0u8; 2];
        assert!(!handle.read(0, &mut into));
        assert_eq!(setup.log.borrow().as_slice(), ["closed"]);
        assert_eq!(
            setup.calls.borrow().as_slice(),
            [(266, "-- sqlite3_blob_read()".to_owned())]
        );
        // Dropping the handle after the error does not run the callback again.
        drop(handle);
        assert_eq!(setup.calls.borrow().len(), 1);
    }

    #[test]
    #[should_panic(expected = "StreamingBlobHandle used after it was closed")]
    fn read_after_error_panics() {
        let setup = Setup::new(b"hello");
        let mut blob = setup.blob();
        blob.fail_read = Some(266);
        let mut handle = StreamingBlobHandle::new(Box::new(blob), setup.callback());
        let mut into = [0u8; 2];
        assert!(!handle.read(0, &mut into));
        let _ = handle.read(0, &mut into);
    }

    #[test]
    fn write_error_closes_blob_and_runs_callback() {
        let setup = Setup::new(b"hello");
        let mut blob = setup.blob();
        blob.fail_write = Some(778);
        let mut handle = StreamingBlobHandle::new(Box::new(blob), setup.callback());
        assert!(!handle.write(0, b"J"));
        assert_eq!(
            setup.calls.borrow().as_slice(),
            [(778, "-- sqlite3_blob_write()".to_owned())]
        );
    }

    #[test]
    fn moved_handle_closes_blob_once() {
        let setup = Setup::new(b"hello");
        let handle = StreamingBlobHandle::new(Box::new(setup.blob()), setup.callback());
        let moved = handle;
        assert!(setup.calls.borrow().is_empty());
        drop(moved);
        assert_eq!(setup.calls.borrow().len(), 1);
    }

    #[test]
    fn assigning_closes_the_old_blob() {
        let first = Setup::new(b"first");
        let second = Setup::new(b"second");
        let mut handle = StreamingBlobHandle::new(Box::new(first.blob()), first.callback());
        assert_eq!(handle.get_size(), 5);
        handle = StreamingBlobHandle::new(Box::new(second.blob()), second.callback());
        // The old blob was closed by the assignment, and the new one is open.
        assert_eq!(first.calls.borrow().len(), 1);
        assert!(second.calls.borrow().is_empty());
        assert_eq!(handle.get_size(), 6);
    }

    #[test]
    #[should_panic(expected = "does not fit in an int")]
    fn length_that_does_not_fit_panics() {
        check_fits_in_int(usize::MAX);
    }
}
