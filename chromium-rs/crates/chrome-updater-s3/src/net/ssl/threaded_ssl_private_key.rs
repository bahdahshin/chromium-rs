// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/threaded_ssl_private_key.h` and
//! `threaded_ssl_private_key.cc`.
//!
//! `ThreadedSSLPrivateKey` runs the signing of a [`Delegate`] on a task runner
//! and calls the callback where the request was made.
//!
//! The C++ `base::SingleThreadTaskRunner` is an interface here:
//! [`SingleThreadTaskRunner::post_task_and_reply_with_result`] is
//! `PostTaskAndReplyWithResult`. The caller supplies the implementation, as the
//! task runner of `base` is supplied by the caller. The delegate is `Send`,
//! because it runs on the task runner's thread.
//!
//! The C++ `WeakPtr` check in `DoCallback` is a `Weak` handle here: when the key
//! is dropped, the callback is not run.

use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, MutexGuard};

use net_base_s2::net_error_list::Error;
use net_url_request_s3::ssl_private_key::SSLPrivateKey;

/// `ThreadedSSLPrivateKey::Delegate`: the calls that do the signing. The
/// methods take `&mut self`, as the C++ methods are not const.
pub trait Delegate: Send {
    /// A human-readable name of the provider of the key, or empty if not
    /// known.
    fn get_provider_name(&mut self) -> String;

    /// The algorithms that the key supports, in decreasing preference for TLS
    /// 1.2 and later.
    fn get_algorithm_preferences(&mut self) -> Vec<u16>;

    /// Signs `input` with the TLS signing `algorithm`. The unhashed message is
    /// signed. On success it returns `OK` and sets `signature`. Otherwise it
    /// returns a net error code.
    fn sign(&mut self, algorithm: u16, input: &[u8], signature: &mut Vec<u8>) -> Error;
}

/// `base::SingleThreadTaskRunner`, with the one method that the key uses:
/// `PostTaskAndReplyWithResult`.
pub trait SingleThreadTaskRunner {
    /// Runs `work` on the task runner's thread, then runs `reply` with the
    /// result on the thread that made the request.
    fn post_task_and_reply_with_result(
        &self,
        work: Box<dyn FnOnce() -> (Error, Vec<u8>) + Send>,
        reply: Box<dyn FnOnce(Error, Vec<u8>)>,
    );
}

/// `ThreadedSSLPrivateKey::Core`: the delegate, shared with the task runner.
type Core = Arc<Mutex<Box<dyn Delegate>>>;

/// Locks the delegate. A poisoned lock is used as it is, since the delegate
/// does not keep invariants that a panic could break.
fn lock_delegate(core: &Core) -> MutexGuard<'_, Box<dyn Delegate>> {
    match core.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// `net::ThreadedSSLPrivateKey`.
pub struct ThreadedSSLPrivateKey {
    core: Core,
    task_runner: Rc<dyn SingleThreadTaskRunner>,
    /// Lives as long as the key. The callbacks check it, as `WeakPtr` does.
    alive: Rc<()>,
}

impl ThreadedSSLPrivateKey {
    /// Creates a key that signs with `delegate` on `task_runner`.
    pub fn new(delegate: Box<dyn Delegate>, task_runner: Rc<dyn SingleThreadTaskRunner>) -> Self {
        Self {
            core: Arc::new(Mutex::new(delegate)),
            task_runner,
            alive: Rc::new(()),
        }
    }
}

impl SSLPrivateKey for ThreadedSSLPrivateKey {
    fn get_provider_name(&self) -> String {
        lock_delegate(&self.core).get_provider_name()
    }

    fn get_algorithm_preferences(&self) -> Vec<u16> {
        lock_delegate(&self.core).get_algorithm_preferences()
    }

    fn sign(&self, algorithm: u16, input: &[u8], callback: Box<dyn FnOnce(Error, &[u8])>) {
        let core = Arc::clone(&self.core);
        let input = input.to_vec();
        let alive: Weak<()> = Rc::downgrade(&self.alive);
        self.task_runner.post_task_and_reply_with_result(
            Box::new(move || {
                let mut signature = Vec::new();
                let error = lock_delegate(&core).sign(algorithm, &input, &mut signature);
                (error, signature)
            }),
            Box::new(move |error, signature| {
                // `DoCallback`: the key may have been destroyed by now.
                if alive.upgrade().is_none() {
                    return;
                }
                callback(error, &signature);
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use net_base_s2::net_error_list::OK;

    use super::*;

    /// A task runner that runs the work at once and the reply at once, on the
    /// same thread. Replies are kept in a queue, to be run by the test.
    #[derive(Default)]
    struct ImmediateRunner {
        replies: RefCell<Vec<Box<dyn FnOnce()>>>,
    }

    impl SingleThreadTaskRunner for ImmediateRunner {
        fn post_task_and_reply_with_result(
            &self,
            work: Box<dyn FnOnce() -> (Error, Vec<u8>) + Send>,
            reply: Box<dyn FnOnce(Error, Vec<u8>)>,
        ) {
            let (error, signature) = work();
            self.replies
                .borrow_mut()
                .push(Box::new(move || reply(error, signature)));
        }
    }

    impl ImmediateRunner {
        fn run_replies(&self) {
            let replies: Vec<_> = self.replies.borrow_mut().drain(..).collect();
            for reply in replies {
                reply();
            }
        }
    }

    /// Signs by prefixing the algorithm and the input.
    struct FakeDelegate;

    impl Delegate for FakeDelegate {
        fn get_provider_name(&mut self) -> String {
            "fake provider".to_string()
        }

        fn get_algorithm_preferences(&mut self) -> Vec<u16> {
            vec![0x0804, 0x0401]
        }

        fn sign(&mut self, algorithm: u16, input: &[u8], signature: &mut Vec<u8>) -> Error {
            signature.extend_from_slice(&algorithm.to_be_bytes());
            signature.extend_from_slice(input);
            OK
        }
    }

    #[test]
    fn reports_provider_and_preferences() {
        let runner = Rc::new(ImmediateRunner::default());
        let key = ThreadedSSLPrivateKey::new(Box::new(FakeDelegate), runner);
        assert_eq!(key.get_provider_name(), "fake provider");
        assert_eq!(key.get_algorithm_preferences(), vec![0x0804, 0x0401]);
    }

    #[test]
    fn signs_on_the_runner_and_replies() {
        let runner = Rc::new(ImmediateRunner::default());
        let key = ThreadedSSLPrivateKey::new(Box::new(FakeDelegate), runner.clone());
        type Result = Option<(Error, Vec<u8>)>;
        let result: Rc<RefCell<Result>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        key.sign(
            0x0804,
            b"data",
            Box::new(move |error, signature| {
                *sink.borrow_mut() = Some((error, signature.to_vec()));
            }),
        );
        assert!(result.borrow().is_none());
        runner.run_replies();
        assert_eq!(
            *result.borrow(),
            Some((OK, vec![0x08, 0x04, b'd', b'a', b't', b'a']))
        );
    }

    #[test]
    fn dropped_key_does_not_run_callback() {
        let runner = Rc::new(ImmediateRunner::default());
        let key = ThreadedSSLPrivateKey::new(Box::new(FakeDelegate), runner.clone());
        let called = Rc::new(RefCell::new(false));
        let flag = Rc::clone(&called);
        key.sign(
            0x0401,
            b"x",
            Box::new(move |_, _| {
                *flag.borrow_mut() = true;
            }),
        );
        drop(key);
        runner.run_replies();
        assert!(!*called.borrow());
    }
}
