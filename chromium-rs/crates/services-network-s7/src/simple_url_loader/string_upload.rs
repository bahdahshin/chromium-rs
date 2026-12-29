// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `StringUploadDataPipeGetter` from `simple_url_loader.cc`: streams a string
//! upload body to the network service, through a data pipe, instead of copying
//! it all at once.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, DataPipeProducer, PendingRemote, ReceiverSet};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
use net_base_s2::net_error_list::ERR_FAILED;

use crate::simple_watcher::SimpleWatcher;

use super::SimpleUrlLoaderEnvironment;

/// Upload data is written in pieces of this size, as in C++.
const WRITE_CHUNK_SIZE: usize = 32 * 1024;

/// Holds the upload string, and gives each try of the request its own data
/// pipe. Only one reader can read from the pipe at a time, so a new try closes
/// the receivers of the old ones.
pub(crate) struct StringUploadDataPipeGetter {
    receiver_set: ReceiverSet<dyn DataPipeGetter>,
    queue: TaskQueue,
    upload_string: Vec<u8>,
    upload_body_pipe: RefCell<Option<DataPipeProducer>>,
    handle_watcher: RefCell<Option<Box<dyn SimpleWatcher>>>,
    write_position: Cell<usize>,
    /// The watchers of the body pipes. Set by the environment when a read starts.
    environment: Option<Rc<dyn SimpleUrlLoaderEnvironment>>,
    self_weak: RefCell<std::rc::Weak<StringUploadDataPipeGetter>>,
}

impl StringUploadDataPipeGetter {
    /// `StringUploadDataPipeGetter(upload_string, url_loader_created_from)`.
    pub(crate) fn new(
        upload_string: Vec<u8>,
        queue: TaskQueue,
        environment: Option<Rc<dyn SimpleUrlLoaderEnvironment>>,
    ) -> Rc<Self> {
        let getter = Rc::new(Self {
            receiver_set: ReceiverSet::default(),
            queue,
            upload_string,
            upload_body_pipe: RefCell::new(None),
            handle_watcher: RefCell::new(None),
            write_position: Cell::new(0),
            environment,
            self_weak: RefCell::new(std::rc::Weak::new()),
        });
        *getter.self_weak.borrow_mut() = Rc::downgrade(&getter);
        getter
    }

    /// `GetRemoteForNewUpload()`: closes the receivers of the old tries and the
    /// old body pipe, then gives a new `DataPipeGetter` remote for this try.
    pub(crate) fn get_remote_for_new_upload(&self) -> PendingRemote<dyn DataPipeGetter> {
        // Only one reader may read at a time, so the old receivers are closed.
        self.receiver_set.clear();
        // Stop any pending reads on the old body pipe.
        self.reset_body_pipe();

        let (remote, receiver) = bindings::pipe::<dyn DataPipeGetter>(&self.queue);
        if let Some(this) = self.self_weak.borrow().upgrade() {
            self.receiver_set.add(this, receiver);
        }
        remote
    }

    /// `WriteData()`: writes the string to the body pipe as far as the pipe
    /// takes it. When the pipe is full, the watcher is armed.
    fn write_data(&self) {
        loop {
            let position = self.write_position.get();
            let remaining = self.upload_string.get(position..).unwrap_or(&[]);
            let end = remaining.len().min(WRITE_CHUNK_SIZE);
            let bytes = remaining.get(..end).unwrap_or(&[]);
            if bytes.is_empty() {
                // The upload is done. Close the body pipe and wait for the next
                // read.
                self.reset_body_pipe();
                return;
            }

            let result = {
                let pipe = self.upload_body_pipe.borrow();
                match pipe.as_ref() {
                    Some(pipe) => pipe.write(bytes),
                    None => return,
                }
            };
            match result {
                Err(bindings::DataPipeError::ShouldWait) => {
                    if let Some(watcher) = self.handle_watcher.borrow().as_ref() {
                        watcher.arm_or_notify();
                    }
                    return;
                }
                Err(bindings::DataPipeError::Closed) => {
                    // The pipe being closed is not an error here: the upload may
                    // be retried with another read.
                    self.reset_body_pipe();
                    return;
                }
                Ok(written) => {
                    self.write_position.set(position + written);
                }
            }
        }
    }

    /// `ResetBodyPipe()`: closes the body pipe and starts over from the first
    /// byte.
    fn reset_body_pipe(&self) {
        *self.handle_watcher.borrow_mut() = None;
        *self.upload_body_pipe.borrow_mut() = None;
        self.write_position.set(0);
    }

    /// `MojoReadyCallback`: the pipe became writable.
    fn mojo_ready(&self) {
        self.write_data();
    }

    /// `DataPipeGetter::Read`: starts writing the body to `pipe`.
    fn read_pipe(
        self: &Rc<Self>,
        pipe: DataPipeProducer,
        callback: Box<dyn FnOnce(Result<ByteSize, i32>)>,
    ) {
        // A new read closes the body pipe of the previous one.
        self.reset_body_pipe();
        let Some(environment) = self.environment.clone() else {
            // Without a watcher factory the body cannot be written, so the read
            // fails with a network error, and the pipe is closed.
            callback(Err(ERR_FAILED));
            return;
        };
        callback(Ok(ByteSize {
            size: self.upload_string.len() as u64,
        }));
        *self.upload_body_pipe.borrow_mut() = Some(pipe);
        let weak = Rc::downgrade(self);
        let on_ready: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(getter) = weak.upgrade() {
                getter.mojo_ready();
            }
        });
        let pipe_ref = self.upload_body_pipe.borrow();
        if let Some(pipe) = pipe_ref.as_ref() {
            let watcher = environment.watcher_factory().watch_producer(pipe, on_ready);
            drop(pipe_ref);
            *self.handle_watcher.borrow_mut() = Some(watcher);
        }
        self.write_data();
    }
}

impl DataPipeGetter for StringUploadDataPipeGetter {
    fn read(&self, pipe: DataPipeProducer, callback: Box<dyn FnOnce(Result<ByteSize, i32>)>) {
        let Some(this) = self.self_weak.borrow().upgrade() else {
            return;
        };
        this.read_pipe(pipe, callback);
    }

    fn clone(&self, receiver: bindings::PendingReceiver<dyn DataPipeGetter>) {
        if let Some(this) = self.self_weak.borrow().upgrade() {
            self.receiver_set.add(this, receiver);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Without an environment, the read is answered with a failure, not with a
    /// size that the body would never be written for.
    #[test]
    fn read_without_environment_fails_the_read() {
        let queue = TaskQueue::default();
        let getter = StringUploadDataPipeGetter::new(b"upload".to_vec(), queue, None);
        let (producer, _consumer) = bindings::data_pipe(1024);
        let reply: Rc<RefCell<Option<Result<ByteSize, i32>>>> = Rc::new(RefCell::new(None));
        let slot = reply.clone();
        getter.read(
            producer,
            Box::new(move |result| *slot.borrow_mut() = Some(result)),
        );
        assert_eq!(*reply.borrow(), Some(Err(ERR_FAILED)));
    }
}
