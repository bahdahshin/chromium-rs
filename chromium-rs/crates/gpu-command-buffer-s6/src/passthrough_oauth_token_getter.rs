// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A token getter that returns the token it was given. Ports
//! `remoting/base/passthrough_oauth_token_getter.{h,cc}`.

use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback, TokenStatus};
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;

/// An `OAuthTokenGetter` that passes its user name and access token to the
/// callback when `call_with_token` is called.
///
/// The C++ posts the callback to the current sequence. The port posts it to
/// the queue given to the constructor, which is the same sequence when the
/// caller is on that queue.
pub struct PassthroughOAuthTokenGetter {
    token_info: OAuthTokenInfo,
    task_runner: TaskQueue,
}

impl PassthroughOAuthTokenGetter {
    /// Creates a getter with an empty user name and access token. Set them with
    /// [`Self::set_username`] and [`Self::set_access_token`].
    pub fn new(task_runner: TaskQueue) -> Self {
        Self::with_token_info(OAuthTokenInfo::default(), task_runner)
    }

    /// Creates a getter that returns `token_info`.
    pub fn with_token_info(token_info: OAuthTokenInfo, task_runner: TaskQueue) -> Self {
        Self {
            token_info,
            task_runner,
        }
    }

    pub fn set_username(&mut self, username: &str) {
        self.token_info.set_user_email(username);
    }

    pub fn set_access_token(&mut self, access_token: &str) {
        self.token_info.set_access_token(access_token);
    }

    /// `GetWeakPtr()`: a weak pointer to this getter. The getter must be held in
    /// an `Rc`, and the pointer stops upgrading when it is dropped.
    pub fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
        <Self as OAuthTokenGetter>::get_weak_ptr(this)
    }
}

impl OAuthTokenGetter for PassthroughOAuthTokenGetter {
    /// Posts `on_access_token` with success and a copy of the token info.
    fn call_with_token(&mut self, on_access_token: TokenCallback) {
        let token_info = self.token_info.clone();
        self.task_runner.post(move || {
            on_access_token(TokenStatus::Success, &token_info);
        });
    }

    /// `NOTIMPLEMENTED()` in C++: nothing is done. The C++ logs the call, which
    /// is left out.
    fn invalidate_cache(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn call_with_token_passes_the_token_info() {
        let queue = TaskQueue::default();
        let mut getter = PassthroughOAuthTokenGetter::with_token_info(
            OAuthTokenInfo::with_user_email("token", "user@example.com"),
            queue.clone(),
        );
        let received: Rc<RefCell<Option<(TokenStatus, OAuthTokenInfo)>>> =
            Rc::new(RefCell::new(None));
        let sink = received.clone();
        getter.call_with_token(Box::new(move |status, info| {
            *sink.borrow_mut() = Some((status, info.clone()));
        }));
        // The callback is posted, not run at once.
        assert!(received.borrow().is_none());
        queue.run_until_idle();
        assert_eq!(
            received.borrow().clone(),
            Some((
                TokenStatus::Success,
                OAuthTokenInfo::with_user_email("token", "user@example.com"),
            ))
        );
    }

    #[test]
    fn new_getter_is_empty_until_set() {
        let queue = TaskQueue::default();
        let mut getter = PassthroughOAuthTokenGetter::new(queue.clone());
        getter.set_username("user@example.com");
        getter.set_access_token("token");
        let received: Rc<RefCell<Option<OAuthTokenInfo>>> = Rc::new(RefCell::new(None));
        let sink = received.clone();
        getter.call_with_token(Box::new(move |_, info| {
            *sink.borrow_mut() = Some(info.clone());
        }));
        queue.run_until_idle();
        assert_eq!(
            received.borrow().clone(),
            Some(OAuthTokenInfo::with_user_email("token", "user@example.com"))
        );
    }

    #[test]
    fn each_call_gets_the_current_token() {
        let queue = TaskQueue::default();
        let mut getter = PassthroughOAuthTokenGetter::new(queue.clone());
        getter.set_access_token("first");
        let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        getter.call_with_token(Box::new(move |_, info| {
            sink.borrow_mut().push(info.access_token().to_string());
        }));
        getter.set_access_token("second");
        let sink = seen.clone();
        getter.call_with_token(Box::new(move |_, info| {
            sink.borrow_mut().push(info.access_token().to_string());
        }));
        queue.run_until_idle();
        assert_eq!(seen.borrow().as_slice(), ["first", "second"]);
    }

    #[test]
    fn invalidate_cache_does_nothing() {
        let queue = TaskQueue::default();
        let mut getter = PassthroughOAuthTokenGetter::new(queue.clone());
        getter.invalidate_cache();
        assert_eq!(queue.pending_count(), 0);
    }

    /// `GetWeakPtr()`: the trait's `get_weak_ptr` of a getter that is held in an
    /// `Rc`. The weak pointer stops upgrading when the getter is dropped.
    #[test]
    fn get_weak_ptr_stops_upgrading_with_the_getter() {
        let getter = Rc::new(PassthroughOAuthTokenGetter::new(TaskQueue::default()));
        let weak = PassthroughOAuthTokenGetter::get_weak_ptr(&getter);
        assert!(weak.upgrade().is_some());
        drop(getter);
        assert!(weak.upgrade().is_none());
    }
}
