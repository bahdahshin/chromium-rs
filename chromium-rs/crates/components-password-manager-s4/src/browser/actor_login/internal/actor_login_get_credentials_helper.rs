// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/internal/actor_login_get_credentials_helper.h`
//! and `actor_login_get_credentials_helper.cc`.
//!
//! The helper runs every fetcher, waits for all of them, merges the credentials
//! and reports the result once. The C++ `PostTask` calls run on the task queue
//! that the caller passes in, which replaces `SequencedTaskRunner::GetCurrentDefault()`.
//! The C++ `base::BarrierCallback` is a closure that counts the results. The
//! `WeakPtr` of the helper is a `Weak` pointer to its shared state.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use components_password_manager_s2::browser::actor_login::actor_login_types::{
    ActorLoginError, Credential, CredentialType, CredentialsOrError,
};
use components_password_manager_s2::browser::actor_login::internal::actor_login_credentials_fetcher::{
    ActorLoginCredentialsFetcher, Status,
};

use super::actor_login_metrics_helper_interface::ActorLoginMetricsHelperInterface;

/// `ActorLoginGetCredentialsHelper::GetCredentialsCallback`: receives the
/// credentials or the error, and whether the permissions of several credentials
/// conflict.
pub type GetCredentialsCallback = Box<dyn FnOnce(CredentialsOrError, bool)>;

/// `ActorLoginGetCredentialsHelper::FetchResult`: the credentials of one fetcher,
/// and its status.
struct FetchResult {
    credentials: Vec<Credential>,
    status: Status,
}

/// The state that the callbacks of the fetchers reach through a `Weak` pointer.
struct Shared {
    /// Owned by the delegate; the helper keeps a shared handle.
    metrics_helper: Rc<RefCell<dyn ActorLoginMetricsHelperInterface>>,
    callback: Option<GetCredentialsCallback>,
    task_runner: TaskQueue,
}

/// The count of the results that the barrier has collected.
struct Barrier {
    expected: usize,
    results: Vec<FetchResult>,
    shared: Weak<RefCell<Shared>>,
}

/// `actor_login::ActorLoginGetCredentialsHelper`.
pub struct ActorLoginGetCredentialsHelper {
    /// The fetchers stay alive until the helper is destroyed. They are not read
    /// after the start, so the fields are kept by name only.
    _fetchers: Vec<Box<dyn ActorLoginCredentialsFetcher>>,
    /// The state that the callbacks reach. Dropping the helper makes them do
    /// nothing, as the C++ weak pointer does.
    _shared: Rc<RefCell<Shared>>,
}

impl ActorLoginGetCredentialsHelper {
    /// Starts all `fetchers`. `callback` runs once, on `task_runner`, after all
    /// of them have returned. With no fetchers, it runs with an empty list.
    pub fn new(
        mut fetchers: Vec<Box<dyn ActorLoginCredentialsFetcher>>,
        metrics_helper: Rc<RefCell<dyn ActorLoginMetricsHelperInterface>>,
        callback: GetCredentialsCallback,
        task_runner: TaskQueue,
    ) -> Self {
        let shared = Rc::new(RefCell::new(Shared {
            metrics_helper,
            callback: Some(callback),
            task_runner,
        }));

        if fetchers.is_empty() {
            let shared_for_post = shared.clone();
            // The callback is posted, not run here, as in C++.
            let task_runner = shared.borrow().task_runner.clone();
            task_runner.post(move || Self::run_callback(&shared_for_post, Ok(Vec::new()), false));
            return Self {
                _fetchers: fetchers,
                _shared: shared,
            };
        }

        let barrier = Rc::new(RefCell::new(Barrier {
            expected: fetchers.len(),
            results: Vec::new(),
            shared: Rc::downgrade(&shared),
        }));
        for fetcher in fetchers.iter_mut() {
            let barrier = barrier.clone();
            fetcher.fetch(Box::new(move |credentials, status| {
                Self::on_fetch_result(
                    &barrier,
                    FetchResult {
                        credentials,
                        status,
                    },
                );
            }));
        }
        Self {
            _fetchers: fetchers,
            _shared: shared,
        }
    }

    /// The barrier closure: once every fetcher has reported, the results are
    /// handled, unless the helper has been destroyed.
    fn on_fetch_result(barrier: &Rc<RefCell<Barrier>>, result: FetchResult) {
        let ready = {
            let mut barrier = barrier.borrow_mut();
            barrier.results.push(result);
            (barrier.results.len() == barrier.expected)
                .then(|| (std::mem::take(&mut barrier.results), barrier.shared.clone()))
        };
        if let Some((results, shared)) = ready {
            if let Some(shared) = shared.upgrade() {
                Self::on_all_fetches_completed(&shared, results);
            }
        }
    }

    /// `OnAllFetchesCompleted`: posts the result, or the error, to the callback.
    fn on_all_fetches_completed(shared: &Rc<RefCell<Shared>>, results: Vec<FetchResult>) {
        let fetched_credentials = results.iter().any(|result| !result.credentials.is_empty());
        if !fetched_credentials {
            let error_or_empty = Self::get_error_or_no_credentials(&results);
            Self::post_callback(shared, error_or_empty, false);
            return;
        }
        let (credentials, duplicate_permissions) = Self::merge_credentials(shared, results);
        Self::post_callback(shared, Ok(credentials), duplicate_permissions);
    }

    /// Posts the callback to the task queue. It is taken out of the state, so
    /// that it runs once.
    fn post_callback(shared: &Rc<RefCell<Shared>>, result: CredentialsOrError, duplicate: bool) {
        let task_runner = shared.borrow().task_runner.clone();
        let shared = shared.clone();
        task_runner.post(move || Self::run_callback(&shared, result, duplicate));
    }

    /// Runs the callback that `post_callback` posted.
    fn run_callback(shared: &Rc<RefCell<Shared>>, result: CredentialsOrError, duplicate: bool) {
        let callback = shared.borrow_mut().callback.take();
        if let Some(callback) = callback {
            callback(result, duplicate);
        }
    }

    /// `GetErrorOrNoCredentials`: the error if any fetcher refused filling, and
    /// no credentials otherwise.
    fn get_error_or_no_credentials(results: &[FetchResult]) -> CredentialsOrError {
        for result in results {
            if result.status == Status::FillingNotAllowed {
                return Err(ActorLoginError::FillingNotAllowed);
            }
        }
        Ok(Vec::new())
    }

    /// `MergeCredentials`: the federated credentials first, one credential per
    /// username, and the permission rules. Returns the credentials and whether
    /// several of them had a permission.
    fn merge_credentials(
        shared: &Rc<RefCell<Shared>>,
        results: Vec<FetchResult>,
    ) -> (Vec<Credential>, bool) {
        let flattened: Vec<Credential> = results
            .into_iter()
            .flat_map(|result| result.credentials)
            .collect();

        // Federated credentials have higher priority than password credentials.
        // The order inside each type is kept, as `std::stable_partition` does.
        let (federated, password): (Vec<Credential>, Vec<Credential>) = flattened
            .into_iter()
            .partition(|credential| credential.credential_type == CredentialType::Federated);

        let mut credentials: Vec<Credential> = Vec::new();
        let mut username_to_index: HashMap<String, usize> = HashMap::new();
        // Remove duplicates by keeping only the first credential with a given
        // username. This keeps the highest priority credential.
        for credential in federated.into_iter().chain(password) {
            match username_to_index.get(&credential.username) {
                None => {
                    username_to_index.insert(credential.username.clone(), credentials.len());
                    credentials.push(credential);
                }
                Some(&index) => {
                    shared
                        .borrow()
                        .metrics_helper
                        .borrow_mut()
                        .record_deduplication_occurred(true);
                    if let Some(kept) = credentials.get_mut(index) {
                        kept.has_persistent_permission |= credential.has_persistent_permission;
                    }
                }
            }
        }

        let permission_count = credentials
            .iter()
            .filter(|credential| credential.has_persistent_permission)
            .count();
        if permission_count == 1 {
            let approved = credentials
                .iter()
                .find(|credential| credential.has_persistent_permission)
                .cloned();
            return (approved.into_iter().collect(), false);
        }

        let conflicting_permissions = permission_count > 1;
        // Several credentials with a permission are a merge conflict. All the
        // permissions are discarded, so that the user can resolve the conflict.
        if conflicting_permissions {
            for credential in credentials.iter_mut() {
                credential.has_persistent_permission = false;
            }
        }
        (credentials, conflicting_permissions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_password_manager_s2::browser::actor_login::internal::actor_login_credentials_fetcher::FetchResultCallback;

    /// `MockActorLoginMetricsHelper`: records the calls of `RecordDeduplicationOccurred`.
    #[derive(Default)]
    struct MockMetrics {
        deduplication_calls: Vec<bool>,
    }

    impl ActorLoginMetricsHelperInterface for MockMetrics {
        fn record_deduplication_occurred(&mut self, deduplication_occurred: bool) {
            self.deduplication_calls.push(deduplication_occurred);
        }
    }

    /// `FakeCredentialsFetcher`: posts its credentials to the task queue.
    struct FakeCredentialsFetcher {
        queue: TaskQueue,
        credentials: Vec<Credential>,
        status: Status,
    }

    impl ActorLoginCredentialsFetcher for FakeCredentialsFetcher {
        fn fetch(&mut self, callback: FetchResultCallback) {
            let credentials = std::mem::take(&mut self.credentials);
            let status = self.status;
            self.queue.post(move || callback(credentials, status));
        }
    }

    fn fetcher(
        queue: &TaskQueue,
        credentials: Vec<Credential>,
        status: Status,
    ) -> Box<dyn ActorLoginCredentialsFetcher> {
        Box::new(FakeCredentialsFetcher {
            queue: queue.clone(),
            credentials,
            status,
        })
    }

    fn cred(username: &str, credential_type: CredentialType, permission: bool) -> Credential {
        Credential {
            username: username.to_string(),
            credential_type,
            has_persistent_permission: permission,
            ..Credential::default()
        }
    }

    fn password(username: &str) -> Credential {
        cred(username, CredentialType::Password, false)
    }

    fn federated(username: &str) -> Credential {
        cred(username, CredentialType::Federated, false)
    }

    /// `Credential` has no `PartialEq`, so the tests compare the id and the
    /// fields that they set.
    fn same(actual: &Credential, expected: &Credential) -> bool {
        actual.id == expected.id
            && actual.username == expected.username
            && actual.credential_type == expected.credential_type
            && actual.has_persistent_permission == expected.has_persistent_permission
    }

    /// `ElementsAre(...)`: the same credentials, in the same order.
    fn assert_elements_are(actual: &[Credential], expected: &[&Credential]) {
        assert_eq!(actual.len(), expected.len());
        for (actual, expected) in actual.iter().zip(expected) {
            assert!(same(actual, expected), "unexpected credential");
        }
    }

    /// `UnorderedElementsAre(...)`.
    fn assert_unordered_elements_are(actual: &[Credential], expected: &[&Credential]) {
        assert_eq!(actual.len(), expected.len());
        for expected in expected {
            assert!(actual.iter().any(|actual| same(actual, expected)));
        }
    }

    type Outcome = Rc<RefCell<Option<(CredentialsOrError, bool)>>>;

    /// Starts a helper with `fetchers`, and returns the slot of its callback
    /// and the helper. The tests run the queue, as `future.Wait()` does.
    fn start(
        queue: &TaskQueue,
        metrics: &Rc<RefCell<MockMetrics>>,
        fetchers: Vec<Box<dyn ActorLoginCredentialsFetcher>>,
    ) -> (Outcome, ActorLoginGetCredentialsHelper) {
        let outcome: Outcome = Rc::new(RefCell::new(None));
        let slot = outcome.clone();
        let helper = ActorLoginGetCredentialsHelper::new(
            fetchers,
            metrics.clone(),
            Box::new(move |result, duplicate_permissions| {
                *slot.borrow_mut() = Some((result, duplicate_permissions));
            }),
            queue.clone(),
        );
        (outcome, helper)
    }

    /// Runs the queue, and returns the credentials of the callback.
    fn run_for_credentials(
        queue: &TaskQueue,
        metrics: &Rc<RefCell<MockMetrics>>,
        fetchers: Vec<Box<dyn ActorLoginCredentialsFetcher>>,
    ) -> Vec<Credential> {
        let (outcome, _helper) = start(queue, metrics, fetchers);
        queue.run_until_idle();
        let (result, _) = outcome.take().expect("the callback ran");
        result.expect("the credentials were returned")
    }

    #[test]
    fn two_fetchers_both_return_empty_credentials_returns_empty_credentials() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let fetchers = vec![
            fetcher(&queue, Vec::new(), Status::Success),
            fetcher(&queue, Vec::new(), Status::Success),
        ];
        let (outcome, _helper) = start(&queue, &metrics, fetchers);
        queue.run_until_idle();
        let (result, _) = outcome.take().expect("the callback ran");
        assert!(result.expect("success").is_empty());
    }

    #[test]
    fn two_fetchers_both_return_different_credentials_returns_all_credentials() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1 = password("user1");
        let user2 = federated("user2");
        let fetchers = vec![
            fetcher(&queue, vec![user1.clone()], Status::Success),
            fetcher(&queue, vec![user2.clone()], Status::Success),
        ];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        // Federated credentials come first.
        assert_elements_are(&credentials, &[&user2, &user1]);
    }

    #[test]
    fn one_fetcher_returns_multiple_credentials_merges_on_same_username() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let password_credential = password("user");
        let federated_credential = federated("user");
        let fetchers = vec![fetcher(
            &queue,
            vec![password_credential, federated_credential.clone()],
            Status::Success,
        )];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        assert_elements_are(&credentials, &[&federated_credential]);
    }

    #[test]
    fn one_fetcher_returns_multiple_credentials_merges_on_same_username_and_keeps_other_usernames()
    {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1_password = password("user1");
        let user2_federated = federated("user2");
        let user3_password = password("user3");
        let user3_federated = federated("user3");
        let fetchers = vec![fetcher(
            &queue,
            vec![
                user1_password.clone(),
                user2_federated.clone(),
                user3_password,
                user3_federated.clone(),
            ],
            Status::Success,
        )];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        // Federated credentials come first.
        assert_elements_are(
            &credentials,
            &[&user2_federated, &user3_federated, &user1_password],
        );
    }

    #[test]
    fn two_fetchers_both_return_credentials_merges_on_same_username() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1_password = password("user1");
        let user1_federated = federated("user1");
        let fetchers = vec![
            fetcher(&queue, vec![user1_password], Status::Success),
            fetcher(&queue, vec![user1_federated.clone()], Status::Success),
        ];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        assert_elements_are(&credentials, &[&user1_federated]);
    }

    #[test]
    fn two_fetchers_both_return_credentials_merges_permissions_for_same_username() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1_no_permission = cred("user1", CredentialType::Password, false);
        let user1_permission = cred("user1", CredentialType::Password, true);
        let fetchers = vec![fetcher(
            &queue,
            vec![user1_no_permission, user1_permission],
            Status::Success,
        )];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        assert_eq!(credentials.len(), 1);
        assert!(credentials[0].has_persistent_permission);
    }

    #[test]
    fn one_fetcher_returns_multiple_credentials_one_permission_returns_only_credential_with_permission(
    ) {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1 = cred("user1", CredentialType::Password, true);
        let user2 = cred("user2", CredentialType::Password, false);
        let fetchers = vec![fetcher(&queue, vec![user1.clone(), user2], Status::Success)];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        assert_elements_are(&credentials, &[&user1]);
    }

    #[test]
    fn one_fetcher_returns_multiple_credentials_multiple_permissions_drops_all_permissions() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1 = cred("user1", CredentialType::Password, true);
        let user2 = cred("user2", CredentialType::Password, true);
        let fetchers = vec![fetcher(&queue, vec![user1, user2], Status::Success)];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        assert_eq!(credentials.len(), 2);
        for credential in &credentials {
            assert!(!credential.has_persistent_permission);
        }
    }

    #[test]
    fn two_fetchers_one_returns_filling_not_allowed_one_returns_empty_credentials_returns_error() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        // The first fetcher succeeds, the second refuses the filling.
        let fetchers = vec![
            fetcher(&queue, Vec::new(), Status::Success),
            fetcher(&queue, Vec::new(), Status::FillingNotAllowed),
        ];
        let (outcome, _helper) = start(&queue, &metrics, fetchers);
        queue.run_until_idle();
        let (result, _) = outcome.take().expect("the callback ran");
        assert!(matches!(result, Err(ActorLoginError::FillingNotAllowed)));
    }

    #[test]
    fn two_fetchers_one_returns_filling_not_allowed_one_returns_credentials_returns_credentials() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1 = password("user1");
        let fetchers = vec![
            fetcher(&queue, vec![user1.clone()], Status::Success),
            fetcher(&queue, Vec::new(), Status::FillingNotAllowed),
        ];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        assert_unordered_elements_are(&credentials, &[&user1]);
    }

    #[test]
    fn one_fetcher_returns_multiple_credentials_ranks_credentials() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1 = password("user1");
        let user2 = password("user2");
        let user3 = federated("user3");
        let user4 = federated("user4");
        let fetchers = vec![fetcher(
            &queue,
            vec![user1.clone(), user2.clone(), user3.clone(), user4.clone()],
            Status::Success,
        )];
        let credentials = run_for_credentials(&queue, &metrics, fetchers);
        // Federated credentials come first and keep their relative order.
        // Password credentials come after and keep their relative order.
        assert_elements_are(&credentials, &[&user3, &user4, &user1, &user2]);
    }

    #[test]
    fn record_deduplication_metrics() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1_password = password("user1");
        let user1_federated = federated("user1");
        let fetchers = vec![fetcher(
            &queue,
            vec![user1_password, user1_federated],
            Status::Success,
        )];
        let (outcome, _helper) = start(&queue, &metrics, fetchers);
        queue.run_until_idle();
        assert!(outcome.take().is_some());
        assert_eq!(metrics.borrow().deduplication_calls, vec![true]);
    }

    #[test]
    fn multiple_permissions_informs_conflict_detected() {
        let queue = TaskQueue::default();
        let metrics = Rc::new(RefCell::new(MockMetrics::default()));
        let user1 = cred("user1", CredentialType::Password, true);
        let user2 = cred("user2", CredentialType::Password, true);
        let fetchers = vec![fetcher(&queue, vec![user1, user2], Status::Success)];
        let (outcome, _helper) = start(&queue, &metrics, fetchers);
        queue.run_until_idle();
        let (result, conflicting_permissions) = outcome.take().expect("the callback ran");
        assert!(result.is_ok());
        assert!(conflicting_permissions);
    }
}
