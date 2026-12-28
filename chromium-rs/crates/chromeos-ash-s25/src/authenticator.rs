// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/login/auth/authenticator.{h,cc}`.
//!
//! `Authenticator` is an abstract, reference-counted class in C++, whose only
//! state is the consumer. Here the abstract methods are the trait
//! [`Authenticator`], and the consumer is kept by [`AuthenticatorBase`].
//! The consumer is not owned, as the C++ raw pointer is not, so it is a
//! `Weak` reference, and an empty one is the null pointer.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::auth_status_consumer::AuthStatusConsumer;
use chromeos_ash_s16::user_context::UserContext;
use chromeos_ash_s18::auth_failure::AuthFailure;
use components_user_manager_s1::account_id::AccountId;

/// A consumer that the authenticator notifies. The owner keeps it alive.
pub type ConsumerRef = Weak<RefCell<dyn AuthStatusConsumer>>;

/// The state that every authenticator has: its consumer.
pub struct AuthenticatorBase {
    consumer: RefCell<ConsumerRef>,
}

impl AuthenticatorBase {
    /// The constructor, which takes the consumer. An empty `Weak` is the null
    /// consumer.
    pub fn new(consumer: ConsumerRef) -> Self {
        Self {
            consumer: RefCell::new(consumer),
        }
    }

    /// `SetConsumer`: sets the consumer explicitly.
    pub fn set_consumer(&self, consumer: ConsumerRef) {
        *self.consumer.borrow_mut() = consumer;
    }

    /// The consumer, when it is set and still alive.
    pub fn consumer(&self) -> Option<Rc<RefCell<dyn AuthStatusConsumer>>> {
        let consumer = self.consumer.borrow().clone();
        consumer.upgrade()
    }
}

/// `ash::Authenticator`: the methods that each authenticator implements.
pub trait Authenticator {
    /// The state of the base class.
    fn base(&self) -> &AuthenticatorBase;

    /// `CompleteLogin`: completes the authentication of a user who was
    /// authenticated outside of this class.
    fn complete_login(&self, ephemeral: bool, user_context: Box<UserContext>);

    /// `AuthenticateToLogin`: authenticates a user to log in. Must be called
    /// on the UI thread.
    fn authenticate_to_login(&self, ephemeral: bool, user_context: Box<UserContext>);

    /// `AuthenticateToUnlock`: authenticates a user to unlock. Must be called
    /// on the UI thread.
    fn authenticate_to_unlock(&self, ephemeral: bool, user_context: Box<UserContext>);

    /// `LoginOffTheRecord`: starts an incognito login.
    fn login_off_the_record(&self);

    /// `LoginAsPublicSession`: starts a login into the public account of
    /// `user_context`.
    fn login_as_public_session(&self, user_context: &UserContext);

    /// `LoginAsKioskAccount`: starts a login into a kiosk account.
    fn login_as_kiosk_account(&self, app_account_id: &AccountId, ephemeral: bool);

    /// `LoginAsWebKioskAccount`: starts a login into a web kiosk account.
    fn login_as_web_kiosk_account(&self, app_account_id: &AccountId, ephemeral: bool);

    /// `LoginAsIwaKioskAccount`: starts a login into an IWA kiosk account.
    fn login_as_iwa_kiosk_account(&self, app_account_id: &AccountId, ephemeral: bool);

    /// `LoginAsArcvmKioskAccount`: starts a login into an ARCVM kiosk account.
    fn login_as_arcvm_kiosk_account(&self, app_account_id: &AccountId, ephemeral: bool);

    /// `LoginAuthenticated`: continues the login of a persistent user who is
    /// already authenticated.
    fn login_authenticated(&self, user_context: Box<UserContext>);

    /// `OnAuthSuccess`: notifies the caller that the login was successful.
    /// Must be called on the UI thread.
    fn on_auth_success(&self);

    /// `OnAuthFailure`: must be called on the UI thread.
    fn on_auth_failure(&self, error: &AuthFailure);

    /// `SetConsumer`: sets the consumer explicitly.
    fn set_consumer(&self, consumer: ConsumerRef) {
        self.base().set_consumer(consumer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A consumer that counts the calls of the default methods.
    struct Counter {
        off_the_record: usize,
    }

    impl AuthStatusConsumer for Counter {
        fn on_auth_failure(&mut self, _error: &AuthFailure) {}
        fn on_auth_success(&mut self, _user_context: &UserContext) {}
        fn on_off_the_record_auth_success(&mut self) {
            self.off_the_record += 1;
        }
    }

    #[test]
    fn the_consumer_is_weak_and_can_be_replaced() {
        let first: Rc<RefCell<dyn AuthStatusConsumer>> =
            Rc::new(RefCell::new(Counter { off_the_record: 0 }));
        let base = AuthenticatorBase::new(Rc::downgrade(&first));
        assert!(base.consumer().is_some());

        let second: Rc<RefCell<dyn AuthStatusConsumer>> =
            Rc::new(RefCell::new(Counter { off_the_record: 0 }));
        base.set_consumer(Rc::downgrade(&second));
        let consumer = base.consumer().expect("the second consumer is alive");
        consumer.borrow_mut().on_off_the_record_auth_success();
        drop(consumer);

        drop(second);
        assert!(base.consumer().is_none());
        let null = AuthenticatorBase::new(Weak::<RefCell<Counter>>::new());
        assert!(null.consumer().is_none());
    }
}
