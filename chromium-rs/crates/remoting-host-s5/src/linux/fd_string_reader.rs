// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/fd_string_reader.{h,cc}`.
//!
//! The reader reads a file descriptor into a `String`, until the end of the
//! stream or an error. It owns the descriptor, which is closed when the reader
//! is dropped.
//!
//! The C++ waits for a pipe to become readable with
//! `base::FileDescriptorWatcher`, and reads the file on a thread pool. The
//! watcher is the [`FileDescriptorWatcher`] trait, which the caller supplies,
//! since no crate has an event loop for file descriptors. The file read is done
//! on the calling thread, and its result is posted to the task queue that the
//! caller supplies.
//!
//! Differences from the C++:
//! - The reader is an `Rc<RefCell<..>>`, since the watcher's callback refers
//!   back to it, as the C++ `WeakPtr` does.
//! - A read error carries the text of the Rust `io::Error`, not of
//!   `strerror()`.
//! - The memory map of the file is not used. The file is read with `read`.
//! - The data is returned as bytes, since a `std::string` may hold any bytes.

use std::any::Any;
use std::cell::RefCell;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::fd::OwnedFd;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;

/// `kBufferSize`: a pipe typically has a buffer of 64 KiB.
const BUFFER_SIZE: usize = 1 << 16;

/// The result of a read: the data, or an error for the log. The data is bytes,
/// since the C++ `std::string` may hold any bytes.
pub type Result = std::result::Result<Vec<u8>, Loggable>;

/// `FdStringReader::Callback`.
pub type Callback = Box<dyn FnOnce(Result)>;

/// `base::FileDescriptorWatcher`: calls a function when a file descriptor is
/// readable. The returned controller stops the watch when it is dropped.
pub trait FileDescriptorWatcher {
    fn watch_readable(&self, fd: &OwnedFd, on_readable: Box<dyn Fn()>) -> Box<dyn Any>;
}

/// `FdStringReader`.
pub struct FdStringReader {
    /// Dropped before `fd`, so the watch ends before the descriptor closes. The
    /// C++ declares `fd_` first for the same reason.
    fd_watcher: Option<Box<dyn Any>>,
    callback: Option<Callback>,
    read_data: Vec<u8>,
    /// Present for a pipe, which is read as it becomes readable. Absent for a
    /// file, which is read all at once.
    fd: Option<File>,
}

/// Reads the whole of `file` into a string, as `ReadContentsOfFile()` does.
fn read_contents_of_file(fd: OwnedFd) -> Result {
    let mut file = File::from(fd);
    let mut contents = Vec::new();
    match file.read_to_end(&mut contents) {
        Ok(_) => Ok(contents),
        Err(error) => Err(Loggable::new(
            from_here!(),
            format!("Failed to initialize MemoryMappedFile: {error}"),
        )),
    }
}

impl FdStringReader {
    /// `ReadFromPipe()`: reads a non-blocking pipe, as it becomes readable.
    pub fn read_from_pipe(
        fd: OwnedFd,
        callback: Callback,
        watcher: &dyn FileDescriptorWatcher,
    ) -> Rc<RefCell<FdStringReader>> {
        let reader = Rc::new(RefCell::new(FdStringReader {
            fd_watcher: None,
            callback: Some(callback),
            // The C++ reserves the buffer now, so that the first allocation
            // happens before the descriptor is readable.
            read_data: Vec::with_capacity(BUFFER_SIZE),
            fd: None,
        }));
        let weak: Weak<RefCell<FdStringReader>> = Rc::downgrade(&reader);
        let on_readable: Box<dyn Fn()> = Box::new(move || {
            if let Some(reader) = weak.upgrade() {
                FdStringReader::on_fd_readable(&reader);
            }
        });
        let controller = watcher.watch_readable(&fd, on_readable);
        {
            let mut this = reader.borrow_mut();
            this.fd_watcher = Some(controller);
            this.fd = Some(File::from(fd));
        }
        reader
    }

    /// `ReadFromFile()`: reads a regular file. The read is done when this is
    /// called, and the result is posted to `task_queue`, where the callback runs.
    pub fn read_from_file(
        fd: OwnedFd,
        callback: Callback,
        task_queue: &TaskQueue,
    ) -> Rc<RefCell<FdStringReader>> {
        let reader = Rc::new(RefCell::new(FdStringReader {
            fd_watcher: None,
            callback: Some(callback),
            read_data: Vec::new(),
            fd: None,
        }));
        let result = read_contents_of_file(fd);
        let weak = Rc::downgrade(&reader);
        task_queue.post(move || {
            if let Some(reader) = weak.upgrade() {
                FdStringReader::on_read_complete(&reader, result);
            }
        });
        reader
    }

    /// `OnFdReadable()`: reads as much as is available, until the read would
    /// block, the end of the stream, or an error.
    fn on_fd_readable(this: &Rc<RefCell<FdStringReader>>) {
        loop {
            let mut buffer = vec![0u8; BUFFER_SIZE];
            let read = {
                let mut me = this.borrow_mut();
                let Some(fd) = me.fd.as_mut() else {
                    return;
                };
                fd.read(&mut buffer)
            };
            match read {
                Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => {
                    // Stops the watch before the callback runs. The watch is
                    // dropped after the borrow ends, since dropping it may run code.
                    let (watch, callback) = {
                        let mut me = this.borrow_mut();
                        (me.fd_watcher.take(), me.callback.take())
                    };
                    drop(watch);
                    if let Some(callback) = callback {
                        callback(Err(Loggable::new(
                            from_here!(),
                            format!("read() failed: {error}"),
                        )));
                    }
                    return;
                }
                Ok(0) => {
                    let (watch, callback, data) = {
                        let mut me = this.borrow_mut();
                        (
                            me.fd_watcher.take(),
                            me.callback.take(),
                            std::mem::take(&mut me.read_data),
                        )
                    };
                    drop(watch);
                    if let Some(callback) = callback {
                        callback(Ok(data));
                    }
                    return;
                }
                Ok(n) => {
                    let chunk = buffer.get(..n).unwrap_or(&[]);
                    this.borrow_mut().read_data.extend_from_slice(chunk);
                }
            }
        }
    }

    /// `OnReadComplete()`.
    fn on_read_complete(this: &Rc<RefCell<FdStringReader>>, result: Result) {
        let callback = this.borrow_mut().callback.take();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io::Write;

    /// The callback that the fake watcher keeps, shared with the test.
    type ReadableSlot = Rc<RefCell<Option<Box<dyn Fn()>>>>;

    /// A watcher that the test fires: its callback is kept and called by the
    /// test, as the event loop would call it.
    struct FakeWatcher {
        slot: ReadableSlot,
    }

    impl FileDescriptorWatcher for FakeWatcher {
        fn watch_readable(&self, _fd: &OwnedFd, on_readable: Box<dyn Fn()>) -> Box<dyn Any> {
            *self.slot.borrow_mut() = Some(on_readable);
            Box::new(())
        }
    }

    #[test]
    fn pipe_is_read_until_end_of_stream() {
        let (reader_end, mut writer_end) = std::io::pipe().expect("a pipe");
        let slot: ReadableSlot = Rc::new(RefCell::new(None));
        let watcher = FakeWatcher { slot: slot.clone() };
        let result: Rc<RefCell<Option<Result>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        let reader = FdStringReader::read_from_pipe(
            OwnedFd::from(reader_end),
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
            &watcher,
        );
        writer_end.write_all(b"hello, pipe").expect("write");
        drop(writer_end);
        if let Some(on_readable) = slot.borrow().as_ref() {
            on_readable();
        }
        match result.borrow_mut().take() {
            Some(Ok(bytes)) => assert_eq!(bytes, b"hello, pipe"),
            _ => panic!("expected the data"),
        }
        assert!(reader.borrow().fd_watcher.is_none());
    }

    #[test]
    fn file_is_read_and_posted_to_the_queue() {
        let path = std::env::temp_dir().join(format!(
            "remoting-host-s5-fd-string-reader-{}",
            std::process::id()
        ));
        std::fs::write(&path, b"file contents").expect("write");
        let fd = std::fs::File::open(&path).expect("open");
        let queue = TaskQueue::default();
        let called = Rc::new(Cell::new(false));
        let seen = called.clone();
        let _reader = FdStringReader::read_from_file(
            OwnedFd::from(fd),
            Box::new(move |r| {
                assert!(matches!(r, Ok(ref bytes) if bytes == b"file contents"));
                seen.set(true);
            }),
            &queue,
        );
        // The callback does not run until the queue runs the posted task.
        assert!(!called.get());
        queue.run_until_idle();
        assert!(called.get());
        let _ = std::fs::remove_file(&path);
    }
}
