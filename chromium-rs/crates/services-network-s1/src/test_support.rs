// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test support for the readers of data pipes: a callback that records its
//! result, a buffer, and a watcher that the test signals. The watch fires on the
//! task queue, as the mojo watcher does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::DataPipeConsumer;
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_base_s3::completion_once_callback::CompletionOnceCallback;

use crate::mojo_watch::{PipeSignal, SimpleWatcher, SimpleWatcherFactory, WritableIOBuffer};

/// `net::TestCompletionCallback`: records the result of a callback.
#[derive(Clone, Default)]
pub(crate) struct TestCallback(Rc<Cell<Option<i32>>>);

impl TestCallback {
    pub(crate) fn callback(&self) -> CompletionOnceCallback {
        let result = self.0.clone();
        Box::new(move |rv| result.set(Some(rv)))
    }

    /// `GetResult(rv)`: `rv` if it is not pending, else the result of the
    /// callback once the queue has run.
    pub(crate) fn get_result(&self, queue: &TaskQueue, rv: i32) -> i32 {
        if rv != ERR_IO_PENDING {
            return rv;
        }
        queue.run_until_idle();
        self.0.take().expect("the callback should have run")
    }

    pub(crate) fn has_result(&self) -> bool {
        let value = self.0.take();
        self.0.set(value);
        value.is_some()
    }
}

/// `net::IOBufferWithSize`: a buffer that a read writes into.
pub(crate) struct TestBuffer(RefCell<Vec<u8>>);

impl TestBuffer {
    pub(crate) fn new(size: usize) -> Rc<Self> {
        Rc::new(Self(RefCell::new(vec![0; size])))
    }

    /// The first `len` bytes of the buffer, as `io_buffer->data()`.
    pub(crate) fn data(&self, len: usize) -> Vec<u8> {
        self.0.borrow()[..len].to_vec()
    }
}

impl WritableIOBuffer for TestBuffer {
    fn size(&self) -> i32 {
        i32::try_from(self.0.borrow().len()).unwrap_or(i32::MAX)
    }

    fn copy_prefix_from(&self, src: &[u8]) {
        self.0.borrow_mut()[..src.len()].copy_from_slice(src);
    }
}

/// The state of one watch.
pub(crate) struct WatchState {
    armed: bool,
    cancelled: bool,
    on_signal: Rc<dyn Fn(PipeSignal)>,
}

/// A watcher that the test signals.
pub(crate) struct FakeWatcher(Rc<RefCell<WatchState>>);

impl SimpleWatcher for FakeWatcher {
    fn arm_or_notify(&mut self) {
        self.0.borrow_mut().armed = true;
    }
}

impl Drop for FakeWatcher {
    fn drop(&mut self) {
        self.0.borrow_mut().cancelled = true;
    }
}

/// Creates the watchers. A watch fires when the test calls
/// [`FakeWatcherFactory::signal`], and the call runs on the queue.
pub(crate) struct FakeWatcherFactory {
    queue: TaskQueue,
    watches: RefCell<Vec<Rc<RefCell<WatchState>>>>,
}

impl FakeWatcherFactory {
    pub(crate) fn new(queue: &TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue: queue.clone(),
            watches: RefCell::default(),
        })
    }

    /// Signals every armed watch, as the pipe became ready.
    pub(crate) fn signal(&self, signal: PipeSignal) {
        let watches = self.watches.borrow().clone();
        for watch in watches {
            let fire = {
                let mut state = watch.borrow_mut();
                if state.cancelled || !state.armed {
                    continue;
                }
                state.armed = false;
                state.on_signal.clone()
            };
            let watch_for_task = watch.clone();
            self.queue.post(move || {
                if !watch_for_task.borrow().cancelled {
                    fire(signal);
                }
            });
        }
        self.watches
            .borrow_mut()
            .retain(|watch| !watch.borrow().cancelled);
    }
}

impl SimpleWatcherFactory for FakeWatcherFactory {
    fn watch(
        &self,
        _pipe: &DataPipeConsumer,
        on_signal: Rc<dyn Fn(PipeSignal)>,
    ) -> Box<dyn SimpleWatcher> {
        let state = Rc::new(RefCell::new(WatchState {
            armed: false,
            cancelled: false,
            on_signal,
        }));
        self.watches.borrow_mut().push(state.clone());
        Box::new(FakeWatcher(state))
    }
}
