// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/fd_string_writer.{h,cc}`.
//!
//! `base::FileDescriptorWatcher` is in no crate. The watch is the trait
//! [`FileDescriptorWatcher`], which the caller supplies. The C++ `write()` call
//! on the raw descriptor is done through `std::fs::File`, which owns the
//! descriptor.

use std::cell::RefCell;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::rc::Rc;

use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;

/// `FdStringWriter::Callback`: runs once, with the result of the write.
pub type Callback = Box<dyn FnOnce(Result<(), Loggable>)>;

/// The watch of one file descriptor, `base::FileDescriptorWatcher::Controller`.
/// The watch lasts until the controller is dropped. The controller may be
/// dropped from inside the callback that it runs.
pub trait FileDescriptorController {}

/// `base::FileDescriptorWatcher`: runs a callback when a descriptor can be
/// written.
pub trait FileDescriptorWatcher {
    /// Runs `callback` each time `fd` is writable, until the returned
    /// controller is dropped.
    fn watch_writable(
        &self,
        fd: RawFd,
        callback: Box<dyn FnMut()>,
    ) -> Box<dyn FileDescriptorController>;
}

struct State {
    // Declared first, so that the watch is dropped before the file, as in the
    // C++ class, where `fd_watcher_` is destroyed before `fd_`.
    watch: Option<Box<dyn FileDescriptorController>>,
    file: File,
    callback: Option<Callback>,
    data: Vec<u8>,
    // The write position in `data`. Everything before it has been written.
    position: usize,
}

/// Writes a string asynchronously to a file descriptor. The writer owns the
/// descriptor, which is closed when the writer is dropped.
pub struct FdStringWriter {
    state: Rc<RefCell<State>>,
}

impl FdStringWriter {
    /// `FdStringWriter::Write`. Starts writing `data` to `fd` when `watcher`
    /// reports it writable. `callback` runs once, when all data is written or
    /// the write fails. It does not run if the writer is dropped first.
    pub fn write(
        watcher: &dyn FileDescriptorWatcher,
        data: Vec<u8>,
        fd: OwnedFd,
        callback: Callback,
    ) -> Self {
        let state = Rc::new(RefCell::new(State {
            watch: None,
            file: File::from(fd),
            callback: Some(callback),
            data,
            position: 0,
        }));
        let raw_fd = state.borrow().file.as_raw_fd();
        // The watch holds a weak reference, so that it does not keep the
        // writer alive.
        let weak = Rc::downgrade(&state);
        let watch = watcher.watch_writable(
            raw_fd,
            Box::new(move || {
                if let Some(state) = weak.upgrade() {
                    on_fd_writable(&state);
                }
            }),
        );
        state.borrow_mut().watch = Some(watch);
        Self { state }
    }

    /// Whether the write is still in progress. It is false once `callback` has
    /// run. The C++ class has no such method, so that the writer's state is
    /// visible to the tests.
    pub fn is_writing(&self) -> bool {
        self.state.borrow().callback.is_some()
    }
}

/// `FdStringWriter::OnFdWritable`.
fn on_fd_writable(state: &Rc<RefCell<State>>) {
    loop {
        // The outcome is decided while the state is borrowed. The callback runs
        // after the borrow ends, because it may use this writer again.
        let outcome = {
            let mut guard = state.borrow_mut();
            let st = &mut *guard;
            if st.position >= st.data.len() {
                // All data was written. Reset the watcher, so that no more
                // callbacks occur.
                st.watch = None;
                Some(Ok(()))
            } else {
                let remaining = &st.data[st.position..];
                match st.file.write(remaining) {
                    // POSIX write() does not return 0 for data, so this retries
                    // as the C++ loop does.
                    Ok(0) => None,
                    Ok(written) => {
                        // write() never writes more than it was asked to.
                        // # Panics
                        // Panics if the write reports more bytes than it was
                        // given, as the C++ CHECK_LE does.
                        assert!(written <= remaining.len(), "write() wrote too many bytes");
                        st.position += written;
                        None
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => None,
                    // Write was blocked. This runs again when the descriptor is
                    // writable.
                    Err(error) if error.kind() == ErrorKind::WouldBlock => return,
                    Err(error) => {
                        // A permanent write error. Reset the watcher, so that no
                        // more callbacks occur.
                        st.watch = None;
                        Some(Err(Loggable::new(
                            from_here!(),
                            format!("write() failed: {error}"),
                        )))
                    }
                }
            }
        };
        if let Some(result) = outcome {
            let callback = state.borrow_mut().callback.take();
            if let Some(callback) = callback {
                callback(result);
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Calls the callback at once, as if the descriptor were always writable.
    struct AlwaysWritable;

    struct Controller;
    impl FileDescriptorController for Controller {}

    impl FileDescriptorWatcher for AlwaysWritable {
        fn watch_writable(
            &self,
            _fd: RawFd,
            mut callback: Box<dyn FnMut()>,
        ) -> Box<dyn FileDescriptorController> {
            callback();
            Box::new(Controller)
        }
    }

    #[test]
    fn writes_all_data_then_reports_success() {
        let (mut reader, writer) = std::io::pipe().expect("pipe");
        let fd = OwnedFd::from(writer);
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        let _writer = FdStringWriter::write(
            &AlwaysWritable,
            b"hello world".to_vec(),
            fd,
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
        );
        // The writer owns the descriptor and closes it on drop, so the reader
        // sees the end of the data once the writer is dropped.
        assert!(matches!(*result.borrow(), Some(Ok(()))));
        assert!(!_writer.is_writing());
        drop(_writer);
        let mut text = String::new();
        assert!(reader.read_to_string(&mut text).is_ok());
        assert_eq!(text, "hello world");
    }

    #[test]
    fn empty_string_reports_success_at_once() {
        let (_reader, writer) = std::io::pipe().expect("pipe");
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        let _writer = FdStringWriter::write(
            &AlwaysWritable,
            Vec::new(),
            OwnedFd::from(writer),
            Box::new(move |value| *sink.borrow_mut() = Some(value)),
        );
        assert!(matches!(*result.borrow(), Some(Ok(()))));
    }
}
