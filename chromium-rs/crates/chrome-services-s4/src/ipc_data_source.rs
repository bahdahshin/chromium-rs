// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/media_gallery_util/ipc_data_source.{h,cc}`.
//!
//! `IPCDataSource` gives the metadata parser the bytes of a file that the
//! browser process holds. Each read asks the browser for a range through the
//! `MediaDataSource` interface and copies the reply into the caller's buffer.

use std::cell::RefCell;
use std::cmp::min;
use std::rc::Rc;

use media_base_s6::data_source::{ReadCb, READ_ERROR};

use crate::TaskRunner;

/// The Mojo interface `chrome.mojom.MediaDataSource`
/// (components/media_gallery_util/public/mojom/media_parser.mojom). It is not
/// in `chromium-mojom`, so the one call the source makes is a trait here.
pub trait MediaDataSource {
    /// `Read(int64 position, int64 length) => (array<uint8> data)`. The reply
    /// is passed to `callback`, which may run later.
    fn read(&self, position: i64, length: i64, callback: Box<dyn FnOnce(Vec<u8>)>);
}

/// The caller's destination buffer. The C++ code takes a `base::span` that
/// stays valid until the callback runs. A safe Rust port cannot keep a
/// `&mut [u8]` across an asynchronous reply, so the buffer is shared: the
/// caller keeps one clone and reads it after the callback.
pub type SharedBuffer = Rc<RefCell<Vec<u8>>>;

/// Gives the metadata parser blob data from the browser process.
///
/// The C++ class may be used as a `media::DataSource` on a thread other than
/// the utility thread. This port is single-threaded: the type is not `Send`.
pub struct IpcDataSource {
    media_data_source: Rc<dyn MediaDataSource>,
    total_size: i64,
    utility_task_runner: Rc<dyn TaskRunner>,
}

impl IpcDataSource {
    /// Creates a source for a file of `total_size` bytes. The C++ constructor
    /// takes the current thread's task runner. Here the caller passes that
    /// runner in as `utility_task_runner`.
    pub fn new(
        media_data_source: Rc<dyn MediaDataSource>,
        total_size: i64,
        utility_task_runner: Rc<dyn TaskRunner>,
    ) -> Self {
        Self {
            media_data_source,
            total_size,
            utility_task_runner,
        }
    }

    /// `media::DataSource::Stop`. Nothing is held that must be released.
    pub fn stop(&self) {}

    /// `media::DataSource::Abort`. Nothing is in flight that can be aborted.
    pub fn abort(&self) {}

    /// `media::DataSource::Read`. The request is posted to the utility task
    /// runner. There `read_media_data` asks the browser for the bytes and
    /// copies the reply into `destination`. `callback` then gets the number
    /// of bytes that the reply holds, or [`READ_ERROR`].
    pub fn read(&self, position: i64, destination: SharedBuffer, callback: ReadCb) {
        let source = Rc::clone(&self.media_data_source);
        let total_size = self.total_size;
        self.utility_task_runner.post_task(Box::new(move || {
            read_media_data(source.as_ref(), total_size, destination, callback, position);
        }));
    }

    /// `media::DataSource::GetSize`. The C++ method returns a bool and writes
    /// the size to an out parameter. Here `Some` is the true case.
    pub fn get_size(&self) -> Option<i64> {
        Some(self.total_size)
    }

    /// `media::DataSource::IsStreaming`. The file is never streamed.
    pub fn is_streaming(&self) -> bool {
        false
    }

    /// `media::DataSource::SetBitrate`. The bitrate is not used.
    pub fn set_bitrate(&self, bitrate: i32) {
        let _ = bitrate;
    }

    /// `media::DataSource::PassedTimingAllowOriginCheck`. The Mojo channel
    /// does not support the check yet, so this returns false.
    pub fn passed_timing_allow_origin_check(&self) -> bool {
        false
    }

    /// `media::DataSource::WouldTaintOrigin`. The Mojo channel does not
    /// support the check yet, so this returns true.
    pub fn would_taint_origin(&self) -> bool {
        true
    }
}

/// `IPCDataSource::ReadMediaData`. It runs on the utility thread.
///
/// Position and size are capped within the file. The request asks for at most
/// as many bytes as the destination holds.
///
/// # Panics
///
/// Panics if `total_size` or `position` is negative. This is the C++ CHECK.
/// Both values come from the caller of this source, not from the browser.
fn read_media_data(
    source: &dyn MediaDataSource,
    total_size: i64,
    destination: SharedBuffer,
    callback: ReadCb,
    position: i64,
) {
    assert!(total_size >= 0, "total_size must not be negative");
    assert!(position >= 0, "position must not be negative");

    // Cap position and size within bounds.
    let position = min(position, total_size);
    let destination_len = i64::try_from(destination.borrow().len()).unwrap_or(i64::MAX);
    let clamped_size = min(destination_len, total_size - position);

    source.read(
        position,
        clamped_size,
        Box::new(move |data: Vec<u8>| read_done(&destination, callback, &data)),
    );
}

/// `IPCDataSource::ReadDone`. It runs on the utility thread when the reply
/// arrives.
///
/// The reply is copied into the front of the destination. The callback gets
/// the reply's size. A reply that is larger than the destination is refused:
/// the port reports [`READ_ERROR`] and copies nothing. The C++ calls
/// `copy_prefix_from` there, which requires the reply to fit.
fn read_done(destination: &SharedBuffer, callback: ReadCb, data: &[u8]) {
    let copied = {
        let mut destination = destination.borrow_mut();
        if data.len() > destination.len() {
            None
        } else {
            let n = data.len();
            destination[..n].copy_from_slice(&data[..n]);
            Some(n)
        }
    };
    match copied {
        // `data.size()` is an `int` in C++, so the cast truncates the same way.
        Some(n) => callback(n as i32),
        None => callback(READ_ERROR),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A browser that holds `file` and answers reads from it. It records the
    /// requests it gets.
    struct FakeSource {
        file: Vec<u8>,
        requests: RefCell<Vec<(i64, i64)>>,
    }

    impl MediaDataSource for FakeSource {
        fn read(&self, position: i64, length: i64, callback: Box<dyn FnOnce(Vec<u8>)>) {
            self.requests.borrow_mut().push((position, length));
            let start = usize::try_from(position).unwrap_or(0);
            let end = usize::try_from(position + length).unwrap_or(0);
            callback(self.file.get(start..end).unwrap_or(&[]).to_vec());
        }
    }

    /// A utility thread that runs posted tasks only when the test asks.
    #[derive(Default)]
    struct FakeRunner {
        tasks: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl TaskRunner for FakeRunner {
        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push(task);
        }
    }

    impl FakeRunner {
        fn run_all(&self) {
            loop {
                let next = self.tasks.borrow_mut().pop();
                match next {
                    Some(task) => task(),
                    None => break,
                }
            }
        }
    }

    fn make(file: Vec<u8>) -> (IpcDataSource, Rc<FakeSource>, Rc<FakeRunner>) {
        let total = i64::try_from(file.len()).unwrap_or(i64::MAX);
        let source = Rc::new(FakeSource {
            file,
            requests: RefCell::new(Vec::new()),
        });
        let runner = Rc::new(FakeRunner::default());
        let data_source = IpcDataSource::new(source.clone(), total, runner.clone());
        (data_source, source, runner)
    }

    #[test]
    fn get_size_reports_total_size() {
        let (data_source, _, _) = make(vec![0; 10]);
        assert_eq!(data_source.get_size(), Some(10));
    }

    #[test]
    fn fixed_answers() {
        let (data_source, _, _) = make(vec![]);
        assert!(!data_source.is_streaming());
        assert!(!data_source.passed_timing_allow_origin_check());
        assert!(data_source.would_taint_origin());
        data_source.set_bitrate(128);
        data_source.stop();
        data_source.abort();
    }

    #[test]
    fn read_copies_bytes_into_destination() {
        let (data_source, source, runner) = make(vec![1, 2, 3, 4, 5, 6, 7, 8]);
        let destination: SharedBuffer = Rc::new(RefCell::new(vec![0; 3]));
        let result = Rc::new(RefCell::new(None));
        let result_in = Rc::clone(&result);
        data_source.read(
            2,
            Rc::clone(&destination),
            Box::new(move |n| *result_in.borrow_mut() = Some(n)),
        );
        // The request is only posted, so nothing is sent yet.
        assert!(source.requests.borrow().is_empty());
        runner.run_all();
        assert_eq!(*source.requests.borrow(), vec![(2, 3)]);
        assert_eq!(*result.borrow(), Some(3));
        assert_eq!(*destination.borrow(), vec![3, 4, 5]);
    }

    #[test]
    fn read_is_capped_at_end_of_file() {
        let (data_source, source, runner) = make(vec![1, 2, 3, 4]);
        let destination: SharedBuffer = Rc::new(RefCell::new(vec![0; 10]));
        let result = Rc::new(RefCell::new(None));
        let result_in = Rc::clone(&result);
        data_source.read(
            2,
            Rc::clone(&destination),
            Box::new(move |n| *result_in.borrow_mut() = Some(n)),
        );
        runner.run_all();
        assert_eq!(*source.requests.borrow(), vec![(2, 2)]);
        assert_eq!(*result.borrow(), Some(2));
        assert_eq!(&destination.borrow()[..2], &[3, 4]);
        assert_eq!(&destination.borrow()[2..], &[0; 8]);
    }

    #[test]
    fn position_past_end_is_capped_to_end() {
        let (data_source, source, runner) = make(vec![1, 2, 3, 4]);
        let destination: SharedBuffer = Rc::new(RefCell::new(vec![9; 2]));
        let result = Rc::new(RefCell::new(None));
        let result_in = Rc::clone(&result);
        data_source.read(
            100,
            Rc::clone(&destination),
            Box::new(move |n| *result_in.borrow_mut() = Some(n)),
        );
        runner.run_all();
        assert_eq!(*source.requests.borrow(), vec![(4, 0)]);
        assert_eq!(*result.borrow(), Some(0));
        assert_eq!(*destination.borrow(), vec![9, 9]);
    }

    #[test]
    fn oversized_reply_reports_read_error_and_copies_nothing() {
        struct Oversized;
        impl MediaDataSource for Oversized {
            fn read(&self, _position: i64, _length: i64, callback: Box<dyn FnOnce(Vec<u8>)>) {
                callback(vec![7; 5]);
            }
        }
        let runner = Rc::new(FakeRunner::default());
        let data_source = IpcDataSource::new(Rc::new(Oversized), 10, runner.clone());
        let destination: SharedBuffer = Rc::new(RefCell::new(vec![0; 2]));
        let result = Rc::new(RefCell::new(None));
        let result_in = Rc::clone(&result);
        data_source.read(
            0,
            Rc::clone(&destination),
            Box::new(move |n| *result_in.borrow_mut() = Some(n)),
        );
        runner.run_all();
        assert_eq!(*result.borrow(), Some(READ_ERROR));
        assert_eq!(*destination.borrow(), vec![0, 0]);
    }

    #[test]
    fn short_reply_copies_prefix_and_reports_its_size() {
        struct Short;
        impl MediaDataSource for Short {
            fn read(&self, _position: i64, _length: i64, callback: Box<dyn FnOnce(Vec<u8>)>) {
                callback(vec![5]);
            }
        }
        let runner = Rc::new(FakeRunner::default());
        let data_source = IpcDataSource::new(Rc::new(Short), 10, runner.clone());
        let destination: SharedBuffer = Rc::new(RefCell::new(vec![0; 4]));
        let result = Rc::new(RefCell::new(None));
        let result_in = Rc::clone(&result);
        data_source.read(
            0,
            Rc::clone(&destination),
            Box::new(move |n| *result_in.borrow_mut() = Some(n)),
        );
        runner.run_all();
        assert_eq!(*result.borrow(), Some(1));
        assert_eq!(*destination.borrow(), vec![5, 0, 0, 0]);
    }
}
