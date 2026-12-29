// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/pending_callback_chain.{h,cc}`.
//!
//! The chain counts the results that are still pending. Each callback made by
//! [`PendingCallbackChain::create_callback`] lowers the count when it runs, and
//! the completion callback runs once, with the combined result, when the count
//! reaches zero.

use std::cell::RefCell;
use std::rc::Rc;

use net_base_s2::net_error_list::{Error, ERR_FAILED, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;

/// `network::PendingCallbackChain`. The C++ class is reference counted, so it
/// is always held as `Rc<PendingCallbackChain>`.
pub struct PendingCallbackChain {
    state: RefCell<State>,
}

struct State {
    num_waiting: i32,
    final_result: Error,
    complete: Option<CompletionOnceCallback>,
}

impl PendingCallbackChain {
    /// `PendingCallbackChain(net::CompletionOnceCallback complete)`.
    pub fn new(complete: CompletionOnceCallback) -> Rc<Self> {
        Rc::new(Self {
            state: RefCell::new(State {
                num_waiting: 0,
                final_result: OK,
                complete: Some(complete),
            }),
        })
    }

    /// `CreateCallback()`: a callback that lowers the wait count when it runs.
    /// The callback holds the chain, as the C++ `base::BindOnce` does.
    pub fn create_callback(self: &Rc<Self>) -> CompletionOnceCallback {
        let chain = Rc::clone(self);
        Box::new(move |result| chain.callback_complete(result))
    }

    /// `AddResult(int result)`. A pending result is counted until its callback
    /// runs; any other result is combined into the final result.
    pub fn add_result(&self, result: Error) {
        let mut state = self.state.borrow_mut();
        if result == ERR_IO_PENDING {
            state.num_waiting += 1;
        } else {
            state.set_result(result);
        }
    }

    /// `GetResult()`: `ERR_IO_PENDING` while any result is pending.
    pub fn get_result(&self) -> Error {
        let state = self.state.borrow();
        if state.num_waiting > 0 {
            return ERR_IO_PENDING;
        }
        state.final_result
    }

    /// `CallbackComplete(int result)`.
    ///
    /// The completion callback runs after the borrow of the state has ended, so
    /// it may call back into the chain.
    ///
    /// # Panics
    ///
    /// Panics if no result is pending (the C++ `DCHECK_GT`), or if the
    /// completion callback has already run (the C++ `OnceCallback` CHECK).
    fn callback_complete(&self, result: Error) {
        let (complete, final_result) = {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.num_waiting > 0);
            state.set_result(result);
            state.num_waiting -= 1;
            if state.num_waiting != 0 {
                return;
            }
            let complete = state.complete.take();
            (complete, state.final_result)
        };
        match complete {
            Some(complete) => complete(final_result),
            None => panic!("PendingCallbackChain completion callback already ran"),
        }
    }
}

impl State {
    /// `SetResult(int result)`.
    fn set_result(&mut self, result: Error) {
        debug_assert_ne!(result, ERR_IO_PENDING);
        if self.final_result == OK {
            self.final_result = result;
        } else if result != OK && result != self.final_result {
            // If we have two non-OK results, default to ERR_FAILED.
            self.final_result = ERR_FAILED;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s2::net_error_list::{
        ERR_CONNECTION_FAILED, ERR_INVALID_ARGUMENT, ERR_UNEXPECTED,
    };
    use std::cell::Cell;

    fn sync_return(result: Error, _callback: CompletionOnceCallback) -> Error {
        result
    }

    /// Holds the callback until `finish` is called.
    #[derive(Default)]
    struct AsyncReturn {
        callback: RefCell<Option<CompletionOnceCallback>>,
    }

    impl AsyncReturn {
        fn wait(&self, callback: CompletionOnceCallback) -> Error {
            *self.callback.borrow_mut() = Some(callback);
            ERR_IO_PENDING
        }

        fn finish(&self, result: Error) {
            let callback = self.callback.borrow_mut().take();
            if let Some(callback) = callback {
                callback(result);
            }
        }
    }

    fn noop() -> CompletionOnceCallback {
        Box::new(|_| {})
    }

    #[test]
    fn single_sync_result_ok() {
        let chain = PendingCallbackChain::new(noop());
        chain.add_result(sync_return(OK, chain.create_callback()));
        assert_eq!(chain.get_result(), OK);
    }

    #[test]
    fn single_sync_result_error() {
        let chain = PendingCallbackChain::new(noop());
        chain.add_result(sync_return(ERR_INVALID_ARGUMENT, chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_INVALID_ARGUMENT);
    }

    #[test]
    fn single_async_result_ok() {
        let result = Rc::new(Cell::new(ERR_UNEXPECTED));
        let seen = Rc::clone(&result);
        let chain = PendingCallbackChain::new(Box::new(move |r| seen.set(r)));
        let async_return = AsyncReturn::default();
        chain.add_result(async_return.wait(chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        async_return.finish(OK);
        assert_eq!(result.get(), OK);
        assert_eq!(chain.get_result(), OK);
    }

    #[test]
    fn single_async_result_error() {
        let result = Rc::new(Cell::new(ERR_UNEXPECTED));
        let seen = Rc::clone(&result);
        let chain = PendingCallbackChain::new(Box::new(move |r| seen.set(r)));
        let async_return = AsyncReturn::default();
        chain.add_result(async_return.wait(chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        async_return.finish(ERR_INVALID_ARGUMENT);
        assert_eq!(result.get(), ERR_INVALID_ARGUMENT);
        assert_eq!(chain.get_result(), ERR_INVALID_ARGUMENT);
    }

    #[test]
    fn multiple_sync_result_ok() {
        let chain = PendingCallbackChain::new(noop());
        chain.add_result(sync_return(OK, chain.create_callback()));
        chain.add_result(sync_return(OK, chain.create_callback()));
        assert_eq!(chain.get_result(), OK);
    }

    #[test]
    fn multiple_sync_result_error() {
        let chain = PendingCallbackChain::new(noop());
        chain.add_result(sync_return(ERR_INVALID_ARGUMENT, chain.create_callback()));
        chain.add_result(sync_return(OK, chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_INVALID_ARGUMENT);
    }

    #[test]
    fn multiple_sync_same_error() {
        let chain = PendingCallbackChain::new(noop());
        chain.add_result(sync_return(ERR_INVALID_ARGUMENT, chain.create_callback()));
        chain.add_result(sync_return(ERR_INVALID_ARGUMENT, chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_INVALID_ARGUMENT);
    }

    #[test]
    fn multiple_sync_result_different_error() {
        let chain = PendingCallbackChain::new(noop());
        chain.add_result(sync_return(ERR_INVALID_ARGUMENT, chain.create_callback()));
        chain.add_result(sync_return(ERR_CONNECTION_FAILED, chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_FAILED);
    }

    #[test]
    fn sync_and_async_result_ok() {
        let result = Rc::new(Cell::new(ERR_UNEXPECTED));
        let seen = Rc::clone(&result);
        let chain = PendingCallbackChain::new(Box::new(move |r| seen.set(r)));
        let async_return = AsyncReturn::default();
        chain.add_result(async_return.wait(chain.create_callback()));
        chain.add_result(sync_return(OK, chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        async_return.finish(OK);
        assert_eq!(result.get(), OK);
    }

    #[test]
    fn multiple_async_result_ok() {
        let result = Rc::new(Cell::new(ERR_UNEXPECTED));
        let seen = Rc::clone(&result);
        let chain = PendingCallbackChain::new(Box::new(move |r| seen.set(r)));
        let async1 = AsyncReturn::default();
        chain.add_result(async1.wait(chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        let async2 = AsyncReturn::default();
        chain.add_result(async2.wait(chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        async1.finish(OK);
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        async2.finish(OK);
        assert_eq!(result.get(), OK);
        assert_eq!(chain.get_result(), OK);
    }

    #[test]
    fn multiple_async_result_error() {
        let result = Rc::new(Cell::new(ERR_UNEXPECTED));
        let seen = Rc::clone(&result);
        let chain = PendingCallbackChain::new(Box::new(move |r| seen.set(r)));
        let async1 = AsyncReturn::default();
        chain.add_result(async1.wait(chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        let async2 = AsyncReturn::default();
        chain.add_result(async2.wait(chain.create_callback()));
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        async1.finish(OK);
        assert_eq!(chain.get_result(), ERR_IO_PENDING);
        async2.finish(ERR_INVALID_ARGUMENT);
        assert_eq!(result.get(), ERR_INVALID_ARGUMENT);
        assert_eq!(chain.get_result(), ERR_INVALID_ARGUMENT);
    }
}
