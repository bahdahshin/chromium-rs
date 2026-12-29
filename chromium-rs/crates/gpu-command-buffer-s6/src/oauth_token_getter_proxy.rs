// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A token getter that forwards to another one, which may be gone. Ports
//! `remoting/base/oauth_token_getter_proxy.{h,cc}`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback};

/// Forwards `call_with_token` and `invalidate_cache` to a token getter that
/// is owned elsewhere, and does nothing once that getter has been dropped.
/// This is useful when a class needs to own an `OAuthTokenGetter` but the
/// instance is shared.
///
/// The C++ runs the getter on the task runner's sequence. The port runs on one
/// thread, so the calls are always made directly, as they are when the caller
/// is on that sequence. See the crate documentation.
pub struct OAuthTokenGetterProxy {
    token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
    task_runner: TaskQueue,
}

impl OAuthTokenGetterProxy {
    /// Creates a proxy for `token_getter`, which runs on `task_runner`.
    pub fn new(token_getter: Weak<RefCell<dyn OAuthTokenGetter>>, task_runner: TaskQueue) -> Self {
        Self {
            token_getter,
            task_runner,
        }
    }

    /// The queue that the getter is run on.
    pub fn task_runner(&self) -> &TaskQueue {
        &self.task_runner
    }

    /// `GetWeakPtr()`: a weak pointer to this proxy. The proxy must be held in an
    /// `Rc`, and the pointer stops upgrading when it is dropped.
    pub fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
        <Self as OAuthTokenGetter>::get_weak_ptr(this)
    }
}

impl OAuthTokenGetter for OAuthTokenGetterProxy {
    /// Calls the getter with `on_access_token`. If the getter is gone, the
    /// callback is dropped without being run.
    fn call_with_token(&mut self, on_access_token: TokenCallback) {
        if let Some(token_getter) = self.token_getter.upgrade() {
            // The getter's borrow is held while it runs, as the C++ holds its
            // pointer. The callback must not call this proxy again.
            token_getter.borrow_mut().call_with_token(on_access_token);
        }
    }

    /// Invalidates the cache of the getter, if it is still alive.
    fn invalidate_cache(&mut self) {
        if let Some(token_getter) = self.token_getter.upgrade() {
            token_getter.borrow_mut().invalidate_cache();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remoting_base_s1::oauth_token_getter::TokenStatus;
    use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
    use std::rc::Rc;

    /// A token getter that keeps the callback it was given, for the test to run.
    #[derive(Default)]
    struct FakeOAuthTokenGetter {
        on_access_token: Option<TokenCallback>,
        invalidate_cache_expected: bool,
    }

    impl FakeOAuthTokenGetter {
        fn resolve_callback(&mut self, status: TokenStatus, token_info: &OAuthTokenInfo) {
            let callback = self.on_access_token.take().expect("a callback is pending");
            callback(status, token_info);
        }

        fn expect_invalidate_cache(&mut self) {
            assert!(!self.invalidate_cache_expected);
            self.invalidate_cache_expected = true;
        }
    }

    impl Drop for FakeOAuthTokenGetter {
        fn drop(&mut self) {
            assert!(!self.invalidate_cache_expected);
        }
    }

    impl OAuthTokenGetter for FakeOAuthTokenGetter {
        fn call_with_token(&mut self, on_access_token: TokenCallback) {
            self.on_access_token = Some(on_access_token);
        }

        fn invalidate_cache(&mut self) {
            assert!(self.invalidate_cache_expected);
            self.invalidate_cache_expected = false;
        }
    }

    /// The result of a `call_with_token`, as the test records it.
    #[derive(Debug, PartialEq, Eq)]
    struct Received {
        status: TokenStatus,
        user_email: String,
        access_token: String,
    }

    struct Fixture {
        queue: TaskQueue,
        token_getter: Option<Rc<RefCell<FakeOAuthTokenGetter>>>,
        proxy: OAuthTokenGetterProxy,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let token_getter = Rc::new(RefCell::new(FakeOAuthTokenGetter::default()));
            let as_dyn: Rc<RefCell<dyn OAuthTokenGetter>> = token_getter.clone();
            let proxy = OAuthTokenGetterProxy::new(Rc::downgrade(&as_dyn), queue.clone());
            Self {
                queue,
                token_getter: Some(token_getter),
                proxy,
            }
        }

        /// Drops the token getter, so that the proxy's weak pointer is dead.
        fn destroy_token_getter(&mut self) {
            self.token_getter = None;
        }

        /// Calls the proxy, then resolves the getter's callback with `status` and
        /// `token_info`, and checks what the callback received.
        fn test_call_with_token(&mut self, status: TokenStatus, token_info: &OAuthTokenInfo) {
            let received: Rc<RefCell<Vec<Received>>> = Rc::new(RefCell::new(Vec::new()));
            let sink = received.clone();
            self.proxy.call_with_token(Box::new(move |status, info| {
                sink.borrow_mut().push(Received {
                    status,
                    user_email: info.user_email().to_string(),
                    access_token: info.access_token().to_string(),
                });
            }));
            let getter = self.token_getter.as_ref().expect("token getter is alive");
            getter.borrow_mut().resolve_callback(status, token_info);
            assert_eq!(
                received.borrow().as_slice(),
                [Received {
                    status,
                    user_email: token_info.user_email().to_string(),
                    access_token: token_info.access_token().to_string(),
                }]
            );
        }

        fn expect_invalidate_cache(&self) {
            if let Some(getter) = &self.token_getter {
                getter.borrow_mut().expect_invalidate_cache();
            }
        }
    }

    #[test]
    fn call_with_token_on_main_thread() {
        let mut fixture = Fixture::new();
        fixture.test_call_with_token(
            TokenStatus::Success,
            &OAuthTokenInfo::with_user_email("token1", "email1"),
        );
        fixture.test_call_with_token(
            TokenStatus::NetworkError,
            &OAuthTokenInfo::with_user_email("token2", "email2"),
        );
    }

    /// The C++ test posts these calls to the runner thread. The port has one
    /// thread and one queue, so this checks the same calls on that queue.
    #[test]
    fn call_with_token_on_runner_queue() {
        let mut fixture = Fixture::new();
        fixture.test_call_with_token(
            TokenStatus::AuthError,
            &OAuthTokenInfo::with_user_email("token3", "email3"),
        );
        fixture.test_call_with_token(
            TokenStatus::Success,
            &OAuthTokenInfo::with_user_email("token4", "email4"),
        );
        fixture.queue.run_until_idle();
    }

    #[test]
    fn invalidate_cache_on_main_thread() {
        let mut fixture = Fixture::new();
        fixture.expect_invalidate_cache();
        fixture.proxy.invalidate_cache();
        fixture.queue.run_until_idle();
    }

    #[test]
    fn invalidate_cache_on_runner_queue() {
        let mut fixture = Fixture::new();
        fixture.expect_invalidate_cache();
        fixture.proxy.invalidate_cache();
        fixture.queue.run_until_idle();
    }

    #[test]
    fn call_with_token_after_token_getter_destroyed_is_silently_dropped() {
        let mut fixture = Fixture::new();
        fixture.destroy_token_getter();
        let dropped = Rc::new(RefCell::new(false));
        let flag = dropped.clone();
        fixture.proxy.call_with_token(Box::new(move |_, _| {
            *flag.borrow_mut() = true;
        }));
        fixture.queue.run_until_idle();
        assert!(!*dropped.borrow());
    }

    #[test]
    fn invalidate_cache_after_token_getter_destroyed_is_silently_dropped() {
        let mut fixture = Fixture::new();
        fixture.destroy_token_getter();
        fixture.proxy.invalidate_cache();
        fixture.queue.run_until_idle();
    }

    /// `GetWeakPtr()`: the trait's `get_weak_ptr` of a proxy that is held in an
    /// `Rc`. The weak pointer stops upgrading when the proxy is dropped.
    #[test]
    fn get_weak_ptr_stops_upgrading_with_the_proxy() {
        let proxy = Rc::new(OAuthTokenGetterProxy::new(
            Weak::<RefCell<FakeOAuthTokenGetter>>::new(),
            TaskQueue::default(),
        ));
        let weak = OAuthTokenGetterProxy::get_weak_ptr(&proxy);
        assert!(weak.upgrade().is_some());
        drop(proxy);
        assert!(weak.upgrade().is_none());
    }
}
