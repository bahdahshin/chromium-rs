// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/login/quick_unlock/auth_token.{h,cc}`.
//!
//! The C++ `WeakPtr` to the token is a `Weak` to its shared state. The expiry
//! task holds only that `Weak`, so it does nothing once the token is dropped,
//! as in C++.

use std::cell::{Ref, RefCell, RefMut};
use std::rc::{Rc, Weak};

use chromeos_ash_s16::user_context::UserContext;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::{SystemRandom, UnguessableToken};

/// `AuthToken::kTokenExpiration`: five minutes.
pub const TOKEN_EXPIRATION: TimeDelta = TimeDelta::from_secs(5 * 60);

/// The state that the token and its expiry task share.
struct State {
    identifier: UnguessableToken,
    creation_time: TimeTicks,
    /// `None` after `reset`.
    user_context: Option<Box<UserContext>>,
}

impl State {
    /// `AuthToken::Reset`: clears the secrets of the user context, then drops
    /// it.
    fn reset(&mut self) {
        if let Some(user_context) = self.user_context.as_mut() {
            user_context.clear_secrets();
        }
        self.user_context = None;
    }
}

/// `quick_unlock::AuthToken`: a token that holds a copy of a user context for
/// a few minutes.
pub struct AuthToken {
    state: Rc<RefCell<State>>,
    clock: Rc<dyn Clock>,
}

impl AuthToken {
    /// Creates a token with a copy of `user_context`. The token expires after
    /// `TOKEN_EXPIRATION`, with a task on `queue`. The times come from `clock`.
    pub fn new(user_context: &UserContext, queue: &TaskQueue, clock: Rc<dyn Clock>) -> Self {
        let state = Rc::new(RefCell::new(State {
            identifier: UnguessableToken::create(&SystemRandom),
            creation_time: clock.now_ticks(),
            user_context: Some(Box::new(user_context.clone())),
        }));
        let weak: Weak<RefCell<State>> = Rc::downgrade(&state);
        queue.post_delayed(TOKEN_EXPIRATION, move || {
            if let Some(state) = weak.upgrade() {
                state.borrow_mut().reset();
            }
        });
        Self { state, clock }
    }

    /// An unguessable identifier that can be passed to WebUI to check that the
    /// token has not changed. `None` after the reset.
    pub fn identifier(&self) -> Option<String> {
        let state = self.state.borrow();
        state
            .user_context
            .as_ref()
            .map(|_| state.identifier.to_string())
    }

    /// The same as `identifier`, as an `UnguessableToken`.
    pub fn get_unguessable_token(&self) -> Option<UnguessableToken> {
        let state = self.state.borrow();
        state.user_context.as_ref().map(|_| state.identifier)
    }

    /// The time since the token was created. `None` after the reset.
    pub fn get_age(&self) -> Option<TimeDelta> {
        let state = self.state.borrow();
        state
            .user_context
            .as_ref()
            .map(|_| self.clock.now_ticks() - state.creation_time)
    }

    /// The user context. `None` after the reset.
    pub fn user_context(&self) -> Option<Ref<'_, UserContext>> {
        Ref::filter_map(self.state.borrow(), |state| state.user_context.as_deref()).ok()
    }

    /// The user context, for changes. `None` after the reset.
    pub fn user_context_mut(&mut self) -> Option<RefMut<'_, UserContext>> {
        RefMut::filter_map(self.state.borrow_mut(), |state| {
            state.user_context.as_deref_mut()
        })
        .ok()
    }

    /// Replaces the stored user context. The old one is reset first, and its
    /// secrets are cleared. After the reset the new context is ignored and
    /// dropped, as in C++.
    pub fn replace_user_context(&mut self, user_context: Box<UserContext>) {
        let mut state = self.state.borrow_mut();
        if state.user_context.is_none() {
            // The token expired while an editing operation was running. The
            // new context is dropped.
            return;
        }
        state.reset();
        state.user_context = Some(user_context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    fn token_with(clock: &TestClock, queue: &TaskQueue) -> AuthToken {
        AuthToken::new(&UserContext::default(), queue, Rc::new(clock.clone()))
    }

    #[test]
    fn expiration_is_five_minutes() {
        assert_eq!(TOKEN_EXPIRATION, TimeDelta::from_secs(300));
    }

    #[test]
    fn new_token_has_identifier_and_age() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let token = token_with(&clock, &queue);
        assert!(token.identifier().is_some());
        assert_eq!(
            token.get_unguessable_token().map(|t| t.to_string()),
            token.identifier()
        );
        clock.advance(TimeDelta::from_secs(7));
        assert_eq!(token.get_age(), Some(TimeDelta::from_secs(7)));
        assert!(token.user_context().is_some());
    }

    #[test]
    fn identifiers_differ_between_tokens() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let first = token_with(&clock, &queue);
        let second = token_with(&clock, &queue);
        assert_ne!(first.identifier(), second.identifier());
    }

    #[test]
    fn token_resets_after_expiration() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let token = token_with(&clock, &queue);
        queue.fast_forward_by(TimeDelta::from_secs(299));
        assert!(token.user_context().is_some());
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert!(token.user_context().is_none());
        assert_eq!(token.identifier(), None);
        assert_eq!(token.get_unguessable_token(), None);
        assert_eq!(token.get_age(), None);
    }

    #[test]
    fn replace_after_reset_ignores_the_new_context() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let mut token = token_with(&clock, &queue);
        queue.fast_forward_by(TOKEN_EXPIRATION);
        token.replace_user_context(Box::new(UserContext::default()));
        assert!(token.user_context().is_none());
    }

    #[test]
    fn replace_before_reset_keeps_the_new_context() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        let mut token = token_with(&clock, &queue);
        let identifier = token.identifier();
        token.replace_user_context(Box::new(UserContext::default()));
        assert!(token.user_context().is_some());
        // Replacing the context does not change the identifier.
        assert_eq!(token.identifier(), identifier);
        queue.fast_forward_by(TOKEN_EXPIRATION);
        assert!(token.user_context().is_none());
    }

    #[test]
    fn dropped_token_does_nothing_on_expiration() {
        let clock = TestClock::default();
        let queue = TaskQueue::default();
        drop(token_with(&clock, &queue));
        // The expiry task finds no state and does nothing.
        queue.fast_forward_by(TOKEN_EXPIRATION);
    }
}
