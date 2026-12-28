// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/blob/blob_handle.{h,cc}`.
//!
//! [`BlobHandle`] holds the mojo remote of a `blink.mojom.Blob`, and clones it.
//! The C++ class is reference counted. Here the owner keeps it in an `Rc`.
//!
//! The C++ `get()`, `operator->` and `operator*` return the interface itself,
//! so that the caller can call it at once. A `Remote` of this crate does not
//! hand out a reference, so the calls are made with [`BlobHandle::call`], which
//! posts them to the task queue. The C++ `Clone()` sends its call at once too,
//! and this port posts it.
//!
//! `mojo::Remote::is_bound()` is true for a remote that has a pipe. The `Remote`
//! of this crate reports whether the other end is still open, which is what
//! [`BlobHandle::is_bound`] returns.
//!
//! Creating a pipe needs the task queue, which the C++ gets from the current
//! sequence. It is passed to [`BlobHandle::new`].

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingRemote, Remote};
use chromium_mojom::third_party::blink::public::mojom::blob::blob::Blob;

/// `storage::BlobHandle`.
pub struct BlobHandle {
    task_queue: TaskQueue,
    /// `blob_`.
    blob: Remote<dyn Blob>,
}

impl BlobHandle {
    /// The constructor. `blob` must be bound to a blob, as the C++ `DCHECK`s.
    pub fn new(task_queue: TaskQueue, blob: PendingRemote<dyn Blob>) -> Self {
        Self {
            task_queue,
            blob: blob.bind(),
        }
    }

    /// `is_bound()`: whether the other end of the blob pipe is still open.
    pub fn is_bound(&self) -> bool {
        self.blob.is_connected()
    }

    /// Makes a call on the blob, as `blob->...` does in C++. The call is posted
    /// to the task queue, and nothing happens if the blob pipe is closed.
    pub fn call(&self, call: impl FnOnce(&dyn Blob) + 'static) {
        self.blob.call(move |blob| call(blob));
    }

    /// `Clone()`: returns a new remote for the same blob. The blob is asked to
    /// bind the other end of the new pipe.
    pub fn clone_blob(&self) -> PendingRemote<dyn Blob> {
        let (remote, receiver) = bindings::pipe::<dyn Blob>(&self.task_queue);
        self.blob.call(move |blob| blob.clone(receiver));
        remote
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::Time;
    use chromium_mojom::bindings::{self, PendingReceiver, Receiver};
    use chromium_mojom::services::network::public::mojom::data_pipe_getter::DataPipeGetter;
    use chromium_mojom::third_party::blink::public::mojom::blob::blob::{
        Blob, BlobMetadata, BlobReaderClient,
    };

    use super::BlobHandle;

    /// The blob that the tests serve: it counts the clones that it is asked for.
    #[derive(Default)]
    struct FakeBlob {
        clones: Cell<usize>,
        // The receivers of the clones, kept alive so that their pipes stay open.
        clone_receivers: RefCell<Vec<PendingReceiver<dyn Blob>>>,
    }

    impl Blob for FakeBlob {
        fn clone(&self, blob: PendingReceiver<dyn Blob>) {
            self.clones.set(self.clones.get() + 1);
            self.clone_receivers.borrow_mut().push(blob);
        }

        fn as_data_pipe_getter(&self, _data_pipe_getter: PendingReceiver<dyn DataPipeGetter>) {}

        fn read_all(
            &self,
            _pipe: bindings::DataPipeProducer,
            _client: Option<bindings::PendingRemote<dyn BlobReaderClient>>,
        ) {
        }

        fn read_range(
            &self,
            _offset: u64,
            _length: u64,
            _pipe: bindings::DataPipeProducer,
            _client: Option<bindings::PendingRemote<dyn BlobReaderClient>>,
        ) {
        }

        fn get_metadata(&self, callback: Box<dyn FnOnce(Option<BlobMetadata>)>) {
            callback(Some(BlobMetadata {
                length: 0,
                modification_time: Some(Time::UNIX_EPOCH),
                content_type: String::new(),
            }));
        }

        fn get_internal_uuid(&self, callback: Box<dyn FnOnce(String)>) {
            callback(String::new());
        }
    }

    #[test]
    fn clone_asks_the_blob_for_a_new_pipe() {
        let queue = TaskQueue::default();
        let (blob_remote, blob_receiver) = bindings::pipe::<dyn Blob>(&queue);
        let fake = Rc::new(FakeBlob::default());
        let target: Rc<dyn Blob> = fake.clone();
        let _receiver: Receiver<dyn Blob> = blob_receiver.bind(target);

        let handle = Rc::new(BlobHandle::new(queue.clone(), blob_remote));
        assert!(handle.is_bound());

        let _clone = handle.clone_blob();
        queue.run_until_idle();
        assert_eq!(fake.clones.get(), 1);
        assert_eq!(fake.clone_receivers.borrow().len(), 1);
    }

    #[test]
    fn call_reaches_the_blob() {
        let queue = TaskQueue::default();
        let (blob_remote, blob_receiver) = bindings::pipe::<dyn Blob>(&queue);
        let fake = Rc::new(FakeBlob::default());
        let target: Rc<dyn Blob> = fake.clone();
        let _receiver: Receiver<dyn Blob> = blob_receiver.bind(target);

        let handle = BlobHandle::new(queue.clone(), blob_remote);
        let answered = Rc::new(Cell::new(false));
        let answered_in_call = answered.clone();
        handle.call(move |blob| {
            blob.get_internal_uuid(Box::new(move |uuid| {
                assert!(uuid.is_empty());
                answered_in_call.set(true);
            }));
        });
        queue.run_until_idle();
        assert!(answered.get());
    }
}
