// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_access_token_fetcher_frontend.{h,cc}`.
//!
//! The frontend lives on the UI thread. It owns the primary-account token
//! fetch and the callbacks waiting for it. The C++ observes
//! `signin::IdentityManager`. Here the owner forwards the events through
//! [`TrustedVaultAccessTokenFetcherFrontend::on_primary_account_changed`] and
//! [`TrustedVaultAccessTokenFetcherFrontend::on_identity_manager_shutdown`].
//! The C++ `PrimaryAccountAccessTokenFetcher` is behind the trait
//! [`IdentityManagerForFrontend`]. The C++ `BindPostTaskToCurrentDefault` posts
//! to the [`TaskQueue`] given to the constructor.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_trusted_vault_s1::trusted_vault_access_token_fetcher::{
    AccessTokenInfoOrError, FetchingError, TokenCallback,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

/// The part of `signin::IdentityManager` and of
/// `signin::PrimaryAccountAccessTokenFetcher` that the frontend uses.
pub trait IdentityManagerForFrontend {
    /// `GetPrimaryAccountInfo(signin::ConsentLevel::kSignin).account_id`.
    fn get_primary_account_id_for_signin(&self) -> CoreAccountId;

    /// Starts `signin::PrimaryAccountAccessTokenFetcher` with
    /// `kTrustedVaultFrontend`, `kWaitUntilAvailable` and `kSignin`. Calls
    /// `on_completed` with the error and the token info. Dropping the returned
    /// handle cancels the fetch, and then `on_completed` is never called.
    fn start_primary_account_access_token_fetch(
        &self,
        on_completed: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
    ) -> Box<dyn OngoingAccessTokenFetch>;
}

/// The handle of an ongoing `PrimaryAccountAccessTokenFetcher`. Dropping it
/// cancels the fetch.
pub trait OngoingAccessTokenFetch {}

/// Shared state of the frontend. Callbacks hold a `Weak` pointer to it.
struct FrontendState {
    identity_manager: Rc<dyn IdentityManagerForFrontend>,
    task_queue: TaskQueue,
    /// False after `on_identity_manager_shutdown`, as the observation is reset.
    observing: bool,
    /// Non-`None` iff a request is ongoing.
    ongoing_access_token_fetch: Option<Box<dyn OngoingAccessTokenFetch>>,
    /// Current primary account.
    primary_account: CoreAccountId,
    /// Callbacks passed to `fetch_access_token` that are not yet satisfied.
    pending_requests: Vec<TokenCallback<AccessTokenInfo>>,
}

/// `TrustedVaultAccessTokenFetcherFrontend`.
pub struct TrustedVaultAccessTokenFetcherFrontend {
    state: Rc<RefCell<FrontendState>>,
}

/// `base::WeakPtr<TrustedVaultAccessTokenFetcherFrontend>`. It does nothing
/// once the frontend is destroyed.
#[derive(Clone)]
pub struct WeakFrontend(Weak<RefCell<FrontendState>>);

/// Wraps `callback` so that it runs as a task of `queue`, as
/// `base::BindPostTaskToCurrentDefault` does.
fn post_callback<T: 'static>(queue: TaskQueue, callback: TokenCallback<T>) -> TokenCallback<T> {
    Box::new(move |result| {
        let _task = queue.post(move || callback(result));
    })
}

/// Runs and clears `pending_requests` with `result`. The state borrow must
/// not be held: the callbacks may destroy the frontend.
fn fulfill_pending_requests(
    state: &Rc<RefCell<FrontendState>>,
    result: AccessTokenInfoOrError<AccessTokenInfo>,
) {
    let pending = std::mem::take(&mut state.borrow_mut().pending_requests);
    for callback in pending {
        callback(result.clone());
    }
}

fn update_primary_account_if_needed(state: &Rc<RefCell<FrontendState>>) {
    let identity_manager = state.borrow().identity_manager.clone();
    let account_id = identity_manager.get_primary_account_id_for_signin();
    let old_fetch = {
        let mut inner = state.borrow_mut();
        if account_id == inner.primary_account {
            return;
        }
        let old_fetch = inner.ongoing_access_token_fetch.take();
        inner.primary_account = account_id;
        old_fetch
    };
    // Cancel the fetch outside the borrow.
    drop(old_fetch);
    // Fulfill the requests, which belong to the previous primary account.
    fulfill_pending_requests(state, Err(FetchingError::NotPrimaryAccount));
}

fn start_access_token_fetch(state: &Rc<RefCell<FrontendState>>) {
    let weak = Rc::downgrade(state);
    let on_completed: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)> =
        Box::new(move |error, access_token_info| {
            if let Some(state) = weak.upgrade() {
                on_access_token_fetch_completed(&state, error, access_token_info);
            }
        });
    let identity_manager = state.borrow().identity_manager.clone();
    let fetch = identity_manager.start_primary_account_access_token_fetch(on_completed);
    let mut inner = state.borrow_mut();
    debug_assert!(inner.ongoing_access_token_fetch.is_none());
    inner.ongoing_access_token_fetch = Some(fetch);
}

fn on_access_token_fetch_completed(
    state: &Rc<RefCell<FrontendState>>,
    error: GoogleServiceAuthError,
    access_token_info: AccessTokenInfo,
) {
    // The fetch is finished, so its handle is dropped. The handle is dropped
    // outside the borrow.
    let finished_fetch = state.borrow_mut().ongoing_access_token_fetch.take();
    drop(finished_fetch);
    if error.state() == State::None {
        fulfill_pending_requests(state, Ok(access_token_info));
    } else if error.is_persistent_error() {
        fulfill_pending_requests(state, Err(FetchingError::PersistentAuthError));
    } else {
        fulfill_pending_requests(state, Err(FetchingError::TransientAuthError));
    }
}

fn fetch_access_token(
    state: &Rc<RefCell<FrontendState>>,
    account_id: &CoreAccountId,
    callback: TokenCallback<AccessTokenInfo>,
) {
    let queue = state.borrow().task_queue.clone();
    // Always post `callback`, so that no path calls it synchronously.
    let async_callback = post_callback(queue, callback);
    {
        let mut inner = state.borrow_mut();
        if *account_id != inner.primary_account {
            // The requester may not know about a recent change of the primary
            // account yet, so the fetch fails with `NotPrimaryAccount`.
            drop(inner);
            async_callback(Err(FetchingError::NotPrimaryAccount));
            return;
        }
        inner.pending_requests.push(async_callback);
        if inner.ongoing_access_token_fetch.is_some() {
            return;
        }
    }
    start_access_token_fetch(state);
}

impl TrustedVaultAccessTokenFetcherFrontend {
    /// The constructor. Reads the current primary account at once.
    pub fn new(
        identity_manager: Rc<dyn IdentityManagerForFrontend>,
        task_queue: TaskQueue,
    ) -> Self {
        let state = Rc::new(RefCell::new(FrontendState {
            identity_manager,
            task_queue,
            observing: true,
            ongoing_access_token_fetch: None,
            primary_account: CoreAccountId::default(),
            pending_requests: Vec::new(),
        }));
        update_primary_account_if_needed(&state);
        Self { state }
    }

    /// `GetWeakPtr`. The pointer is invalid after the frontend is dropped.
    pub fn get_weak_ptr(&self) -> WeakFrontend {
        WeakFrontend(Rc::downgrade(&self.state))
    }

    /// `FetchAccessToken`. `callback` runs as a task of the queue, never
    /// during this call. Destroying the frontend does not run `callback`.
    pub fn fetch_access_token(
        &self,
        account_id: &CoreAccountId,
        callback: TokenCallback<AccessTokenInfo>,
    ) {
        fetch_access_token(&self.state, account_id, callback);
    }

    /// `OnPrimaryAccountChanged`, forwarded by the owner of the identity
    /// manager. Does nothing after the shutdown.
    pub fn on_primary_account_changed(&self) {
        if self.state.borrow().observing {
            update_primary_account_if_needed(&self.state);
        }
    }

    /// `OnIdentityManagerShutdown`, forwarded by the owner of the identity
    /// manager. Stops observing it.
    pub fn on_identity_manager_shutdown(&self) {
        self.state.borrow_mut().observing = false;
    }
}

impl WeakFrontend {
    /// Calls `fetch_access_token` on the frontend if it still exists. Otherwise
    /// `callback` is dropped without running. This is
    /// `FetchAccessTokenOnUIThread` of the impl: "leave request hanging".
    pub fn fetch_access_token(
        &self,
        account_id: &CoreAccountId,
        callback: TokenCallback<AccessTokenInfo>,
    ) {
        if let Some(state) = self.0.upgrade() {
            fetch_access_token(&state, account_id, callback);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use chromium_base::time::Time;
    use net_base_s2::net_error_list::ERR_FAILED;

    /// A fake of `signin::IdentityManager`: one primary account, and the
    /// access token requests that wait for a response. The C++ test uses
    /// `signin::IdentityTestEnvironment`.
    #[derive(Default)]
    struct FakeIdentityState {
        primary_account: CoreAccountId,
        next_id: u64,
        /// Requests waiting for a response, in the order they were started.
        waiting: BTreeMap<u64, Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>>,
    }

    struct FakeIdentityManager {
        state: Rc<RefCell<FakeIdentityState>>,
    }

    /// Cancels its request when dropped, as the C++ fetcher does.
    struct FakeOngoingFetch {
        id: u64,
        state: Weak<RefCell<FakeIdentityState>>,
    }

    impl OngoingAccessTokenFetch for FakeOngoingFetch {}

    impl Drop for FakeOngoingFetch {
        fn drop(&mut self) {
            if let Some(state) = self.state.upgrade() {
                let removed = state.borrow_mut().waiting.remove(&self.id);
                // Drop the callback outside the borrow.
                drop(removed);
            }
        }
    }

    impl IdentityManagerForFrontend for FakeIdentityManager {
        fn get_primary_account_id_for_signin(&self) -> CoreAccountId {
            self.state.borrow().primary_account.clone()
        }

        fn start_primary_account_access_token_fetch(
            &self,
            on_completed: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
        ) -> Box<dyn OngoingAccessTokenFetch> {
            let mut state = self.state.borrow_mut();
            let id = state.next_id;
            state.next_id += 1;
            state.waiting.insert(id, on_completed);
            Box::new(FakeOngoingFetch {
                id,
                state: Rc::downgrade(&self.state),
            })
        }
    }

    impl FakeIdentityManager {
        /// Responds to the first waiting request. Asserts that there is one.
        fn respond(&self, error: GoogleServiceAuthError, info: AccessTokenInfo) {
            let callback = {
                let mut state = self.state.borrow_mut();
                let first = state.waiting.keys().next().copied();
                let Some(id) = first else {
                    panic!("no access token request is waiting");
                };
                state.waiting.remove(&id)
            };
            if let Some(callback) = callback {
                callback(error, info);
            }
        }

        fn has_waiting_request(&self) -> bool {
            !self.state.borrow().waiting.is_empty()
        }
    }

    fn token_info(token: &str) -> AccessTokenInfo {
        AccessTokenInfo::new(token.to_owned(), Time::UNIX_EPOCH, String::new())
    }

    /// A callback that records its result in `results`.
    fn recording_callback(
        results: &Rc<RefCell<Vec<AccessTokenInfoOrError<AccessTokenInfo>>>>,
    ) -> TokenCallback<AccessTokenInfo> {
        let results = Rc::clone(results);
        Box::new(move |result| results.borrow_mut().push(result))
    }

    struct Fixture {
        queue: TaskQueue,
        identity: Rc<FakeIdentityManager>,
        frontend: TrustedVaultAccessTokenFetcherFrontend,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let identity = Rc::new(FakeIdentityManager {
                state: Rc::new(RefCell::new(FakeIdentityState::default())),
            });
            let frontend =
                TrustedVaultAccessTokenFetcherFrontend::new(identity.clone(), queue.clone());
            Self {
                queue,
                identity,
                frontend,
            }
        }

        /// Makes `email` the primary account and tells the frontend, as the
        /// `IdentityManager` observer would.
        fn make_primary_account_available(&self, email: &str) -> CoreAccountId {
            let account_id = CoreAccountId::from_string(email);
            self.identity.state.borrow_mut().primary_account = account_id.clone();
            self.frontend.on_primary_account_changed();
            account_id
        }

        /// An account that is not the primary one.
        fn make_account_available(&self, email: &str) -> CoreAccountId {
            CoreAccountId::from_string(email)
        }
    }

    #[test]
    fn should_fetch_access_token_for_primary_account() {
        let fixture = Fixture::new();
        let account_id = fixture.make_primary_account_available("test@gmail.com");
        let results = Rc::new(RefCell::new(Vec::new()));
        fixture
            .frontend
            .fetch_access_token(&account_id, recording_callback(&results));
        // The callback is posted, not run inside the response.
        fixture.identity.respond(
            GoogleServiceAuthError::auth_error_none(),
            token_info("access_token"),
        );
        assert!(results.borrow().is_empty());
        fixture.queue.run_until_idle();
        let results = results.borrow();
        assert_eq!(results.len(), 1);
        assert_eq!(
            results[0].as_ref().map(|i| i.token.as_str()),
            Ok("access_token")
        );
    }

    #[test]
    fn should_fetch_access_token_for_unconsented_primary_account() {
        // The C++ test sets the primary account with kSignin consent, the same
        // as the test above.
        let fixture = Fixture::new();
        let account_id = fixture.make_primary_account_available("test@gmail.com");
        let results = Rc::new(RefCell::new(Vec::new()));
        fixture
            .frontend
            .fetch_access_token(&account_id, recording_callback(&results));
        fixture.identity.respond(
            GoogleServiceAuthError::auth_error_none(),
            token_info("access_token"),
        );
        assert!(results.borrow().is_empty());
        fixture.queue.run_until_idle();
        let results = results.borrow();
        assert_eq!(
            results[0].as_ref().map(|i| i.token.as_str()),
            Ok("access_token")
        );
    }

    #[test]
    fn should_reject_fetch_attempt_for_non_primary_account() {
        let fixture = Fixture::new();
        fixture.make_primary_account_available("test1@gmail.com");
        let secondary = fixture.make_account_available("test2@gmail.com");
        let results = Rc::new(RefCell::new(Vec::new()));
        fixture
            .frontend
            .fetch_access_token(&secondary, recording_callback(&results));
        // The rejection is posted, never synchronous.
        assert!(results.borrow().is_empty());
        fixture.queue.run_until_idle();
        assert_eq!(
            *results.borrow(),
            vec![Err(FetchingError::NotPrimaryAccount)]
        );
    }

    #[test]
    fn should_reply_on_unsuccessful_fetch_attempt_with_transient_auth_error() {
        let fixture = Fixture::new();
        let account_id = fixture.make_primary_account_available("test@gmail.com");
        let results = Rc::new(RefCell::new(Vec::new()));
        fixture
            .frontend
            .fetch_access_token(&account_id, recording_callback(&results));
        fixture.identity.respond(
            GoogleServiceAuthError::from_connection_error(ERR_FAILED),
            AccessTokenInfo::default(),
        );
        assert!(results.borrow().is_empty());
        fixture.queue.run_until_idle();
        assert_eq!(
            *results.borrow(),
            vec![Err(FetchingError::TransientAuthError)]
        );
    }

    #[test]
    fn should_reply_on_unsuccessful_fetch_attempt_with_persistent_auth_error() {
        let fixture = Fixture::new();
        let account_id = fixture.make_primary_account_available("test@gmail.com");
        let results = Rc::new(RefCell::new(Vec::new()));
        fixture
            .frontend
            .fetch_access_token(&account_id, recording_callback(&results));
        fixture.identity.respond(
            GoogleServiceAuthError::from_unexpected_service_response("error"),
            AccessTokenInfo::default(),
        );
        assert!(results.borrow().is_empty());
        fixture.queue.run_until_idle();
        assert_eq!(
            *results.borrow(),
            vec![Err(FetchingError::PersistentAuthError)]
        );
    }

    #[test]
    fn should_allow_multiple_fetches() {
        let fixture = Fixture::new();
        let account_id = fixture.make_primary_account_available("test@gmail.com");
        let results1 = Rc::new(RefCell::new(Vec::new()));
        let results2 = Rc::new(RefCell::new(Vec::new()));
        fixture
            .frontend
            .fetch_access_token(&account_id, recording_callback(&results1));
        // A second fetch starts before the first one completes. It joins the
        // ongoing request.
        fixture
            .frontend
            .fetch_access_token(&account_id, recording_callback(&results2));
        assert!(fixture.identity.has_waiting_request());
        fixture.identity.respond(
            GoogleServiceAuthError::auth_error_none(),
            token_info("access_token"),
        );
        assert!(!fixture.identity.has_waiting_request());
        assert!(results1.borrow().is_empty());
        assert!(results2.borrow().is_empty());
        fixture.queue.run_until_idle();
        assert_eq!(
            results1.borrow()[0].as_ref().map(|i| i.token.as_str()),
            Ok("access_token")
        );
        assert_eq!(
            results2.borrow()[0].as_ref().map(|i| i.token.as_str()),
            Ok("access_token")
        );
    }

    #[test]
    fn should_handle_destruction_when_fulfilling_pending_requests() {
        let queue = TaskQueue::default();
        let identity = Rc::new(FakeIdentityManager {
            state: Rc::new(RefCell::new(FakeIdentityState::default())),
        });
        let frontend = TrustedVaultAccessTokenFetcherFrontend::new(identity.clone(), queue.clone());
        let account_id = CoreAccountId::from_string("test1@gmail.com");
        identity.state.borrow_mut().primary_account = account_id.clone();
        frontend.on_primary_account_changed();

        // The frontend is shared, so the first callback can destroy it.
        let frontend_slot = Rc::new(RefCell::new(Some(frontend)));
        let outcomes = Rc::new(RefCell::new(Vec::new()));
        let first = {
            let frontend_slot = Rc::clone(&frontend_slot);
            let outcomes = Rc::clone(&outcomes);
            Box::new(move |result: AccessTokenInfoOrError<AccessTokenInfo>| {
                outcomes.borrow_mut().push(("first", result));
                // Destroying the frontend inside the callback must not stop the
                // other callbacks.
                drop(frontend_slot.borrow_mut().take());
            }) as TokenCallback<AccessTokenInfo>
        };
        let second = {
            let outcomes = Rc::clone(&outcomes);
            Box::new(move |result: AccessTokenInfoOrError<AccessTokenInfo>| {
                outcomes.borrow_mut().push(("second", result));
            }) as TokenCallback<AccessTokenInfo>
        };
        {
            let slot = frontend_slot.borrow();
            let frontend = slot.as_ref().expect("frontend");
            frontend.fetch_access_token(&account_id, first);
            frontend.fetch_access_token(&account_id, second);
        }
        // No callback runs inside the response.
        identity.respond(
            GoogleServiceAuthError::from_unexpected_service_response("error"),
            AccessTokenInfo::default(),
        );
        assert!(outcomes.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(
            *outcomes.borrow(),
            vec![
                ("first", Err(FetchingError::PersistentAuthError)),
                ("second", Err(FetchingError::PersistentAuthError)),
            ]
        );
        assert!(frontend_slot.borrow().is_none());
    }
}
