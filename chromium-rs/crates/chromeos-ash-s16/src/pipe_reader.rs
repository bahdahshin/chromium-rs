// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/common/pipe_reader.{h,cc}`.
//!
//! The C++ class reads a pipe with a `net::FileStream`, which completes reads
//! asynchronously on a task runner. Chromium's network stack is not in any
//! crate, so the stream is the trait [`FileStream`], which the caller supplies
//! through a factory. Everything else is the port of the C++ logic.

use std::cell::RefCell;
use std::os::fd::OwnedFd;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING};

/// The size of the read buffer of the C++ `PipeReader`.
const IO_BUFFER_SIZE: usize = 4096;

/// A `net::Error` code. Zero is `net::OK`.
pub type NetError = i32;

/// The part of `net::FileStream` that the pipe reader uses.
pub trait FileStream {
    /// Starts a read of up to `buffer_len` bytes.
    ///
    /// Returns `Ok(data)` when the read is done now. Empty `data` means the end
    /// of the file. Returns `Err(ERR_IO_PENDING)` when the read is pending, and
    /// then `on_complete` is called later with the result. Any other `Err` is a
    /// failure.
    fn read(
        &mut self,
        buffer_len: usize,
        on_complete: Box<dyn FnOnce(Result<Vec<u8>, NetError>)>,
    ) -> Result<Vec<u8>, NetError>;
}

/// Makes the stream that reads the read end of a pipe. The stream takes the
/// file descriptor.
pub type FileStreamFactory = Box<dyn Fn(OwnedFd, TaskQueue) -> Box<dyn FileStream>>;

/// The callback that gets the data, or `None` on an error. The data is bytes,
/// as a C++ `std::string` is.
pub type CompletionCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// The state of a `PipeReader`, which the pending reads reach through a `Weak`.
struct Inner {
    task_runner: TaskQueue,
    stream_factory: FileStreamFactory,
    callback: Option<CompletionCallback>,
    data_stream: Option<Box<dyn FileStream>>,
    data: Vec<u8>,
}

/// Collects the data of a pipe into a string. To use it: call
/// [`PipeReader::start_io`], which gives the write end of the pipe. As data is
/// read, it is collected, and when there is no more data, the callback is
/// called. Dropping the reader stops the collection.
pub struct PipeReader {
    inner: Rc<RefCell<Inner>>,
}

impl PipeReader {
    /// The constructor: `task_runner` runs the reads, and `stream_factory`
    /// makes the stream for the read end of the pipe.
    pub fn new(task_runner: TaskQueue, stream_factory: FileStreamFactory) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                task_runner,
                stream_factory,
                callback: None,
                data_stream: None,
                data: Vec::new(),
            })),
        }
    }

    /// Starts the data collection. Returns the write end of the pipe, or `None`
    /// when the pipe could not be made or an operation is already in flight.
    /// When the collection completes, `callback` gets the data, or `None` on an
    /// error. To stop the collection, drop the reader.
    ///
    /// # Panics
    ///
    /// Debug builds check that `data` is empty, as the C++ `DCHECK` does.
    pub fn start_io(&self, callback: CompletionCallback) -> Option<OwnedFd> {
        debug_assert!(self.inner.borrow().data.is_empty());
        if self.inner.borrow().callback.is_some() {
            // "There already is in-flight operation."
            return None;
        }
        // Use a pipe to collect data.
        let (read_end, write_end) = std::io::pipe().ok()?;
        let read_end = OwnedFd::from(read_end);
        let write_end = OwnedFd::from(write_end);
        // The stream takes the read end, and closes it.
        let stream = {
            let inner = self.inner.borrow();
            let task_runner = inner.task_runner.clone();
            (inner.stream_factory)(read_end, task_runner)
        };
        self.inner.borrow_mut().data_stream = Some(stream);
        // The callback is kept before the first read, so that the stream is
        // kept with it. Post an initial asynchronous read to set up the
        // collection. A synchronous result means the operation did not start.
        self.inner.borrow_mut().callback = Some(callback);
        let result = request_read(&self.inner);
        match result {
            Err(error) if error == ERR_IO_PENDING => Some(write_end),
            _ => {
                // "Unable to post initial read"
                let mut state = self.inner.borrow_mut();
                state.data_stream = None;
                state.callback = None;
                None
            }
        }
    }
}

/// `PipeReader::RequestRead`: starts a read into the stream. The stream is
/// taken out of the state while it reads, so a read that completes at once
/// does not find the state borrowed.
fn request_read(inner: &Rc<RefCell<Inner>>) -> Result<Vec<u8>, NetError> {
    let stream = inner.borrow_mut().data_stream.take();
    let Some(mut stream) = stream else {
        // C++ DCHECKs that the stream exists.
        debug_assert!(false, "RequestRead without a stream");
        return Err(ERR_FAILED);
    };
    let weak = Rc::downgrade(inner);
    let result = stream.read(
        IO_BUFFER_SIZE,
        Box::new(move |result| {
            if let Some(inner) = weak.upgrade() {
                on_read(&inner, result);
            }
        }),
    );
    // Put the stream back, unless the collection has ended.
    let mut state = inner.borrow_mut();
    if state.callback.is_some() {
        state.data_stream = Some(stream);
    }
    result
}

/// `PipeReader::OnRead`. A result that is not an error is either data, which is
/// appended before the next read, or the end of the file, which completes the
/// collection.
fn on_read(inner: &Rc<RefCell<Inner>>, result: Result<Vec<u8>, NetError>) {
    let chunk = match result {
        Err(error) => {
            // The error variant never holds `net::OK`: EOF is a success with
            // zero bytes.
            assert_ne!(error, 0, "the error of a read is not net::OK");
            // The data is dropped, the stream is reset, and the callback gets
            // nothing.
            finish(inner, None);
            return;
        }
        Ok(chunk) => chunk,
    };
    if chunk.is_empty() {
        // EOF: return the collected data.
        let data = {
            let mut state = inner.borrow_mut();
            state.data_stream = None;
            std::mem::take(&mut state.data)
        };
        finish(inner, Some(data));
        return;
    }
    inner.borrow_mut().data.extend_from_slice(&chunk);
    // Post another read.
    let read_result = request_read(inner);
    match read_result {
        // The synchronous read was not pending. C++ discards the data here and
        // reports ERR_FAILED for a positive count, and the result otherwise.
        Ok(next) if !next.is_empty() => on_read(inner, Err(ERR_FAILED)),
        Ok(next) => on_read(inner, Ok(next)),
        Err(error) if error == ERR_IO_PENDING => {}
        Err(error) => on_read(inner, Err(error)),
    }
}

/// Ends the collection: the stream is reset, and the callback gets `data`.
fn finish(inner: &Rc<RefCell<Inner>>, data: Option<Vec<u8>>) {
    let callback = {
        let mut state = inner.borrow_mut();
        state.data.clear();
        state.data_stream = None;
        state.callback.take()
    };
    if let Some(callback) = callback {
        callback(data);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::io::{Read, Write};
    use std::os::fd::OwnedFd;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use net_base_s2::net_error_list::{ERR_FAILED, ERR_IO_PENDING};

    use super::{CompletionCallback, FileStream, NetError, PipeReader};

    /// A stream that reads the pipe on the task queue. The read blocks until the
    /// writer writes or closes the pipe, which the test does on another thread.
    struct PipeStream {
        file: Rc<RefCell<std::io::PipeReader>>,
        task_runner: TaskQueue,
    }

    impl FileStream for PipeStream {
        fn read(
            &mut self,
            buffer_len: usize,
            on_complete: Box<dyn FnOnce(Result<Vec<u8>, NetError>)>,
        ) -> Result<Vec<u8>, NetError> {
            let file = self.file.clone();
            self.task_runner.post(move || {
                let result = {
                    let mut reader = file.borrow_mut();
                    let mut buffer = vec![0u8; buffer_len];
                    match reader.read(&mut buffer) {
                        Ok(count) => {
                            buffer.truncate(count);
                            Ok(buffer)
                        }
                        Err(_) => Err(ERR_FAILED),
                    }
                };
                on_complete(result);
            });
            Err(ERR_IO_PENDING)
        }
    }

    fn new_reader(task_runner: &TaskQueue) -> PipeReader {
        PipeReader::new(
            task_runner.clone(),
            Box::new(
                |fd: OwnedFd, task_runner: TaskQueue| -> Box<dyn FileStream> {
                    Box::new(PipeStream {
                        file: Rc::new(RefCell::new(std::io::PipeReader::from(fd))),
                        task_runner,
                    })
                },
            ),
        )
    }

    /// The result that a test reads: `None` until the callback runs.
    type ResultSlot = Rc<RefCell<Option<Option<Vec<u8>>>>>;

    /// The callback of a test: it stores the result for the test to read.
    fn recording_callback() -> (ResultSlot, CompletionCallback) {
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        (
            result,
            Box::new(move |data| {
                *sink.borrow_mut() = Some(data);
            }),
        )
    }

    /// Starts `reader`. Returns the write end, and the result of the callback.
    fn start(reader: &PipeReader) -> (OwnedFd, ResultSlot) {
        let (result, callback) = recording_callback();
        let Some(write_fd) = reader.start_io(callback) else {
            panic!("start_io did not start");
        };
        (write_fd, result)
    }

    /// Writes `data` to `write_fd` on another thread, then closes it, as the
    /// C++ `WriteData` does.
    fn write_data_on_thread(write_fd: OwnedFd, data: Vec<u8>) {
        std::thread::spawn(move || {
            let mut writer = std::fs::File::from(write_fd);
            let _ = writer.write_all(&data);
        });
    }

    #[test]
    fn empty() {
        let task_runner = TaskQueue::default();
        let reader = new_reader(&task_runner);
        let (write_fd, result) = start(&reader);
        drop(write_fd);
        task_runner.run_until_idle();
        assert_eq!(*result.borrow(), Some(Some(Vec::new())));
    }

    #[test]
    fn small_data() {
        const SMALL_DATA: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
        let task_runner = TaskQueue::default();
        let reader = new_reader(&task_runner);
        let (write_fd, result) = start(&reader);
        write_data_on_thread(write_fd, SMALL_DATA.to_vec());
        task_runner.run_until_idle();
        assert_eq!(*result.borrow(), Some(Some(SMALL_DATA.to_vec())));
    }

    #[test]
    fn large_data() {
        // Larger than the internal buffer, which is 4096 bytes.
        let large_data = vec![b'a'; 8192];
        let task_runner = TaskQueue::default();
        let reader = new_reader(&task_runner);
        let (write_fd, result) = start(&reader);
        write_data_on_thread(write_fd, large_data.clone());
        task_runner.run_until_idle();
        assert_eq!(*result.borrow(), Some(Some(large_data)));
    }

    #[test]
    fn cancel() {
        let task_runner = TaskQueue::default();
        let reader = new_reader(&task_runner);
        let callback: CompletionCallback = Box::new(|_| {
            // The callback must not run after the reader is deleted.
            panic!("the callback of a cancelled reader ran");
        });
        let Some(write_fd) = reader.start_io(callback) else {
            panic!("start_io did not start");
        };
        // Delete the reader before closing the write end.
        drop(reader);
        drop(write_fd);
        task_runner.run_until_idle();
    }
}
