// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/bulk_leak_check_service.{h,cc}`.
//!
//! The service checks many username and password pairs against the leak
//! database. It creates one bulk check at a time through a
//! [`LeakDetectionCheckFactory`], and the check reports its results back
//! through a delegate that the service hands to the factory.
//!
//! ## Re-entrancy
//!
//! The check may call its delegate while the service is calling the check,
//! for example when creating the check already fails, or when a credential
//! finishes inside `check_credentials`. The state lives in an
//! `Rc<RefCell<Inner>>`, and the delegate is a `Weak` handle to it. No
//! `RefCell` borrow is held while the check, the factory or an observer runs.
//!
//! While the check is in a call, it is taken out of its slot, and the
//! service keeps an estimate of its pending count: the count before the call
//! plus the credentials that were appended, minus the credentials that finish
//! during the call. Calls to [`BulkLeakCheckService::check_username_password_pairs`]
//! that arrive during such a call are queued, and they run when the outer call
//! returns.
//!
//! ## Differences from the C++
//!
//! - The C++ default factory `LeakDetectionCheckFactoryImpl` is not ported
//!   yet. The factory is a parameter of [`BulkLeakCheckService::new`].
//! - The UMA calls are records in [`Histograms`], and the elapsed time is read
//!   from a [`Clock`]. Both are parameters of the constructor.
//! - `KeyedService` is not implemented. [`BulkLeakCheckService::shutdown`] is
//!   the `Shutdown()` of the service.
//! - The identity manager and the URL loader factory are shared through `Rc`.
//!   After [`BulkLeakCheckService::shutdown`] no new check is created, since the
//!   C++ passes a null URL loader factory to the factory.
//! - [`State`] and [`BulkLeakCheckServiceObserver`] are defined here, with the
//!   same names as in `bulk_leak_check_service_interface`, which is ported in
//!   another crate.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::{
    IsLeaked, LeakDetectionError,
};
use components_password_manager_s1::browser::leak_detection::leak_detection_check_factory::LeakDetectionCheckFactory;
use components_password_manager_s2::browser::leak_detection::bulk_leak_check_delegate_interface::BulkLeakCheckDelegateInterface;
use components_password_manager_s4::browser::leak_detection::bulk_leak_check::{
    BulkLeakCheck as BulkLeakCheckTrait, LeakCheckCredential,
};
use components_password_manager_s7::password_manager_client::LeakDetectionInitiator;

/// `PasswordManager.BulkCheck.Time`, in milliseconds.
pub const BULK_CHECK_TIME: &str = "PasswordManager.BulkCheck.Time";
/// `PasswordManager.BulkCheck.CheckedCredentials`.
pub const BULK_CHECK_CHECKED_CREDENTIALS: &str = "PasswordManager.BulkCheck.CheckedCredentials";
/// `PasswordManager.BulkCheck.LeaksFound`.
pub const BULK_CHECK_LEAKS_FOUND: &str = "PasswordManager.BulkCheck.LeaksFound";

/// `BulkLeakCheckServiceInterface::State`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// The service is idle and there was no previous error.
    #[default]
    Idle,
    /// The service is checking some credentials.
    Running,
    /// `Cancel()` aborted the running check.
    Canceled,
    /// The user isn't signed-in to Chrome.
    SignedOut,
    /// Error obtaining an access token.
    TokenRequestFailure,
    /// Error in hashing/encrypting for the request.
    HashingFailure,
    /// Error related to network.
    NetworkError,
    /// Error related to the password leak Google service.
    ServiceError,
    /// Error related to the quota limit of the password leak Google service.
    QuotaLimit,
}

/// `BulkLeakCheckServiceInterface::Observer`. `OnBulkCheckServiceShutDown()`
/// has a default body in C++, which does nothing.
pub trait BulkLeakCheckServiceObserver {
    /// `OnStateChanged(state)`.
    fn on_state_changed(&self, state: State);

    /// `OnCredentialDone(credential, is_leaked)`.
    fn on_credential_done(&self, credential: &LeakCheckCredential, is_leaked: IsLeaked);

    /// `OnBulkCheckServiceShutDown()`.
    fn on_bulk_check_service_shut_down(&self) {}
}

/// `BulkLeakCheckService::MetricsReporter`: collects the UMA about one check.
/// The histograms are recorded when the reporter is dropped.
struct MetricsReporter {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    start: TimeTicks,
    credential_count: usize,
    leaked_credential_count: usize,
    error_or_canceled: bool,
}

impl MetricsReporter {
    fn new(clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        let start = clock.now_ticks();
        Self {
            clock,
            histograms,
            start,
            credential_count: 0,
            leaked_credential_count: 0,
            error_or_canceled: false,
        }
    }

    /// `OnStartCheck(credential_count)`.
    fn on_start_check(&mut self, credential_count: usize) {
        self.credential_count = self.credential_count.saturating_add(credential_count);
    }

    /// `OnCredentialChecked(is_leaked)`.
    fn on_credential_checked(&mut self, is_leaked: IsLeaked) {
        if is_leaked.0 {
            self.leaked_credential_count = self.leaked_credential_count.saturating_add(1);
        }
    }

    /// `OnCancelCheck()`.
    fn on_cancel_check(&mut self) {
        self.error_or_canceled = true;
    }

    /// `OnError(error)`.
    fn on_error(&mut self, _error: LeakDetectionError) {
        self.error_or_canceled = true;
    }
}

impl Drop for MetricsReporter {
    /// `~MetricsReporter()`: records nothing when no credential was checked, or
    /// when the check ended with an error or was canceled.
    fn drop(&mut self) {
        if self.credential_count == 0 || self.error_or_canceled {
            return;
        }
        let elapsed = (self.clock.now_ticks() - self.start).in_millis();
        self.histograms.record(BULK_CHECK_TIME, elapsed);
        self.histograms.record(
            BULK_CHECK_CHECKED_CREDENTIALS,
            i64::try_from(self.credential_count).unwrap_or(i64::MAX),
        );
        self.histograms.record(
            BULK_CHECK_LEAKS_FOUND,
            i64::try_from(self.leaked_credential_count).unwrap_or(i64::MAX),
        );
    }
}

/// The part of the service that the check calls back into. It is implemented
/// by the `RefCell` of the service state, and a delegate holds it weakly.
trait DelegateSink {
    fn finished_credential(&self, credential: LeakCheckCredential, is_leaked: IsLeaked);
    fn error(&self, error: LeakDetectionError);
}

/// `BulkLeakCheckService` as a `BulkLeakCheckDelegateInterface`. The factory
/// receives it, and the check keeps a clone. Calls after the service has been
/// dropped do nothing.
#[derive(Clone)]
pub struct BulkLeakCheckDelegateHandle {
    sink: Weak<dyn DelegateSink>,
}

impl BulkLeakCheckDelegateInterface for BulkLeakCheckDelegateHandle {
    type Credential = LeakCheckCredential;

    fn on_finished_credential(&mut self, credential: LeakCheckCredential, is_leaked: IsLeaked) {
        if let Some(sink) = self.sink.upgrade() {
            sink.finished_credential(credential, is_leaked);
        }
    }

    fn on_error(&mut self, error: LeakDetectionError) {
        if let Some(sink) = self.sink.upgrade() {
            sink.error(error);
        }
    }
}

/// The factory that the service needs: the bulk check is created with a
/// [`BulkLeakCheckDelegateHandle`], an identity manager and a URL loader factory.
pub trait BulkCheckFactory:
    LeakDetectionCheckFactory<
        BulkLeakCheckDelegate = BulkLeakCheckDelegateHandle,
        BulkLeakCheck = dyn BulkLeakCheckTrait<LeakDetectionInitiator>,
    > + 'static
where
    Self::IdentityManager: 'static,
    Self::UrlLoaderFactory: 'static,
{
}

impl<T> BulkCheckFactory for T
where
    T: LeakDetectionCheckFactory<
            BulkLeakCheckDelegate = BulkLeakCheckDelegateHandle,
            BulkLeakCheck = dyn BulkLeakCheckTrait<LeakDetectionInitiator>,
        > + 'static,
    T::IdentityManager: 'static,
    T::UrlLoaderFactory: 'static,
{
}

/// The check that is out for a call of the service, see the module docs.
struct Calling {
    epoch: u64,
    pending: usize,
}

/// The state of the service, shared with the delegate.
struct Inner<F: LeakDetectionCheckFactory> {
    /// The factory. Shared, so that it can be called without a borrow of this.
    factory: Rc<F>,
    identity_manager: Option<Rc<F::IdentityManager>>,
    url_loader_factory: Option<Rc<F::UrlLoaderFactory>>,
    /// `bulk_leak_check_`, when no call of the check is in progress.
    check: Option<Box<dyn BulkLeakCheckTrait<LeakDetectionInitiator>>>,
    /// Increased each time the check is reset. A call of an older check drops
    /// its check when it returns.
    check_epoch: u64,
    /// Set while the check is out for a call.
    calling: Option<Calling>,
    /// Calls to append credentials that came in during a call of the check.
    deferred: Vec<(LeakDetectionInitiator, Vec<LeakCheckCredential>)>,
    /// `metrics_reporter_`.
    metrics: Option<MetricsReporter>,
    state: State,
    /// `observers_`.
    observers: Vec<Rc<dyn BulkLeakCheckServiceObserver>>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
}

/// `BulkLeakCheckService`: checks many username and password pairs at once.
pub struct BulkLeakCheckService<F: BulkCheckFactory> {
    inner: Rc<RefCell<Inner<F>>>,
}

/// Pending credentials of the check, as the check reports them: the estimate
/// during a call, else the count of the parked check.
fn pending_count<F: LeakDetectionCheckFactory>(inner: &Inner<F>) -> usize {
    if let Some(calling) = inner.calling.as_ref() {
        if calling.epoch == inner.check_epoch {
            return calling.pending;
        }
    }
    inner
        .check
        .as_ref()
        .map_or(0, |check| check.get_pending_checks_count())
}

/// True if a check exists: parked, or out for a call that is still current.
fn check_present<F: LeakDetectionCheckFactory>(inner: &Inner<F>) -> bool {
    inner.check.is_some()
        || inner
            .calling
            .as_ref()
            .is_some_and(|calling| calling.epoch == inner.check_epoch)
}

/// `bulk_leak_check_.reset()`. The returned check is dropped by the caller,
/// outside the borrow of the state.
fn reset_check<F: LeakDetectionCheckFactory>(
    inner: &mut Inner<F>,
) -> Option<Box<dyn BulkLeakCheckTrait<LeakDetectionInitiator>>> {
    inner.check_epoch = inner.check_epoch.wrapping_add(1);
    inner.check.take()
}

/// Calls each observer that is still registered when it is its turn, like
/// `base::ObserverList`. No borrow of the state is held during a call.
fn for_each_observer<F: LeakDetectionCheckFactory>(
    cell: &RefCell<Inner<F>>,
    mut f: impl FnMut(&dyn BulkLeakCheckServiceObserver),
) {
    let snapshot = cell.borrow().observers.clone();
    for observer in snapshot {
        let registered = cell
            .borrow()
            .observers
            .iter()
            .any(|o| Rc::ptr_eq(o, &observer));
        if registered {
            f(&*observer);
        }
    }
}

/// `NotifyStateChanged()`. The state is read again for each observer.
fn notify_state_changed<F: LeakDetectionCheckFactory>(cell: &RefCell<Inner<F>>) {
    for_each_observer(cell, |observer| {
        let state = cell.borrow().state;
        observer.on_state_changed(state);
    });
}

/// `BulkLeakCheckService::GetPendingChecksCount()` for the state, and the
/// `OnFinishedCredential()` path.
fn on_finished_credential<F: BulkCheckFactory>(
    cell: &RefCell<Inner<F>>,
    credential: &LeakCheckCredential,
    is_leaked: IsLeaked,
) {
    let (observers, dropped_check) = {
        let mut inner = cell.borrow_mut();
        if let Some(metrics) = inner.metrics.as_mut() {
            metrics.on_credential_checked(is_leaked);
        }
        let epoch = inner.check_epoch;
        if let Some(calling) = inner.calling.as_mut() {
            if calling.epoch == epoch {
                calling.pending = calling.pending.saturating_sub(1);
            }
        }
        let mut dropped_check = None;
        if pending_count(&inner) == 0 {
            inner.state = State::Idle;
            // Dropping the reporter only records histograms.
            inner.metrics = None;
            dropped_check = reset_check(&mut inner);
        }
        (inner.observers.clone(), dropped_check)
    };
    drop(dropped_check);
    for observer in observers {
        let registered = cell
            .borrow()
            .observers
            .iter()
            .any(|o| Rc::ptr_eq(o, &observer));
        if registered {
            observer.on_credential_done(credential, is_leaked);
        }
    }
    let idle = cell.borrow().state == State::Idle;
    if idle {
        notify_state_changed(cell);
    }
}

/// `BulkLeakCheckService::OnError()`.
fn on_error<F: BulkCheckFactory>(cell: &RefCell<Inner<F>>, error: LeakDetectionError) {
    let dropped_check = {
        let mut inner = cell.borrow_mut();
        if let Some(mut metrics) = inner.metrics.take() {
            metrics.on_error(error);
        }
        inner.state = match error {
            LeakDetectionError::NotSignIn => State::SignedOut,
            LeakDetectionError::TokenRequestFailure => State::TokenRequestFailure,
            LeakDetectionError::HashingFailure => State::HashingFailure,
            LeakDetectionError::InvalidServerResponse => State::ServiceError,
            LeakDetectionError::NetworkError => State::NetworkError,
            LeakDetectionError::QuotaLimit => State::QuotaLimit,
        };
        reset_check(&mut inner)
    };
    drop(dropped_check);
    notify_state_changed(cell);
}

impl<F: BulkCheckFactory> DelegateSink for RefCell<Inner<F>> {
    fn finished_credential(&self, credential: LeakCheckCredential, is_leaked: IsLeaked) {
        on_finished_credential(self, &credential, is_leaked);
    }

    fn error(&self, error: LeakDetectionError) {
        on_error(self, error);
    }
}

impl<F: BulkCheckFactory> BulkLeakCheckService<F> {
    /// `BulkLeakCheckService(identity_manager, url_loader_factory)`. The
    /// factory is a parameter, since the default factory needs a commutative
    /// cipher library that the source tree does not have.
    pub fn new(
        factory: F,
        identity_manager: Option<Rc<F::IdentityManager>>,
        url_loader_factory: Option<Rc<F::UrlLoaderFactory>>,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                factory: Rc::new(factory),
                identity_manager,
                url_loader_factory,
                check: None,
                check_epoch: 0,
                calling: None,
                deferred: Vec::new(),
                metrics: None,
                state: State::Idle,
                observers: Vec::new(),
                clock,
                histograms,
            })),
        }
    }

    /// `set_leak_factory()`, for tests.
    pub fn set_leak_factory(&mut self, factory: F) {
        self.inner.borrow_mut().factory = Rc::new(factory);
    }

    /// `set_state_and_notify()`, for tests.
    pub fn set_state_and_notify(&mut self, state: State) {
        self.inner.borrow_mut().state = state;
        notify_state_changed(&self.inner);
    }

    /// `CheckUsernamePasswordPairs(initiator, credentials)`: starts the checks
    /// or appends `credentials` to the existing queue.
    pub fn check_username_password_pairs(
        &mut self,
        initiator: LeakDetectionInitiator,
        credentials: Vec<LeakCheckCredential>,
    ) {
        if credentials.is_empty() {
            // Nothing to check. Still go through the running state, so the
            // observers know that the results are available.
            self.set_state(State::Running);
            notify_state_changed(&self.inner);
            self.set_state(State::Idle);
            notify_state_changed(&self.inner);
            return;
        }
        {
            let mut inner = self.inner.borrow_mut();
            let clock = Rc::clone(&inner.clock);
            let histograms = inner.histograms.clone();
            let count = credentials.len();
            inner
                .metrics
                .get_or_insert_with(|| MetricsReporter::new(clock, histograms))
                .on_start_check(count);
        }
        self.start_or_append(initiator, credentials);
        self.flush_deferred();
    }

    /// The part of `CheckUsernamePasswordPairs()` after the metrics.
    fn start_or_append(
        &mut self,
        initiator: LeakDetectionInitiator,
        credentials: Vec<LeakCheckCredential>,
    ) {
        if check_present(&self.inner.borrow()) {
            self.append(initiator, credentials);
            notify_state_changed(&self.inner);
            return;
        }
        if !self.create_check() {
            return;
        }
        // The state is 'running now'. CheckCredentials() can change it.
        self.set_state(State::Running);
        self.append(initiator, credentials);
        notify_state_changed(&self.inner);
    }

    /// Creates the bulk check with the factory. Returns true if a check was
    /// stored. The factory may call the delegate before it returns.
    fn create_check(&mut self) -> bool {
        let (factory, identity_manager, url_loader_factory, delegate) = {
            let inner = self.inner.borrow();
            let Some(url_loader_factory) = inner.url_loader_factory.clone() else {
                return false;
            };
            let delegate = BulkLeakCheckDelegateHandle {
                sink: Rc::downgrade(&self.inner) as Weak<dyn DelegateSink>,
            };
            (
                Rc::clone(&inner.factory),
                inner.identity_manager.clone(),
                url_loader_factory,
                delegate,
            )
        };
        let Some(check) = factory.try_create_bulk_leak_check(
            &delegate,
            identity_manager.as_deref(),
            url_loader_factory,
        ) else {
            return false;
        };
        let old = self.inner.borrow_mut().check.replace(check);
        drop(old);
        true
    }

    /// Appends `credentials` to the parked check. If the check is out for a
    /// call, the credentials are queued and appended when that call returns.
    fn append(&mut self, initiator: LeakDetectionInitiator, credentials: Vec<LeakCheckCredential>) {
        let count = credentials.len();
        let mut credentials = Some(credentials);
        let called = self.with_check(count, |check| {
            let credentials = credentials.take().unwrap_or_default();
            check.check_credentials(initiator, credentials);
        });
        if called.is_err() {
            if let Some(credentials) = credentials {
                self.inner
                    .borrow_mut()
                    .deferred
                    .push((initiator, credentials));
            }
        }
    }

    /// Runs `f` on the parked check. The check is out of its slot during the
    /// call, so that the delegate can reach the service. `added` credentials
    /// are appended by `f`. Returns `Err` if there is no parked check.
    fn with_check<R>(
        &self,
        added: usize,
        f: impl FnOnce(&mut dyn BulkLeakCheckTrait<LeakDetectionInitiator>) -> R,
    ) -> Result<R, ()> {
        let (mut check, epoch) = {
            let mut inner = self.inner.borrow_mut();
            let Some(check) = inner.check.take() else {
                return Err(());
            };
            let pending = check.get_pending_checks_count().saturating_add(added);
            let epoch = inner.check_epoch;
            inner.calling = Some(Calling { epoch, pending });
            (check, epoch)
        };
        let result = f(&mut *check);
        let stale = {
            let mut inner = self.inner.borrow_mut();
            inner.calling = None;
            if inner.check_epoch == epoch && inner.check.is_none() {
                inner.check = Some(check);
                None
            } else {
                // The check was reset during the call.
                Some(check)
            }
        };
        drop(stale);
        Ok(result)
    }

    /// Appends the credentials that came in during a call, once no call is
    /// out. Each one starts or appends like a call of the public method.
    fn flush_deferred(&mut self) {
        loop {
            let next = {
                let mut inner = self.inner.borrow_mut();
                if inner.calling.is_some() || inner.deferred.is_empty() {
                    None
                } else {
                    Some(inner.deferred.remove(0))
                }
            };
            let Some((initiator, credentials)) = next else {
                break;
            };
            self.start_or_append(initiator, credentials);
        }
    }

    fn set_state(&mut self, state: State) {
        self.inner.borrow_mut().state = state;
    }

    /// `Cancel()`: stops all the current checks immediately.
    pub fn cancel(&mut self) {
        let dropped_check = {
            let mut inner = self.inner.borrow_mut();
            if let Some(mut metrics) = inner.metrics.take() {
                metrics.on_cancel_check();
            }
            if !check_present(&inner) {
                return;
            }
            inner.state = State::Canceled;
            reset_check(&mut inner)
        };
        drop(dropped_check);
        notify_state_changed(&self.inner);
    }

    /// `GetPendingChecksCount()`: the number of credentials still pending.
    pub fn get_pending_checks_count(&self) -> usize {
        pending_count(&self.inner.borrow())
    }

    /// `GetState()`.
    pub fn get_state(&self) -> State {
        self.inner.borrow().state
    }

    /// `AddObserver(obs)`. An observer that is already added is not added again.
    pub fn add_observer(&mut self, observer: Rc<dyn BulkLeakCheckServiceObserver>) {
        let mut inner = self.inner.borrow_mut();
        if !inner.observers.iter().any(|o| Rc::ptr_eq(o, &observer)) {
            inner.observers.push(observer);
        }
    }

    /// `RemoveObserver(obs)`.
    pub fn remove_observer(&mut self, observer: &Rc<dyn BulkLeakCheckServiceObserver>) {
        self.inner
            .borrow_mut()
            .observers
            .retain(|o| !Rc::ptr_eq(o, observer));
    }

    /// `Shutdown()`, the `KeyedService` call. Observers are told first, then the
    /// observers, metrics, check, URL loader factory and identity manager are
    /// released.
    pub fn shutdown(&mut self) {
        for_each_observer(&self.inner, |observer| {
            observer.on_bulk_check_service_shut_down();
        });
        let (metrics, dropped_check) = {
            let mut inner = self.inner.borrow_mut();
            inner.observers.clear();
            let metrics = inner.metrics.take();
            let dropped_check = reset_check(&mut inner);
            inner.url_loader_factory = None;
            inner.identity_manager = None;
            (metrics, dropped_check)
        };
        drop(metrics);
        drop(dropped_check);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};
    use components_password_manager_s1::browser::password_string::PasswordString;
    use std::collections::VecDeque;

    /// `ScopedMockElapsedTimersForTest::kMockElapsedTime`, in milliseconds.
    const MOCK_ELAPSED_MS: i64 = 1337;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn test_credential() -> LeakCheckCredential {
        LeakCheckCredential::new(utf16("user"), PasswordString::new(utf16("password123")))
    }

    fn test_credentials() -> Vec<LeakCheckCredential> {
        vec![test_credential(), test_credential()]
    }

    fn pairs(credentials: &[LeakCheckCredential]) -> Pairs {
        credentials
            .iter()
            .map(|c| (c.username().to_vec(), c.password().value()))
            .collect()
    }

    /// The state of a fake check, shared with the test.
    /// The credentials of a call, as username and password.
    type Pairs = Vec<(Vec<u16>, Vec<u16>)>;

    #[derive(Default)]
    struct CheckState {
        calls: Vec<(LeakDetectionInitiator, Pairs)>,
        pending: usize,
    }

    type SharedCheck = Rc<RefCell<CheckState>>;

    /// A `BulkLeakCheck` that records its calls and reports a fixed count.
    struct FakeCheck(SharedCheck);

    impl BulkLeakCheckTrait<LeakDetectionInitiator> for FakeCheck {
        fn check_credentials(
            &mut self,
            initiator: LeakDetectionInitiator,
            credentials: Vec<LeakCheckCredential>,
        ) {
            self.0
                .borrow_mut()
                .calls
                .push((initiator, pairs(&credentials)));
        }

        fn get_pending_checks_count(&self) -> usize {
            self.0.borrow().pending
        }
    }

    /// What the factory does when it is asked for a bulk check.
    enum CreateResponse {
        /// Returns a check.
        Check(SharedCheck),
        /// Returns no check.
        Null,
        /// Reports an error to the delegate, then returns no check.
        NullAfterError(LeakDetectionError),
    }

    #[derive(Default)]
    struct FactoryState {
        responses: VecDeque<CreateResponse>,
        delegates: Vec<BulkLeakCheckDelegateHandle>,
    }

    /// A `LeakDetectionCheckFactory` that gives the responses that the test
    /// queued. A call without a queued response returns no check.
    #[derive(Clone, Default)]
    struct FakeFactory(Rc<RefCell<FactoryState>>);

    struct FakeIdentity;
    struct FakeLoader;

    impl LeakDetectionCheckFactory for FakeFactory {
        type IdentityManager = FakeIdentity;
        type UrlLoaderFactory = FakeLoader;
        type Channel = ();
        type LeakDetectionCheck = ();
        type BulkLeakCheckDelegate = BulkLeakCheckDelegateHandle;
        type BulkLeakCheck = dyn BulkLeakCheckTrait<LeakDetectionInitiator>;

        fn try_create_leak_check(
            &self,
            _identity_manager: Option<&FakeIdentity>,
            _url_loader_factory: Rc<FakeLoader>,
            _channel: (),
        ) -> Option<Box<()>> {
            None
        }

        fn try_create_bulk_leak_check(
            &self,
            delegate: &BulkLeakCheckDelegateHandle,
            _identity_manager: Option<&FakeIdentity>,
            _url_loader_factory: Rc<FakeLoader>,
        ) -> Option<Box<dyn BulkLeakCheckTrait<LeakDetectionInitiator>>> {
            let response = {
                let mut state = self.0.borrow_mut();
                state.delegates.push(delegate.clone());
                state.responses.pop_front()
            };
            match response {
                Some(CreateResponse::Check(check)) => Some(Box::new(FakeCheck(check))),
                Some(CreateResponse::NullAfterError(error)) => {
                    let mut delegate = delegate.clone();
                    delegate.on_error(error);
                    None
                }
                Some(CreateResponse::Null) | None => None,
            }
        }
    }

    #[derive(Debug, PartialEq)]
    enum Event {
        State(State),
        Done(Vec<u16>, Vec<u16>, bool),
        ShutDown,
    }

    /// A `BulkLeakCheckServiceObserver` that records the events in order, so
    /// that a test can compare them with the whole list.
    #[derive(Default)]
    struct RecordingObserver {
        events: RefCell<Vec<Event>>,
    }

    impl BulkLeakCheckServiceObserver for RecordingObserver {
        fn on_state_changed(&self, state: State) {
            self.events.borrow_mut().push(Event::State(state));
        }

        fn on_credential_done(&self, credential: &LeakCheckCredential, is_leaked: IsLeaked) {
            self.events.borrow_mut().push(Event::Done(
                credential.username().to_vec(),
                credential.password().value(),
                is_leaked.0,
            ));
        }

        fn on_bulk_check_service_shut_down(&self) {
            self.events.borrow_mut().push(Event::ShutDown);
        }
    }

    const HISTOGRAM_NAMES: [&str; 3] = [
        BULK_CHECK_TIME,
        BULK_CHECK_CHECKED_CREDENTIALS,
        BULK_CHECK_LEAKS_FOUND,
    ];

    /// `GetTotalCountsForPrefix("PasswordManager.BulkCheck")`: the service
    /// records only these three histograms.
    fn bulk_check_total(histograms: &Histograms) -> usize {
        HISTOGRAM_NAMES
            .iter()
            .map(|name| histograms.total(name))
            .sum()
    }

    /// The samples recorded after `before` samples of `name`, as
    /// `HistogramTester` counts them.
    fn new_samples(histograms: &Histograms, name: &str, before: usize) -> Vec<i64> {
        histograms.samples(name).split_off(before)
    }

    struct Env {
        service: BulkLeakCheckService<FakeFactory>,
        factory: FakeFactory,
        clock: TestClock,
        histograms: Histograms,
    }

    impl Env {
        fn new() -> Self {
            let factory = FakeFactory::default();
            let clock = TestClock::default();
            let histograms = Histograms::default();
            let service = BulkLeakCheckService::new(
                factory.clone(),
                Some(Rc::new(FakeIdentity)),
                Some(Rc::new(FakeLoader)),
                Rc::new(clock.clone()),
                histograms.clone(),
            );
            Self {
                service,
                factory,
                clock,
                histograms,
            }
        }

        /// Queues the response of the next creation of a bulk check.
        fn queue(&self, response: CreateResponse) {
            self.factory.0.borrow_mut().responses.push_back(response);
        }

        fn check_state(&self) -> SharedCheck {
            let check: SharedCheck = Rc::new(RefCell::new(CheckState::default()));
            self.queue(CreateResponse::Check(Rc::clone(&check)));
            check
        }

        /// The delegate that the factory received last.
        fn delegate(&self) -> BulkLeakCheckDelegateHandle {
            self.factory.0.borrow().delegates.last().cloned().unwrap_or(
                BulkLeakCheckDelegateHandle {
                    sink: Weak::<RefCell<Inner<FakeFactory>>>::new(),
                },
            )
        }

        fn start(&mut self, credentials: Vec<LeakCheckCredential>) {
            self.service.check_username_password_pairs(
                LeakDetectionInitiator::BulkSyncedPasswordsCheck,
                credentials,
            );
        }

        fn observe(&mut self) -> Rc<RecordingObserver> {
            let observer = Rc::new(RecordingObserver::default());
            self.service.add_observer(observer.clone());
            observer
        }
    }

    /// `ConductLeakCheck()`: checks `credentials` and simulates the finish of
    /// one credential. The elapsed time is the mocked one.
    fn conduct_leak_check(env: &mut Env, credentials: Vec<LeakCheckCredential>, is_leaked: bool) {
        let check = env.check_state();
        env.start(credentials);
        check.borrow_mut().pending = 0;
        env.clock.advance(TimeDelta::from_millis(MOCK_ELAPSED_MS));
        let mut delegate = env.delegate();
        delegate.on_finished_credential(test_credential(), IsLeaked(is_leaked));
        assert_eq!(State::Idle, env.service.get_state());
    }

    #[test]
    fn on_creation() {
        let env = Env::new();
        assert_eq!(0, env.service.get_pending_checks_count());
        assert_eq!(State::Idle, env.service.get_state());
        assert_eq!(0, bulk_check_total(&env.histograms));
    }

    #[test]
    fn start_with_zero_passwords() {
        let mut env = Env::new();
        let observer = env.observe();
        env.service.check_username_password_pairs(
            LeakDetectionInitiator::BulkSyncedPasswordsCheck,
            vec![],
        );
        assert_eq!(
            vec![Event::State(State::Running), Event::State(State::Idle)],
            *observer.events.borrow()
        );
        assert_eq!(State::Idle, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
        assert_eq!(0, bulk_check_total(&env.histograms));
    }

    #[test]
    fn running() {
        let mut env = Env::new();
        let observer = env.observe();
        let check = env.check_state();
        env.start(test_credentials());
        assert_eq!(
            vec![(
                LeakDetectionInitiator::BulkSyncedPasswordsCheck,
                pairs(&test_credentials())
            )],
            check.borrow().calls
        );
        assert_eq!(State::Running, env.service.get_state());
        assert_eq!(
            vec![Event::State(State::Running)],
            *observer.events.borrow()
        );
        check.borrow_mut().pending = 10;
        assert_eq!(10, env.service.get_pending_checks_count());
        assert_eq!(0, bulk_check_total(&env.histograms));
    }

    #[test]
    fn append_running() {
        let mut env = Env::new();
        let observer = env.observe();
        let check = env.check_state();
        env.start(test_credentials());
        env.start(test_credentials());
        let expected = (
            LeakDetectionInitiator::BulkSyncedPasswordsCheck,
            pairs(&test_credentials()),
        );
        assert_eq!(vec![expected.clone(), expected], check.borrow().calls);
        assert_eq!(State::Running, env.service.get_state());
        assert_eq!(
            vec![Event::State(State::Running), Event::State(State::Running)],
            *observer.events.borrow()
        );
        check.borrow_mut().pending = 20;
        assert_eq!(20, env.service.get_pending_checks_count());
    }

    #[test]
    fn failed_to_create_check() {
        let mut env = Env::new();
        let observer = env.observe();
        env.queue(CreateResponse::Null);
        env.start(test_credentials());
        assert_eq!(State::Idle, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
        assert!(observer.events.borrow().is_empty());
        assert_eq!(0, bulk_check_total(&env.histograms));
    }

    #[test]
    fn failed_to_create_check_with_error() {
        let mut env = Env::new();
        let observer = env.observe();
        env.queue(CreateResponse::NullAfterError(
            LeakDetectionError::NotSignIn,
        ));
        env.start(test_credentials());
        assert_eq!(
            vec![Event::State(State::SignedOut)],
            *observer.events.borrow()
        );
        assert_eq!(State::SignedOut, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
    }

    #[test]
    fn cancel_nothing() {
        let mut env = Env::new();
        let observer = env.observe();
        env.service.cancel();
        assert_eq!(State::Idle, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
        assert_eq!(0, bulk_check_total(&env.histograms));
        assert!(observer.events.borrow().is_empty());
    }

    #[test]
    fn cancel_something() {
        let mut env = Env::new();
        let check = env.check_state();
        check.borrow_mut().pending = 10;
        env.start(test_credentials());
        let mut delegate = env.delegate();
        // Finish one credential before the bulk check gets canceled.
        delegate.on_finished_credential(test_credential(), IsLeaked(true));
        let observer = env.observe();
        env.service.cancel();
        assert_eq!(
            vec![Event::State(State::Canceled)],
            *observer.events.borrow()
        );
        assert_eq!(State::Canceled, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
        // Canceled checks record no histograms.
        assert_eq!(0, bulk_check_total(&env.histograms));
    }

    #[test]
    fn notify_about_leak() {
        let mut env = Env::new();
        let check = env.check_state();
        check.borrow_mut().pending = 10;
        env.start(test_credentials());
        let observer = env.observe();
        let mut delegate = env.delegate();
        delegate.on_finished_credential(test_credential(), IsLeaked(false));
        delegate.on_finished_credential(test_credential(), IsLeaked(true));
        let user = utf16("user");
        let password = utf16("password123");
        assert_eq!(
            vec![
                Event::Done(user.clone(), password.clone(), false),
                Event::Done(user, password, true),
            ],
            *observer.events.borrow()
        );
        assert_eq!(0, bulk_check_total(&env.histograms));
    }

    #[test]
    fn check_finished() {
        let mut env = Env::new();
        let check = env.check_state();
        env.start(test_credentials());
        let observer = env.observe();
        check.borrow_mut().pending = 0;
        env.clock.advance(TimeDelta::from_millis(MOCK_ELAPSED_MS));
        let mut delegate = env.delegate();
        delegate.on_finished_credential(test_credential(), IsLeaked(false));
        let user = utf16("user");
        let password = utf16("password123");
        assert_eq!(
            vec![
                Event::Done(user, password, false),
                Event::State(State::Idle),
            ],
            *observer.events.borrow()
        );
        assert_eq!(State::Idle, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
        assert_eq!(
            vec![2],
            env.histograms.samples(BULK_CHECK_CHECKED_CREDENTIALS)
        );
        assert_eq!(vec![0], env.histograms.samples(BULK_CHECK_LEAKS_FOUND));
        assert_eq!(
            vec![MOCK_ELAPSED_MS],
            env.histograms.samples(BULK_CHECK_TIME)
        );
    }

    #[test]
    fn check_finished_with_leaked_credential() {
        let mut env = Env::new();
        let check = env.check_state();
        env.start(test_credentials());
        let observer = env.observe();
        check.borrow_mut().pending = 0;
        env.clock.advance(TimeDelta::from_millis(MOCK_ELAPSED_MS));
        let mut delegate = env.delegate();
        delegate.on_finished_credential(test_credential(), IsLeaked(true));
        let user = utf16("user");
        let password = utf16("password123");
        assert_eq!(
            vec![Event::Done(user, password, true), Event::State(State::Idle),],
            *observer.events.borrow()
        );
        assert_eq!(State::Idle, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
        assert_eq!(
            vec![2],
            env.histograms.samples(BULK_CHECK_CHECKED_CREDENTIALS)
        );
        assert_eq!(vec![1], env.histograms.samples(BULK_CHECK_LEAKS_FOUND));
        assert_eq!(
            vec![MOCK_ELAPSED_MS],
            env.histograms.samples(BULK_CHECK_TIME)
        );
    }

    #[test]
    fn two_checks_after_each_other() {
        let mut env = Env::new();
        let before_time = env.histograms.total(BULK_CHECK_TIME);
        let before_checked = env.histograms.total(BULK_CHECK_CHECKED_CREDENTIALS);
        let before_leaks = env.histograms.total(BULK_CHECK_LEAKS_FOUND);
        conduct_leak_check(&mut env, vec![test_credential()], true);
        assert_eq!(
            vec![1],
            new_samples(
                &env.histograms,
                BULK_CHECK_CHECKED_CREDENTIALS,
                before_checked
            )
        );
        assert_eq!(
            vec![1],
            new_samples(&env.histograms, BULK_CHECK_LEAKS_FOUND, before_leaks)
        );
        assert_eq!(
            vec![MOCK_ELAPSED_MS],
            new_samples(&env.histograms, BULK_CHECK_TIME, before_time)
        );

        let before_time = env.histograms.total(BULK_CHECK_TIME);
        let before_checked = env.histograms.total(BULK_CHECK_CHECKED_CREDENTIALS);
        let before_leaks = env.histograms.total(BULK_CHECK_LEAKS_FOUND);
        conduct_leak_check(&mut env, test_credentials(), false);
        assert_eq!(
            vec![2],
            new_samples(
                &env.histograms,
                BULK_CHECK_CHECKED_CREDENTIALS,
                before_checked
            )
        );
        assert_eq!(
            vec![0],
            new_samples(&env.histograms, BULK_CHECK_LEAKS_FOUND, before_leaks)
        );
        assert_eq!(
            vec![MOCK_ELAPSED_MS],
            new_samples(&env.histograms, BULK_CHECK_TIME, before_time)
        );
    }

    #[test]
    fn check_finished_with_error() {
        let mut env = Env::new();
        env.check_state();
        env.start(test_credentials());
        let observer = env.observe();
        let mut delegate = env.delegate();
        delegate.on_error(LeakDetectionError::InvalidServerResponse);
        assert_eq!(
            vec![Event::State(State::ServiceError)],
            *observer.events.borrow()
        );
        assert_eq!(State::ServiceError, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
    }

    #[test]
    fn check_finished_with_quota_limit() {
        let mut env = Env::new();
        env.check_state();
        env.start(test_credentials());
        let observer = env.observe();
        let mut delegate = env.delegate();
        delegate.on_error(LeakDetectionError::QuotaLimit);
        assert_eq!(
            vec![Event::State(State::QuotaLimit)],
            *observer.events.borrow()
        );
        assert_eq!(State::QuotaLimit, env.service.get_state());
        assert_eq!(0, env.service.get_pending_checks_count());
    }

    #[test]
    fn every_error_maps_to_its_state() {
        let cases = [
            (LeakDetectionError::NotSignIn, State::SignedOut),
            (
                LeakDetectionError::TokenRequestFailure,
                State::TokenRequestFailure,
            ),
            (LeakDetectionError::HashingFailure, State::HashingFailure),
            (
                LeakDetectionError::InvalidServerResponse,
                State::ServiceError,
            ),
            (LeakDetectionError::NetworkError, State::NetworkError),
            (LeakDetectionError::QuotaLimit, State::QuotaLimit),
        ];
        for (error, state) in cases {
            let mut env = Env::new();
            env.check_state();
            env.start(test_credentials());
            env.delegate().on_error(error);
            assert_eq!(state, env.service.get_state(), "{error:?}");
        }
    }

    #[test]
    fn remove_observer_stops_notifications() {
        let mut env = Env::new();
        let observer = Rc::new(RecordingObserver::default());
        let as_dyn: Rc<dyn BulkLeakCheckServiceObserver> = observer.clone();
        env.service.add_observer(Rc::clone(&as_dyn));
        env.service.remove_observer(&as_dyn);
        env.service.check_username_password_pairs(
            LeakDetectionInitiator::BulkSyncedPasswordsCheck,
            vec![],
        );
        assert!(observer.events.borrow().is_empty());
    }

    #[test]
    fn shutdown_tells_observers_and_drops_the_check() {
        let mut env = Env::new();
        let check = env.check_state();
        env.start(test_credentials());
        let observer = env.observe();
        env.service.shutdown();
        assert_eq!(vec![Event::ShutDown], *observer.events.borrow());
        assert_eq!(0, env.service.get_pending_checks_count());
        check.borrow_mut().pending = 3;
        assert_eq!(0, env.service.get_pending_checks_count());
    }
}
