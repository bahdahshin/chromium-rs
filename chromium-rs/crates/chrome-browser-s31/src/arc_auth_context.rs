// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/auth/arc_auth_context.{h,cc}`.
//!
//! `ArcAuthContext` waits until the refresh token of an account is loaded, with
//! a timeout of 10 seconds, and creates access token fetchers for it.
//!
//! The C++ class observes the `IdentityManager` and is its observer at the same
//! time. Here the identity manager is the trait `ArcIdentityManager`. The
//! context registers a closure under an `ObserverId`, and the closure holds a
//! `Weak` reference to the context. The context is therefore always created
//! with `ArcAuthContext::new`, which returns an `Rc<RefCell<_>>`.
//!
//! The callback of `prepare` is run after the `RefCell` borrow of the context is
//! released, so the callback may use the context again.
//!
//! The timeout is a task of the `TaskQueue`, which the context was created with.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// `kRefreshTokenTimeout`: `base::Seconds(10)`.
pub const K_REFRESH_TOKEN_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);

/// `ArcAuthContext::PrepareCallback`: `base::OnceCallback<void(bool success)>`.
pub type PrepareCallback = Box<dyn FnOnce(bool)>;

/// Identifies one observer that is registered with an identity manager.
pub type ObserverId = u64;

/// The events of `signin::IdentityManager::Observer` that the context uses.
#[derive(Clone, Debug, PartialEq)]
pub enum IdentityEvent {
    /// `OnRefreshTokenUpdatedForAccount`.
    RefreshTokenUpdatedForAccount(CoreAccountInfo),
    /// `OnRefreshTokensLoaded`.
    RefreshTokensLoaded,
}

/// The parts of `signin::IdentityManager` that the context calls.
pub trait ArcIdentityManager {
    /// The result of `CreateAccessTokenFetcherForAccount`.
    type AccessTokenFetcher;
    /// `signin::AccessTokenFetcher::TokenCallback`.
    type TokenCallback;

    /// `HasAccountWithRefreshToken`.
    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool;

    /// `AddObserver`. The closure is called for every event until it is removed.
    fn add_observer(&self, id: ObserverId, observer: Box<dyn FnMut(&IdentityEvent)>);

    /// `RemoveObserver`. Does nothing if the observer is not registered.
    fn remove_observer(&self, id: ObserverId);

    /// `CreateAccessTokenFetcherForAccount` in `signin::AccessTokenFetcher::Mode::kImmediate`.
    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        consumer_id: OAuthConsumerId,
        callback: Self::TokenCallback,
    ) -> Self::AccessTokenFetcher;

    /// `RemoveAccessTokenFromCache`.
    fn remove_access_token_from_cache(
        &self,
        account_id: &CoreAccountId,
        consumer_id: OAuthConsumerId,
        access_token: &str,
    );
}

thread_local! {
    static NEXT_OBSERVER_ID: Cell<ObserverId> = const { Cell::new(1) };
}

/// Returns an observer id that no other context of this thread has.
fn next_observer_id() -> ObserverId {
    NEXT_OBSERVER_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

/// `ArcAuthContext`: the refresh token of one account, and its access tokens.
pub struct ArcAuthContext<I: ArcIdentityManager> {
    identity_manager: Rc<I>,
    queue: Rc<TaskQueue>,
    account_id: CoreAccountId,
    callback: Option<PrepareCallback>,
    context_prepared: bool,
    observer_id: ObserverId,
    refresh_token_timeout: Option<TaskId>,
    // The context refers to itself through `Weak` from its observer and timer.
    weak_self: Weak<RefCell<Self>>,
}

impl<I: ArcIdentityManager + 'static> ArcAuthContext<I> {
    /// `ArcAuthContext(identity_manager, account_id)`.
    ///
    /// The account must have a refresh token: `DCHECK` in C++, so it is a
    /// `debug_assert!`.
    pub fn new(
        identity_manager: Rc<I>,
        queue: Rc<TaskQueue>,
        account_id: CoreAccountId,
    ) -> Rc<RefCell<Self>> {
        debug_assert!(identity_manager.has_account_with_refresh_token(&account_id));
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                identity_manager,
                queue,
                account_id,
                callback: None,
                context_prepared: false,
                observer_id: next_observer_id(),
                refresh_token_timeout: None,
                weak_self: weak.clone(),
            })
        })
    }

    /// `Prepare(callback)`: runs `callback` with `true` once the refresh token is
    /// available, or with `false` after the timeout. Calling it again while a
    /// wait is running cancels that wait.
    pub fn prepare(this: &Rc<RefCell<Self>>, callback: PrepareCallback) {
        {
            let mut ctx = this.borrow_mut();
            if ctx.context_prepared {
                drop(ctx);
                callback(true);
                return;
            }
            ctx.callback = Some(callback);
            ctx.identity_manager.remove_observer(ctx.observer_id);
            ctx.stop_refresh_token_timeout();
            if !ctx
                .identity_manager
                .has_account_with_refresh_token(&ctx.account_id)
            {
                // Wait for the refresh token of the account, with a timeout.
                let weak = ctx.weak_self.clone();
                let observer: Box<dyn FnMut(&IdentityEvent)> = Box::new(move |event| {
                    if let Some(ctx) = weak.upgrade() {
                        ArcAuthContext::on_identity_event(&ctx, event);
                    }
                });
                ctx.identity_manager.add_observer(ctx.observer_id, observer);
                let weak = ctx.weak_self.clone();
                let id = ctx.queue.post_delayed(K_REFRESH_TOKEN_TIMEOUT, move || {
                    if let Some(ctx) = weak.upgrade() {
                        ArcAuthContext::on_refresh_token_timeout(&ctx);
                    }
                });
                ctx.refresh_token_timeout = Some(id);
                return;
            }
        }
        // The refresh token is already available.
        run_callback(this, true);
    }

    /// `CreateAccessTokenFetcher(consumer_id, callback)`.
    ///
    /// # Panics
    ///
    /// Panics if the account has no refresh token (`CHECK`).
    pub fn create_access_token_fetcher(
        &self,
        consumer_id: OAuthConsumerId,
        callback: I::TokenCallback,
    ) -> I::AccessTokenFetcher {
        assert!(
            self.identity_manager
                .has_account_with_refresh_token(&self.account_id),
            "the account has no refresh token"
        );
        self.identity_manager
            .create_access_token_fetcher_for_account(&self.account_id, consumer_id, callback)
    }

    /// `RemoveAccessTokenFromCache(consumer_id, access_token)`.
    pub fn remove_access_token_from_cache(&self, consumer_id: OAuthConsumerId, access_token: &str) {
        self.identity_manager.remove_access_token_from_cache(
            &self.account_id,
            consumer_id,
            access_token,
        );
    }

    /// `OnRefreshTokenUpdatedForAccount`: the refresh token of another account is
    /// not of interest, so only this account starts the context.
    fn on_identity_event(this: &Rc<RefCell<Self>>, event: &IdentityEvent) {
        match event {
            IdentityEvent::RefreshTokenUpdatedForAccount(account_info) => {
                // The C++ code checks only the account id, not the persistent
                // error state.
                let is_account = account_info.account_id == this.borrow().account_id;
                if is_account {
                    Self::on_refresh_tokens_loaded(this);
                }
            }
            IdentityEvent::RefreshTokensLoaded => Self::on_refresh_tokens_loaded(this),
        }
    }

    /// `OnRefreshTokensLoaded`: runs the callback with `true`.
    fn on_refresh_tokens_loaded(this: &Rc<RefCell<Self>>) {
        {
            let ctx = this.borrow();
            ctx.identity_manager.remove_observer(ctx.observer_id);
        }
        this.borrow_mut().stop_refresh_token_timeout();
        run_callback(this, true);
    }

    /// `OnRefreshTokenTimeout`: runs the callback with `false`.
    fn on_refresh_token_timeout(this: &Rc<RefCell<Self>>) {
        {
            let mut ctx = this.borrow_mut();
            ctx.refresh_token_timeout = None;
            ctx.identity_manager.remove_observer(ctx.observer_id);
        }
        run_callback(this, false);
    }

    /// `refresh_token_timeout_.Stop()`.
    fn stop_refresh_token_timeout(&mut self) {
        if let Some(id) = self.refresh_token_timeout.take() {
            self.queue.cancel(id);
        }
    }
}

impl<I: ArcIdentityManager> Drop for ArcAuthContext<I> {
    fn drop(&mut self) {
        // `~ArcAuthContext` removes the observer.
        self.identity_manager.remove_observer(self.observer_id);
        if let Some(id) = self.refresh_token_timeout.take() {
            self.queue.cancel(id);
        }
    }
}

/// Takes the callback out of the context and runs it with `success`, after the
/// borrow is released. Without a callback nothing happens.
fn run_callback<I: ArcIdentityManager>(this: &Rc<RefCell<ArcAuthContext<I>>>, success: bool) {
    let callback = this.borrow_mut().callback.take();
    if let Some(callback) = callback {
        callback(success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// An observer that the fake calls, shared with the fake's own loop.
    type SharedObserver = Rc<RefCell<Box<dyn FnMut(&IdentityEvent)>>>;

    /// A fake identity manager for the tests. It holds the accounts that have a
    /// refresh token, and the observers.
    #[derive(Default)]
    struct FakeIdentityManager {
        accounts: RefCell<Vec<CoreAccountId>>,
        observers: RefCell<BTreeMap<ObserverId, SharedObserver>>,
        removed_tokens: RefCell<Vec<String>>,
    }

    impl FakeIdentityManager {
        /// Delivers `event` to all registered observers.
        fn notify(&self, event: IdentityEvent) {
            let observers: Vec<_> = self.observers.borrow().values().cloned().collect();
            for observer in observers {
                (observer.borrow_mut())(&event);
            }
        }

        fn observer_count(&self) -> usize {
            self.observers.borrow().len()
        }
    }

    impl ArcIdentityManager for FakeIdentityManager {
        type AccessTokenFetcher = usize;
        type TokenCallback = Box<dyn FnOnce(bool)>;

        fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
            self.accounts.borrow().contains(account_id)
        }

        fn add_observer(&self, id: ObserverId, observer: Box<dyn FnMut(&IdentityEvent)>) {
            self.observers
                .borrow_mut()
                .insert(id, Rc::new(RefCell::new(observer)));
        }

        fn remove_observer(&self, id: ObserverId) {
            self.observers.borrow_mut().remove(&id);
        }

        fn create_access_token_fetcher_for_account(
            &self,
            _account_id: &CoreAccountId,
            _consumer_id: OAuthConsumerId,
            _callback: Self::TokenCallback,
        ) -> usize {
            self.accounts.borrow().len()
        }

        fn remove_access_token_from_cache(
            &self,
            _account_id: &CoreAccountId,
            _consumer_id: OAuthConsumerId,
            access_token: &str,
        ) {
            self.removed_tokens
                .borrow_mut()
                .push(access_token.to_string());
        }
    }

    fn account() -> CoreAccountId {
        CoreAccountId::from_string("account")
    }

    #[test]
    fn prepare_with_token_runs_callback_at_once() {
        let manager = Rc::new(FakeIdentityManager::default());
        manager.accounts.borrow_mut().push(account());
        let queue = Rc::new(TaskQueue::default());
        let ctx = ArcAuthContext::new(manager.clone(), queue, account());
        let result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        ArcAuthContext::prepare(&ctx, Box::new(move |ok| *sink.borrow_mut() = Some(ok)));
        assert_eq!(*result.borrow(), Some(true));
        assert_eq!(manager.observer_count(), 0);
    }

    #[test]
    fn prepare_waits_for_token_and_loaded_event() {
        let manager = Rc::new(FakeIdentityManager::default());
        let queue = Rc::new(TaskQueue::default());
        manager.accounts.borrow_mut().push(account());
        let ctx = ArcAuthContext::new(manager.clone(), queue.clone(), account());
        manager.accounts.borrow_mut().clear();
        let result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        ArcAuthContext::prepare(&ctx, Box::new(move |ok| *sink.borrow_mut() = Some(ok)));
        assert_eq!(*result.borrow(), None);
        assert_eq!(manager.observer_count(), 1);
        manager.accounts.borrow_mut().push(account());
        manager.notify(IdentityEvent::RefreshTokensLoaded);
        assert_eq!(*result.borrow(), Some(true));
        assert_eq!(manager.observer_count(), 0);
    }

    #[test]
    fn prepare_times_out_with_false() {
        let manager = Rc::new(FakeIdentityManager::default());
        let queue = Rc::new(TaskQueue::default());
        manager.accounts.borrow_mut().push(account());
        let ctx = ArcAuthContext::new(manager.clone(), queue.clone(), account());
        manager.accounts.borrow_mut().clear();
        let result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        ArcAuthContext::prepare(&ctx, Box::new(move |ok| *sink.borrow_mut() = Some(ok)));
        queue.fast_forward_by(TimeDelta::from_secs(9));
        assert_eq!(*result.borrow(), None);
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(*result.borrow(), Some(false));
        assert_eq!(manager.observer_count(), 0);
    }

    #[test]
    fn update_for_another_account_is_ignored() {
        let manager = Rc::new(FakeIdentityManager::default());
        let queue = Rc::new(TaskQueue::default());
        manager.accounts.borrow_mut().push(account());
        let ctx = ArcAuthContext::new(manager.clone(), queue, account());
        manager.accounts.borrow_mut().clear();
        let result: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        ArcAuthContext::prepare(&ctx, Box::new(move |ok| *sink.borrow_mut() = Some(ok)));
        let other = CoreAccountInfo {
            account_id: CoreAccountId::from_string("other"),
            ..CoreAccountInfo::default()
        };
        manager.notify(IdentityEvent::RefreshTokenUpdatedForAccount(other));
        assert_eq!(*result.borrow(), None);
    }

    #[test]
    fn remove_access_token_from_cache_passes_the_token() {
        let manager = Rc::new(FakeIdentityManager::default());
        manager.accounts.borrow_mut().push(account());
        let queue = Rc::new(TaskQueue::default());
        let ctx = ArcAuthContext::new(manager.clone(), queue, account());
        ctx.borrow()
            .remove_access_token_from_cache(OAuthConsumerId::Sync, "token");
        assert_eq!(*manager.removed_tokens.borrow(), vec!["token".to_string()]);
    }
}
