// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/domain_state_handler_impl.{h,cc}`.
//!
//! The handler fetches the server-side state of one security domain, and
//! refreshes the degraded recoverability state periodically.
//!
//! The C++ `base::WallClockTimer` is a delayed task on the [`TaskQueue`] that
//! the caller gives, and "now" is the queue's clock. The C++ raw pointers to
//! the connection, the delegate and the storages are shared handles here, and
//! the callbacks hold a `Weak` to the handler, as the C++ callbacks hold a
//! `WeakPtr`. No borrow of the handler's state is held while a callback, the
//! delegate or the connection runs. The connection and the delegate are
//! borrowed for the length of each call into them.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::components::trusted_vault::proto::local_trusted_vault::{
    DegradedRecoverabilityValue, LocalTrustedVaultDegradedRecoverabilityState,
};
use components_safe_browsing_s7::trusted_vault_histograms::{
    get_security_domain_name_for_uma,
    record_trusted_vault_hint_degraded_recoverability_changed_reason,
    TrustedVaultHintDegradedRecoverabilityChangedReasonForUma,
};
use components_trusted_vault_s1::standalone_trusted_vault_storage::{
    DegradedRecoverabilityStorage, KeyStorage,
};
use components_trusted_vault_s1::trusted_vault_client::Staleness;
use components_trusted_vault_s1::trusted_vault_key_and_version::TrustedVaultKeyAndVersion;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::domain_state_handler::{
    DomainStateHandler, DomainStateHandlerDelegate, IsEnrolledCallback,
};
use components_trusted_vault_s2::proto_time_conversion::{proto_time_to_time, time_to_proto_time};
use components_trusted_vault_s2::securebox::SecureBoxCrypto;
use components_trusted_vault_s2::trusted_vault_connection::{
    Request, SecurityDomainState, TrustedVaultConnection, TrustedVaultEnrollmentStatus,
    TrustedVaultRecoverabilityStatus,
};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// The refresh period while the state is degraded.
pub const SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD: TimeDelta = TimeDelta::from_hours(1);

/// The refresh period while the state is not degraded, or unknown.
pub const LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD: TimeDelta = TimeDelta::from_days(7);

/// The account information that the handler needs: the Gaia ID.
pub trait HasGaiaId {
    fn gaia_id(&self) -> GaiaId;
}

/// `DomainStateHandlerImpl::GetIsRecoverabilityDegraded` callback.
type IsRecoverabilityDegradedCallback = Box<dyn FnOnce(bool)>;

/// Coordinates an in-flight `DownloadSecurityDomainState()` request, shared by
/// the periodic refreshes and by the `get_is_recoverability_degraded` and
/// `is_enrolled` callers.
#[derive(Default)]
struct OngoingDomainStateRequest {
    /// Dropping it cancels the request.
    request: Option<Box<dyn Request>>,
    is_recoverability_degraded_callbacks: Vec<IsRecoverabilityDegradedCallback>,
    is_enrolled_callbacks: Vec<IsEnrolledCallback>,
}

/// The state that changes as the handler runs.
struct State {
    is_periodic_refresh_started: bool,
    current_refresh_period: TimeDelta,
    degraded_recoverability_value: DegradedRecoverabilityValue,
    /// The last time the domain state was downloaded. `None` until the first
    /// download completes, or until it is loaded from storage.
    last_refresh_time: Option<TimeTicks>,
    ongoing_domain_state_request: OngoingDomainStateRequest,
    /// `IsEnrolled()` calls that wait for an in-flight `FetchKeys()` call.
    pending_is_enrolled_after_fetch_keys: Vec<IsEnrolledCallback>,
    /// The pending task of the periodic refresh timer, if it is running.
    next_refresh_timer: Option<TaskId>,
}

/// The storages of the handler: the degraded recoverability state and the
/// vault keys of the user.
pub struct DomainStateStorages {
    pub degraded_recoverability: Rc<RefCell<dyn DegradedRecoverabilityStorage>>,
    pub keys: Rc<RefCell<dyn KeyStorage>>,
}

/// The shared part of the handler. Callbacks hold a `Weak` to it.
struct Inner<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone> {
    connection: Rc<RefCell<dyn TrustedVaultConnection<C, AccountInfo = A>>>,
    delegate: Rc<RefCell<dyn DomainStateHandlerDelegate<AccountInfo = A>>>,
    degraded_recoverability_storage: Rc<RefCell<dyn DegradedRecoverabilityStorage>>,
    key_storage: Rc<RefCell<dyn KeyStorage>>,
    account_info: A,
    security_domain: SecurityDomainId,
    queue: TaskQueue,
    histograms: Histograms,
    state: RefCell<State>,
    /// The number of refreshes that the periodic timer has started. Used by
    /// tests to see the timer run.
    refresh_count: Cell<u64>,
}

/// Returns the time from now until the next refresh, which is `refresh_period`
/// after `last_refresh_time`, or zero if that has passed.
fn compute_time_until_next_refresh(
    now: TimeTicks,
    refresh_period: TimeDelta,
    last_refresh_time: TimeTicks,
) -> TimeDelta {
    let elapsed_time = now - last_refresh_time;
    if elapsed_time > refresh_period {
        return TimeDelta::ZERO;
    }
    refresh_period - elapsed_time
}

fn make_degraded_recoverability_state(
    degraded_recoverability_value: DegradedRecoverabilityValue,
    last_refresh_time: Time,
) -> LocalTrustedVaultDegradedRecoverabilityState {
    LocalTrustedVaultDegradedRecoverabilityState {
        degraded_recoverability_value: Some(degraded_recoverability_value),
        last_refresh_time_millis_since_unix_epoch: Some(time_to_proto_time(last_refresh_time)),
        unknown_fields: Vec::new(),
    }
}

/// Posts `is_degraded` to each callback, on the queue.
fn post_degraded_recoverability_callbacks(
    queue: &TaskQueue,
    callbacks: Vec<IsRecoverabilityDegradedCallback>,
    is_degraded: bool,
) {
    for callback in callbacks {
        queue.post(move || callback(is_degraded));
    }
}

/// Posts `(is_enrolled, staleness)` to each callback, on the queue.
fn post_is_enrolled_callbacks(
    queue: &TaskQueue,
    callbacks: Vec<IsEnrolledCallback>,
    is_enrolled: bool,
    staleness: Staleness,
) {
    for callback in callbacks {
        queue.post(move || callback(is_enrolled, staleness));
    }
}

/// The C++ `Refresh()`: downloads the domain state unless a request is in
/// flight already.
fn refresh<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static>(inner: &Rc<Inner<C, A>>) {
    if inner
        .state
        .borrow()
        .ongoing_domain_state_request
        .request
        .is_some()
    {
        return;
    }
    let weak: Weak<Inner<C, A>> = Rc::downgrade(inner);
    let request = inner
        .connection
        .borrow_mut()
        .download_security_domain_state(
            &inner.account_info,
            inner.security_domain,
            Box::new(move |state| {
                if let Some(inner) = weak.upgrade() {
                    on_security_domain_state_downloaded(&inner, state);
                }
            }),
        );
    // The request is stored after the connection call, so no borrow of the
    // state is held while the connection runs.
    inner
        .state
        .borrow_mut()
        .ongoing_domain_state_request
        .request = Some(request);
}

/// `UpdateCurrentRefreshPeriod`.
fn update_current_refresh_period(state: &mut State) {
    if state.degraded_recoverability_value == DegradedRecoverabilityValue::kDegraded {
        state.current_refresh_period = SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD;
        return;
    }
    state.current_refresh_period = LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD;
}

/// Starts the periodic refresh timer, which fires `refresh` after `delay`.
fn start_next_refresh_timer<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static>(
    inner: &Rc<Inner<C, A>>,
    delay: TimeDelta,
) {
    stop_next_refresh_timer(inner);
    let weak: Weak<Inner<C, A>> = Rc::downgrade(inner);
    let id = inner.queue.post_delayed(delay, move || {
        if let Some(inner) = weak.upgrade() {
            inner.state.borrow_mut().next_refresh_timer = None;
            inner.refresh_count.set(inner.refresh_count.get() + 1);
            refresh(&inner);
        }
    });
    inner.state.borrow_mut().next_refresh_timer = Some(id);
}

/// Stops the periodic refresh timer, if it is running.
fn stop_next_refresh_timer<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone>(
    inner: &Rc<Inner<C, A>>,
) {
    let id = inner.state.borrow_mut().next_refresh_timer.take();
    if let Some(id) = id {
        inner.queue.cancel(id);
    }
}

/// `OnKeysFetchedForIsEnrolled`: resolves the `IsEnrolled()` calls that waited
/// for `FetchKeys()`, or falls back to a server refresh.
fn on_keys_fetched_for_is_enrolled<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static>(
    inner: &Rc<Inner<C, A>>,
) {
    let callbacks = std::mem::take(
        &mut inner
            .state
            .borrow_mut()
            .pending_is_enrolled_after_fetch_keys,
    );
    let gaia_id = inner.account_info.gaia_id();
    let has_fresh_keys = inner
        .key_storage
        .borrow()
        .has_non_constant_key(&gaia_id, inner.security_domain)
        && !inner
            .key_storage
            .borrow()
            .get_keys_marked_as_stale_by_consumer(&gaia_id, inner.security_domain);
    if has_fresh_keys {
        post_is_enrolled_callbacks(&inner.queue, callbacks, true, Staleness::Fresh);
        return;
    }
    // The enrollment state is still unknown after `FetchKeys()`, so the server
    // is asked for the domain state.
    inner
        .state
        .borrow_mut()
        .ongoing_domain_state_request
        .is_enrolled_callbacks
        .extend(callbacks);
    refresh(inner);
}

/// `OnSecurityDomainStateDownloaded`.
///
/// # Panics
///
/// Panics if there is no request in flight, as the C++ CHECK does.
fn on_security_domain_state_downloaded<
    C: SecureBoxCrypto + 'static,
    A: HasGaiaId + Clone + 'static,
>(
    inner: &Rc<Inner<C, A>>,
    downloaded: SecurityDomainState,
) {
    let (is_recoverability_degraded_callbacks, is_enrolled_callbacks, old_value, periodic) = {
        let mut state = inner.state.borrow_mut();
        assert!(
            state.ongoing_domain_state_request.request.is_some(),
            "CHECK(ongoing_domain_state_request_.request) failed"
        );
        // Dropping the request object is done with the borrow released below.
        let finished = state.ongoing_domain_state_request.request.take();
        let recoverability = std::mem::take(
            &mut state
                .ongoing_domain_state_request
                .is_recoverability_degraded_callbacks,
        );
        let enrolled =
            std::mem::take(&mut state.ongoing_domain_state_request.is_enrolled_callbacks);
        let old_value = state.degraded_recoverability_value;
        let periodic = state.is_periodic_refresh_started;
        drop(state);
        drop(finished);
        (recoverability, enrolled, old_value, periodic)
    };

    // The remote enrollment status is resolved first.
    resolve_is_enrolled_callbacks(inner, downloaded.enrollment_status, is_enrolled_callbacks);

    // Skip the recoverability bookkeeping when periodic polling has not started
    // and the response has no recoverability status.
    if !periodic && downloaded.recoverability_status == TrustedVaultRecoverabilityStatus::Error {
        assert!(
            is_recoverability_degraded_callbacks.is_empty(),
            "CHECK(is_recoverability_degraded_callbacks.empty()) failed"
        );
        return;
    }

    let status = downloaded.recoverability_status;
    if periodic {
        inner.histograms.record(
            &format!(
                "TrustedVault.RecoverabilityStatusOnRequestCompletion.{}",
                get_security_domain_name_for_uma(inner.security_domain)
            ),
            status as i64,
        );
    }

    let new_value = {
        let mut state = inner.state.borrow_mut();
        match status {
            TrustedVaultRecoverabilityStatus::Degraded => {
                state.degraded_recoverability_value = DegradedRecoverabilityValue::kDegraded;
            }
            TrustedVaultRecoverabilityStatus::NotDegraded => {
                state.degraded_recoverability_value = DegradedRecoverabilityValue::kNotDegraded;
            }
            // The C++ leaves the value as it is here, marked "to be handled".
            TrustedVaultRecoverabilityStatus::Error => {}
        }
        update_current_refresh_period(&mut state);
        state.last_refresh_time = Some(inner.queue.now_ticks());
        state.degraded_recoverability_value
    };

    post_degraded_recoverability_callbacks(
        &inner.queue,
        is_recoverability_degraded_callbacks,
        new_value == DegradedRecoverabilityValue::kDegraded,
    );

    inner
        .degraded_recoverability_storage
        .borrow_mut()
        .set_degraded_recoverability_state(
            &inner.account_info.gaia_id(),
            inner.security_domain,
            &make_degraded_recoverability_state(new_value, inner.queue.now()),
        );

    if periodic {
        let period = inner.state.borrow().current_refresh_period;
        start_next_refresh_timer(inner, period);
    }

    if new_value != old_value {
        inner
            .delegate
            .borrow_mut()
            .on_degraded_recoverability_changed(inner.security_domain);
    }
}

/// `ResolveIsEnrolledCallbacks`: maps the enrollment status to `(is_enrolled,
/// staleness)`, and posts the result to the callbacks.
fn resolve_is_enrolled_callbacks<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static>(
    inner: &Rc<Inner<C, A>>,
    enrollment_status: TrustedVaultEnrollmentStatus,
    callbacks: Vec<IsEnrolledCallback>,
) {
    let gaia_id = inner.account_info.gaia_id();
    let (is_enrolled, staleness) = match enrollment_status {
        TrustedVaultEnrollmentStatus::Enrolled => (true, Staleness::Fresh),
        TrustedVaultEnrollmentStatus::NotEnrolled => (false, Staleness::Fresh),
        TrustedVaultEnrollmentStatus::Error => {
            if inner
                .key_storage
                .borrow()
                .has_non_constant_key(&gaia_id, inner.security_domain)
            {
                let stale = inner
                    .key_storage
                    .borrow()
                    .get_keys_marked_as_stale_by_consumer(&gaia_id, inner.security_domain);
                (
                    true,
                    if stale {
                        Staleness::Stale
                    } else {
                        Staleness::Fresh
                    },
                )
            } else {
                (false, Staleness::Unknown)
            }
        }
    };
    post_is_enrolled_callbacks(&inner.queue, callbacks, is_enrolled, staleness);
}

/// The default `DomainStateHandler`. It fetches the per-domain server state,
/// and schedules periodic refreshes of the degraded recoverability state.
pub struct DomainStateHandlerImpl<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static> {
    inner: Rc<Inner<C, A>>,
}

impl<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static> DomainStateHandlerImpl<C, A> {
    /// Creates the handler. The storage is read at construction, so the state
    /// that was saved earlier applies.
    pub fn new(
        connection: Rc<RefCell<dyn TrustedVaultConnection<C, AccountInfo = A>>>,
        delegate: Rc<RefCell<dyn DomainStateHandlerDelegate<AccountInfo = A>>>,
        storages: DomainStateStorages,
        account_info: A,
        security_domain: SecurityDomainId,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        let DomainStateStorages {
            degraded_recoverability: degraded_recoverability_storage,
            keys: key_storage,
        } = storages;
        let gaia_id = account_info.gaia_id();
        let saved = degraded_recoverability_storage
            .borrow()
            .get_degraded_recoverability_state(&gaia_id, security_domain);
        let degraded_recoverability_value = saved.degraded_recoverability_value();
        let mut last_refresh_time = None;
        if saved.last_refresh_time_millis_since_unix_epoch.is_some() {
            let last = proto_time_to_time(saved.last_refresh_time_millis_since_unix_epoch());
            let now = queue.now();
            if now >= last {
                last_refresh_time = Some(queue.now_ticks() - (now - last));
            }
        }
        let mut state = State {
            is_periodic_refresh_started: false,
            current_refresh_period: LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD,
            degraded_recoverability_value,
            last_refresh_time,
            ongoing_domain_state_request: OngoingDomainStateRequest::default(),
            pending_is_enrolled_after_fetch_keys: Vec::new(),
            next_refresh_timer: None,
        };
        update_current_refresh_period(&mut state);
        Self {
            inner: Rc::new(Inner {
                connection,
                delegate,
                degraded_recoverability_storage,
                key_storage,
                account_info,
                security_domain,
                queue,
                histograms,
                state: RefCell::new(state),
                refresh_count: Cell::new(0),
            }),
        }
    }

    /// The number of periodic refreshes that have started, for tests.
    pub fn refresh_count_for_testing(&self) -> u64 {
        self.inner.refresh_count.get()
    }

    /// Returns true if the periodic refresh timer is running, for tests.
    pub fn next_refresh_timer_is_running_for_testing(&self) -> bool {
        self.inner.state.borrow().next_refresh_timer.is_some()
    }
}

impl<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static> Drop
    for DomainStateHandlerImpl<C, A>
{
    fn drop(&mut self) {
        // Stopping the timer drops its task. The in-flight request is dropped
        // with the state, which cancels it.
        stop_next_refresh_timer(&self.inner);
    }
}

impl<C: SecureBoxCrypto + 'static, A: HasGaiaId + Clone + 'static> DomainStateHandler
    for DomainStateHandlerImpl<C, A>
{
    type AccountInfo = A;
    type HintReason = TrustedVaultHintDegradedRecoverabilityChangedReasonForUma;

    fn hint_degraded_recoverability_changed(&mut self, reason: Self::HintReason) {
        let inner = &self.inner;
        if inner.state.borrow().is_periodic_refresh_started {
            record_trusted_vault_hint_degraded_recoverability_changed_reason(
                inner.security_domain,
                reason,
            );
            stop_next_refresh_timer(inner);
            // Cancel any in-flight request, so that the hint fetches fresh
            // server state. Pending callbacks stay queued for the new response.
            let dropped = inner
                .state
                .borrow_mut()
                .ongoing_domain_state_request
                .request
                .take();
            drop(dropped);
            refresh(inner);
        }
    }

    fn reset(&mut self) {
        let inner = &self.inner;
        stop_next_refresh_timer(inner);
        let (old_value, pending_recoverability, dropped_request) = {
            let mut state = inner.state.borrow_mut();
            state.is_periodic_refresh_started = false;
            let old_value = state.degraded_recoverability_value;
            state.degraded_recoverability_value = DegradedRecoverabilityValue::kUnknown;
            state.last_refresh_time = None;
            update_current_refresh_period(&mut state);
            let dropped_request = state.ongoing_domain_state_request.request.take();
            let pending = std::mem::take(
                &mut state
                    .ongoing_domain_state_request
                    .is_recoverability_degraded_callbacks,
            );
            (old_value, pending, dropped_request)
        };
        drop(dropped_request);
        post_degraded_recoverability_callbacks(&inner.queue, pending_recoverability, false);

        // The `IsEnrolled()` calls that wait for the server are resolved if
        // fresh local keys exist now, or the server is asked again.
        let has_pending_enrolled = !inner
            .state
            .borrow()
            .ongoing_domain_state_request
            .is_enrolled_callbacks
            .is_empty();
        if has_pending_enrolled {
            let gaia_id = inner.account_info.gaia_id();
            let has_fresh_keys = inner
                .key_storage
                .borrow()
                .has_non_constant_key(&gaia_id, inner.security_domain)
                && !inner
                    .key_storage
                    .borrow()
                    .get_keys_marked_as_stale_by_consumer(&gaia_id, inner.security_domain);
            if has_fresh_keys {
                let callbacks = std::mem::take(
                    &mut inner
                        .state
                        .borrow_mut()
                        .ongoing_domain_state_request
                        .is_enrolled_callbacks,
                );
                post_is_enrolled_callbacks(&inner.queue, callbacks, true, Staleness::Fresh);
            } else {
                refresh(inner);
            }
        }

        if old_value != DegradedRecoverabilityValue::kUnknown {
            inner
                .delegate
                .borrow_mut()
                .on_degraded_recoverability_changed(inner.security_domain);
        }
    }

    fn get_is_recoverability_degraded(&mut self, cb: Box<dyn FnOnce(bool)>) {
        let inner = &self.inner;
        let starting_periodic_refresh = {
            let mut state = inner.state.borrow_mut();
            let starting = !state.is_periodic_refresh_started;
            state.is_periodic_refresh_started = true;
            starting
        };
        if starting_periodic_refresh {
            inner.histograms.record(
                &format!(
                    "TrustedVault.TrustedVaultDegradedRecoverabilityValue.{}",
                    get_security_domain_name_for_uma(inner.security_domain)
                ),
                i64::from(inner.state.borrow().degraded_recoverability_value.0),
            );
        }

        let last_refresh_time = inner.state.borrow().last_refresh_time;
        let Some(last_refresh_time) = last_refresh_time else {
            // No state has been fetched yet: the callback waits for an
            // immediate refresh. Periodic refreshes start once it completes.
            inner
                .state
                .borrow_mut()
                .ongoing_domain_state_request
                .is_recoverability_degraded_callbacks
                .push(cb);
            refresh(inner);
            return;
        };

        if starting_periodic_refresh {
            // The state is cached already, so the next refresh is scheduled
            // relative to the last refresh.
            let (period, now) = (
                inner.state.borrow().current_refresh_period,
                inner.queue.now_ticks(),
            );
            let delay = compute_time_until_next_refresh(now, period, last_refresh_time);
            start_next_refresh_timer(inner, delay);
        }

        let is_degraded = inner.state.borrow().degraded_recoverability_value
            == DegradedRecoverabilityValue::kDegraded;
        inner.queue.post(move || cb(is_degraded));
    }

    fn is_enrolled(&mut self, cb: IsEnrolledCallback) {
        let inner = &self.inner;
        let gaia_id = inner.account_info.gaia_id();
        let has_key = inner
            .key_storage
            .borrow()
            .has_non_constant_key(&gaia_id, inner.security_domain);
        if has_key {
            let stale = inner
                .key_storage
                .borrow()
                .get_keys_marked_as_stale_by_consumer(&gaia_id, inner.security_domain);
            if !stale {
                inner.queue.post(move || cb(true, Staleness::Fresh));
                return;
            }
            let pending_was_empty = {
                let mut state = inner.state.borrow_mut();
                state.pending_is_enrolled_after_fetch_keys.push(cb);
                state.pending_is_enrolled_after_fetch_keys.len() == 1
            };
            if pending_was_empty {
                // `FetchKeys()` may call its callback synchronously, so the
                // callback is posted to guarantee asynchronous execution.
                let weak: Weak<Inner<C, A>> = Rc::downgrade(inner);
                let queue = inner.queue.clone();
                inner.delegate.borrow_mut().fetch_keys(
                    &inner.account_info,
                    inner.security_domain,
                    Box::new(move |_vault_keys: &[TrustedVaultKeyAndVersion]| {
                        queue.post(move || {
                            if let Some(inner) = weak.upgrade() {
                                on_keys_fetched_for_is_enrolled(&inner);
                            }
                        });
                    }),
                );
            }
            return;
        }
        inner
            .state
            .borrow_mut()
            .ongoing_domain_state_request
            .is_enrolled_callbacks
            .push(cb);
        refresh(inner);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use chromium_proto::components::trusted_vault::proto::vault::SecurityDomainMember_MemberType;
    use components_safe_browsing_s7::histograms::histograms as thread_histograms;
    use components_safe_browsing_s7::trusted_vault_histograms::TrustedVaultHintDegradedRecoverabilityChangedReasonForUma as HintReason;
    use components_trusted_vault_s1::standalone_trusted_vault_server_constants::get_constant_trusted_vault_key;
    use components_trusted_vault_s1::standalone_trusted_vault_storage::KeyStorage;
    use components_trusted_vault_s2::domain_state_handler::{
        DomainStateHandler, DomainStateHandlerDelegate, FetchKeysCallback,
    };
    use components_trusted_vault_s2::proto_time_conversion::time_to_proto_time;
    use components_trusted_vault_s2::securebox::{
        AeadAlgorithm, SecureBoxKeyPair, SecureBoxPublicKey,
    };
    use components_trusted_vault_s2::trusted_vault_connection::{
        AuthenticationFactorTypeAndRegistrationParams,
        DownloadAuthenticationFactorsRegistrationStateCallback,
        DownloadGaiaPasswordPublicKeyCallback, DownloadNewKeysCallback,
        DownloadProductKeysCallback, DownloadSecurityDomainStateCallback, MemberKeysSource,
        RegisterAuthenticationFactorCallback, RotateSharedKeyCallback,
        TrustedVaultEnrollmentStatus, TrustedVaultRecoverabilityStatus, UploadProductKeyCallback,
    };
    use google_apis_gaia_s1::gaia_id::GaiaId as TestGaiaId;

    use super::*;

    /// The Google Account of every test.
    fn test_account() -> TestAccount {
        TestAccount {
            gaia: TestGaiaId::new("user".to_string()),
        }
    }

    #[derive(Clone)]
    struct TestAccount {
        gaia: TestGaiaId,
    }

    impl HasGaiaId for TestAccount {
        fn gaia_id(&self) -> GaiaId {
            self.gaia.clone()
        }
    }

    /// A crypto that is never used: the connection is a fake, and the handler
    /// only needs the type. The key types are unit values.
    #[derive(Debug)]
    struct FakeCrypto;

    impl SecureBoxCrypto for FakeCrypto {
        type PrivateKey = ();
        type PublicKey = ();

        fn generate_ec_p256() {}
        fn private_key_from_ec_p256_scalar(_scalar: &[u8]) -> Option<()> {
            None
        }
        fn private_key_is_ec_p256(_key: &()) -> bool {
            false
        }
        fn private_key_to_ec_p256_scalar(_key: &()) -> [u8; 32] {
            [0; 32]
        }
        fn public_key_from_private_key(_key: &()) {}
        fn public_key_from_ec_p256_point(_point: &[u8]) -> Option<()> {
            None
        }
        fn public_key_is_ec_p256(_key: &()) -> bool {
            false
        }
        fn public_key_to_uncompressed_x962_point(_key: &()) -> Vec<u8> {
            Vec::new()
        }
        fn ecdh_p256(_public_key: &(), _private_key: &()) -> [u8; 32] {
            [0; 32]
        }
        fn hkdf_sha256_aes128_key(_key_material: &[u8], _salt: &[u8], _info: &[u8]) -> [u8; 16] {
            [0; 16]
        }
        fn random_bytes(length: usize) -> Vec<u8> {
            vec![0; length]
        }
        fn aead_seal(
            _algorithm: AeadAlgorithm,
            _key: &[u8],
            _plaintext: &[u8],
            _nonce: &[u8],
            _additional_data: &[u8],
        ) -> Vec<u8> {
            Vec::new()
        }
        fn aead_open(
            _algorithm: AeadAlgorithm,
            _key: &[u8],
            _ciphertext: &[u8],
            _nonce: &[u8],
            _additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            None
        }
        fn hmac_sha256(_key: &[u8], _data: &[u8]) -> [u8; 32] {
            [0; 32]
        }
        fn hmac_sha256_verify(_key: &[u8], _data: &[u8], _mac: &[u8; 32]) -> bool {
            false
        }
    }

    struct FakeRequest;

    impl Request for FakeRequest {}

    /// What a download call does.
    #[derive(Clone)]
    enum Reply {
        /// Answers on the queue, as the real connection does.
        Respond(SecurityDomainState),
        /// Keeps the callback for the test to run later.
        Capture,
        /// Drops the callback, so the request never completes.
        Silent,
    }

    /// The fake of `TrustedVaultConnection`. Only the domain state download is
    /// used by these tests. The other calls drop their callbacks.
    struct FakeConnection {
        queue: TaskQueue,
        /// The replies of the next calls, in order.
        script: VecDeque<Reply>,
        /// The reply of the calls after the script.
        default_reply: Reply,
        /// The security domain of every download call.
        calls: Vec<SecurityDomainId>,
        /// The callbacks of the calls that captured them, in call order.
        captured: VecDeque<DownloadSecurityDomainStateCallback>,
    }

    impl FakeConnection {
        fn new(queue: TaskQueue) -> Self {
            Self {
                queue,
                script: VecDeque::new(),
                default_reply: Reply::Silent,
                calls: Vec::new(),
                captured: VecDeque::new(),
            }
        }
    }

    impl TrustedVaultConnection<FakeCrypto> for FakeConnection {
        type AccountInfo = TestAccount;

        fn register_authentication_factor(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            _member_keys_source: &MemberKeysSource,
            _authentication_factor_public_key: &SecureBoxPublicKey<FakeCrypto>,
            _authentication_factor_type_and_registration_params: AuthenticationFactorTypeAndRegistrationParams,
            _callback: RegisterAuthenticationFactorCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn register_local_device_without_keys(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            _device_public_key: &SecureBoxPublicKey<FakeCrypto>,
            _callback: RegisterAuthenticationFactorCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn reregister_local_device(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            _trusted_vault_keys: &[TrustedVaultKeyAndVersion],
            _device_public_key: &SecureBoxPublicKey<FakeCrypto>,
            _callback: RegisterAuthenticationFactorCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn download_new_keys(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            _known_trusted_vault_keys: &[TrustedVaultKeyAndVersion],
            _device_key_pair: Box<SecureBoxKeyPair<FakeCrypto>>,
            _callback: DownloadNewKeysCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn download_security_domain_state(
            &mut self,
            _account_info: &TestAccount,
            security_domain: SecurityDomainId,
            callback: DownloadSecurityDomainStateCallback,
        ) -> Box<dyn Request> {
            self.calls.push(security_domain);
            let reply = self
                .script
                .pop_front()
                .unwrap_or_else(|| self.default_reply.clone());
            match reply {
                Reply::Respond(state) => {
                    let _ = self.queue.post(move || callback(state));
                }
                Reply::Capture => self.captured.push_back(callback),
                Reply::Silent => drop(callback),
            }
            Box::new(FakeRequest)
        }

        fn download_gaia_password_public_key(
            &mut self,
            _account_info: &TestAccount,
            _callback: DownloadGaiaPasswordPublicKeyCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn rotate_shared_key(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            _last_trusted_vault_key_and_version: &TrustedVaultKeyAndVersion,
            _new_trusted_vault_key: &[u8],
            _callback: RotateSharedKeyCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn download_authentication_factors_registration_state(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            _callback: DownloadAuthenticationFactorsRegistrationStateCallback<FakeCrypto>,
            _keep_alive_callback: Box<dyn FnMut()>,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn download_authentication_factors_registration_state_filtered(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            _recovery_factor_filter: BTreeSet<SecurityDomainMember_MemberType>,
            _force_strong_read: bool,
            _callback: DownloadAuthenticationFactorsRegistrationStateCallback<FakeCrypto>,
            _keep_alive_callback: Box<dyn FnMut()>,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn download_product_keys(
            &mut self,
            _account_info: &TestAccount,
            _product_name: &str,
            _domain_keys: &[TrustedVaultKeyAndVersion],
            _callback: DownloadProductKeysCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }

        fn upload_product_key(
            &mut self,
            _account_info: &TestAccount,
            _product_name: &str,
            _wrapping_domain_key: &TrustedVaultKeyAndVersion,
            _product_key: &[u8],
            _callback: UploadProductKeyCallback,
        ) -> Box<dyn Request> {
            Box::new(FakeRequest)
        }
    }

    /// What a `FetchKeys()` call does.
    #[derive(Clone, Copy, Default)]
    enum FetchReply {
        /// Drops the callback.
        #[default]
        Silent,
        /// Keeps the callback for the test to run later.
        Capture,
        /// Runs the callback at once with one key, `{1, 2, 3}` at version 1.
        SyncWithKey,
    }

    /// The fake of `DomainStateHandler::Delegate`.
    #[derive(Default)]
    struct FakeDelegate {
        /// The security domain of every change notification.
        changed: Vec<SecurityDomainId>,
        fetch_calls: usize,
        fetch_reply: FetchReply,
        captured_fetch: VecDeque<FetchKeysCallback>,
    }

    impl DomainStateHandlerDelegate for FakeDelegate {
        type AccountInfo = TestAccount;

        fn on_degraded_recoverability_changed(&mut self, security_domain: SecurityDomainId) {
            self.changed.push(security_domain);
        }

        fn fetch_keys(
            &mut self,
            _account_info: &TestAccount,
            _security_domain: SecurityDomainId,
            callback: FetchKeysCallback,
        ) {
            self.fetch_calls += 1;
            match self.fetch_reply {
                FetchReply::Silent => drop(callback),
                FetchReply::Capture => self.captured_fetch.push_back(callback),
                FetchReply::SyncWithKey => {
                    callback(&[TrustedVaultKeyAndVersion::new(vec![1, 2, 3], 1)])
                }
            }
        }
    }

    /// The in-memory storage, which is both the degraded recoverability storage
    /// and the key storage. The C++ tests use a file-backed local storage.
    #[derive(Default)]
    struct FakeStorage {
        degraded: Vec<(
            TestGaiaId,
            SecurityDomainId,
            LocalTrustedVaultDegradedRecoverabilityState,
        )>,
        keys: Vec<(TestGaiaId, SecurityDomainId, Vec<Vec<u8>>, i32)>,
        stale: Vec<(TestGaiaId, SecurityDomainId, bool)>,
    }

    impl FakeStorage {
        /// `ClearDomainDataForUser`: forgets the state of the domain of the user.
        fn clear_domain_data_for_user(&mut self, gaia_id: &GaiaId, domain: SecurityDomainId) {
            self.degraded
                .retain(|(gaia, d, _)| !(gaia == gaia_id && *d == domain));
            self.keys
                .retain(|(gaia, d, _, _)| !(gaia == gaia_id && *d == domain));
            self.stale
                .retain(|(gaia, d, _)| !(gaia == gaia_id && *d == domain));
        }
    }

    impl DegradedRecoverabilityStorage for FakeStorage {
        fn get_degraded_recoverability_state(
            &self,
            gaia_id: &GaiaId,
            domain: SecurityDomainId,
        ) -> LocalTrustedVaultDegradedRecoverabilityState {
            self.degraded
                .iter()
                .find(|(gaia, d, _)| gaia == gaia_id && *d == domain)
                .map(|(_, _, state)| state.clone())
                .unwrap_or_default()
        }

        fn set_degraded_recoverability_state(
            &mut self,
            gaia_id: &GaiaId,
            domain: SecurityDomainId,
            state: &LocalTrustedVaultDegradedRecoverabilityState,
        ) {
            self.degraded
                .retain(|(gaia, d, _)| !(gaia == gaia_id && *d == domain));
            self.degraded.push((gaia_id.clone(), domain, state.clone()));
        }
    }

    impl KeyStorage for FakeStorage {
        fn get_vault_keys(&self, gaia_id: &GaiaId, domain: SecurityDomainId) -> Vec<Vec<u8>> {
            self.keys
                .iter()
                .find(|(gaia, d, _, _)| gaia == gaia_id && *d == domain)
                .map(|(_, _, keys, _)| keys.clone())
                .unwrap_or_default()
        }

        fn get_last_key_version(&self, gaia_id: &GaiaId, domain: SecurityDomainId) -> i32 {
            self.keys
                .iter()
                .find(|(gaia, d, _, _)| gaia == gaia_id && *d == domain)
                .map_or(0, |(_, _, _, version)| *version)
        }

        fn set_vault_keys(
            &mut self,
            gaia_id: &GaiaId,
            domain: SecurityDomainId,
            keys: &[Vec<u8>],
            last_key_version: i32,
        ) {
            self.keys
                .retain(|(gaia, d, _, _)| !(gaia == gaia_id && *d == domain));
            self.keys
                .push((gaia_id.clone(), domain, keys.to_vec(), last_key_version));
        }

        fn get_keys_marked_as_stale_by_consumer(
            &self,
            gaia_id: &GaiaId,
            domain: SecurityDomainId,
        ) -> bool {
            self.stale
                .iter()
                .find(|(gaia, d, _)| gaia == gaia_id && *d == domain)
                .is_some_and(|(_, _, stale)| *stale)
        }

        fn set_keys_marked_as_stale_by_consumer(
            &mut self,
            gaia_id: &GaiaId,
            domain: SecurityDomainId,
            keys_marked_as_stale: bool,
        ) {
            self.stale
                .retain(|(gaia, d, _)| !(gaia == gaia_id && *d == domain));
            self.stale
                .push((gaia_id.clone(), domain, keys_marked_as_stale));
        }

        fn has_non_constant_key(&self, gaia_id: &GaiaId, domain: SecurityDomainId) -> bool {
            let constant_key = get_constant_trusted_vault_key();
            self.get_vault_keys(gaia_id, domain)
                .iter()
                .any(|key| *key != constant_key)
        }
    }

    type Slot<T> = Rc<RefCell<Option<T>>>;

    /// A callback that stores its bool argument, as `TestFuture<bool>` does.
    fn bool_slot() -> (Slot<bool>, Box<dyn FnOnce(bool)>) {
        let slot: Slot<bool> = Rc::new(RefCell::new(None));
        let stored = slot.clone();
        (
            slot,
            Box::new(move |value| *stored.borrow_mut() = Some(value)),
        )
    }

    /// A callback that stores the result of `IsEnrolled()`.
    fn enrolled_slot() -> (Slot<(bool, Staleness)>, IsEnrolledCallback) {
        let slot: Slot<(bool, Staleness)> = Rc::new(RefCell::new(None));
        let stored = slot.clone();
        (
            slot,
            Box::new(move |is_enrolled, staleness| {
                *stored.borrow_mut() = Some((is_enrolled, staleness))
            }),
        )
    }

    fn recoverability(status: TrustedVaultRecoverabilityStatus) -> SecurityDomainState {
        SecurityDomainState {
            recoverability_status: status,
            ..Default::default()
        }
    }

    fn enrollment(status: TrustedVaultEnrollmentStatus) -> SecurityDomainState {
        SecurityDomainState {
            enrollment_status: status,
            ..Default::default()
        }
    }

    fn stored_state(
        value: Option<DegradedRecoverabilityValue>,
        last_refresh: Option<Time>,
    ) -> LocalTrustedVaultDegradedRecoverabilityState {
        LocalTrustedVaultDegradedRecoverabilityState {
            degraded_recoverability_value: value,
            last_refresh_time_millis_since_unix_epoch: last_refresh.map(time_to_proto_time),
            unknown_fields: Vec::new(),
        }
    }

    /// The histogram name of the `ChromeSync` domain, or of `HwProtected` for
    /// passkeys, as the C++ tests name them.
    fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        if count == 0 {
            assert_eq!(0, histograms.count(name, sample), "{name}");
        } else {
            assert_eq!(vec![sample; count], histograms.samples(name), "{name}");
        }
    }

    fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
        assert_eq!(count, histograms.total(name), "{name}");
    }

    /// The samples of `name` recorded at or after `from`.
    fn samples_since(histograms: &Histograms, name: &str, from: usize) -> Vec<i64> {
        histograms.samples(name)[from..].to_vec()
    }

    const CHROME_SYNC_VALUE: &str =
        "TrustedVault.TrustedVaultDegradedRecoverabilityValue.ChromeSync";
    const CHROME_SYNC_COMPLETION: &str =
        "TrustedVault.RecoverabilityStatusOnRequestCompletion.ChromeSync";
    const CHROME_SYNC_HINT: &str =
        "TrustedVault.TrustedVaultHintDegradedRecoverabilityChangedReason.ChromeSync";

    /// The test environment: a mock-time queue, the fakes, and the histograms.
    struct Fixture {
        queue: TaskQueue,
        histograms: Histograms,
        storage: Rc<RefCell<FakeStorage>>,
        connection: Rc<RefCell<FakeConnection>>,
        delegate: Rc<RefCell<FakeDelegate>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            Self {
                connection: Rc::new(RefCell::new(FakeConnection::new(queue.clone()))),
                queue,
                histograms: Histograms::default(),
                storage: Rc::new(RefCell::new(FakeStorage::default())),
                delegate: Rc::new(RefCell::new(FakeDelegate::default())),
            }
        }

        fn handler(
            &self,
            domain: SecurityDomainId,
        ) -> DomainStateHandlerImpl<FakeCrypto, TestAccount> {
            DomainStateHandlerImpl::<FakeCrypto, TestAccount>::new(
                self.connection.clone(),
                self.delegate.clone(),
                DomainStateStorages {
                    degraded_recoverability: self.storage.clone(),
                    keys: self.storage.clone(),
                },
                test_account(),
                domain,
                self.queue.clone(),
                self.histograms.clone(),
            )
        }

        fn now(&self) -> Time {
            self.queue.now()
        }

        /// Moves time forward, running the tasks that become due.
        fn advance(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        /// Runs the tasks that are due now.
        fn flush(&self) {
            self.queue.run_until_idle();
        }

        fn download_calls(&self) -> usize {
            self.connection.borrow().calls.len()
        }

        fn set_default_reply(&self, reply: Reply) {
            self.connection.borrow_mut().default_reply = reply;
        }

        fn push_reply(&self, reply: Reply) {
            self.connection.borrow_mut().script.push_back(reply);
        }

        /// Runs the newest captured download callback with `state`. The
        /// older ones stay pending, as the C++ tests keep the first callback
        /// and run the second.
        fn complete_captured_download(&self, state: SecurityDomainState) {
            let callback = self
                .connection
                .borrow_mut()
                .captured
                .pop_back()
                .expect("a captured download callback");
            callback(state);
        }

        fn captured_downloads(&self) -> usize {
            self.connection.borrow().captured.len()
        }

        /// Runs the oldest captured `FetchKeys()` callback with `keys`.
        fn complete_captured_fetch(&self, keys: &[TrustedVaultKeyAndVersion]) {
            let callback = self
                .delegate
                .borrow_mut()
                .captured_fetch
                .pop_front()
                .expect("a captured fetch callback");
            callback(keys);
        }

        fn captured_fetches(&self) -> usize {
            self.delegate.borrow().captured_fetch.len()
        }

        fn set_fetch_reply(&self, reply: FetchReply) {
            self.delegate.borrow_mut().fetch_reply = reply;
        }

        fn changed_count(&self) -> usize {
            self.delegate.borrow().changed.len()
        }

        fn store_degraded(
            &self,
            domain: SecurityDomainId,
            state: LocalTrustedVaultDegradedRecoverabilityState,
        ) {
            self.storage.borrow_mut().set_degraded_recoverability_state(
                &test_account().gaia,
                domain,
                &state,
            );
        }

        fn stored_degraded(
            &self,
            domain: SecurityDomainId,
        ) -> LocalTrustedVaultDegradedRecoverabilityState {
            self.storage
                .borrow()
                .get_degraded_recoverability_state(&test_account().gaia, domain)
        }

        fn store_keys(&self, domain: SecurityDomainId, keys: Vec<Vec<u8>>) {
            self.storage
                .borrow_mut()
                .set_vault_keys(&test_account().gaia, domain, &keys, 1);
        }

        fn set_stale(&self, domain: SecurityDomainId, stale: bool) {
            self.storage
                .borrow_mut()
                .set_keys_marked_as_stale_by_consumer(&test_account().gaia, domain, stale);
        }

        fn clear_domain_data(&self, domain: SecurityDomainId) {
            self.storage
                .borrow_mut()
                .clear_domain_data_for_user(&test_account().gaia, domain);
        }
    }

    fn key_123() -> Vec<Vec<u8>> {
        vec![vec![1, 2, 3]]
    }

    #[test]
    fn should_record_the_degraded_recoverability_value_on_start() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(Some(DegradedRecoverabilityValue::kNotDegraded), None),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        expect_unique_sample(&fx.histograms, CHROME_SYNC_VALUE, 1, 0);

        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        expect_unique_sample(&fx.histograms, CHROME_SYNC_VALUE, 1, 1);
    }

    #[test]
    fn should_pend_the_callback_until_the_first_refresh_is_called() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::Degraded,
        )));
        let (future1, callback1) = bool_slot();
        let (future2, callback2) = bool_slot();

        handler.get_is_recoverability_degraded(callback1);
        handler.get_is_recoverability_degraded(callback2);
        fx.flush();

        assert_eq!(Some(true), *future1.borrow());
        assert_eq!(Some(true), *future2.borrow());
        assert_eq!(1, fx.download_calls());
    }

    #[test]
    fn should_invoke_the_callback_immediately_when_the_first_refresh_is_already_called() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(
                Some(DegradedRecoverabilityValue::kNotDegraded),
                Some(fx.now()),
            ),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        let (future, callback) = bool_slot();

        handler.get_is_recoverability_degraded(callback);
        assert_eq!(None, *future.borrow());
        fx.flush();

        assert_eq!(Some(false), *future.borrow());
        assert_eq!(0, fx.download_calls());
    }

    #[test]
    fn should_refresh_immediately_and_record_the_reason() {
        let fx = Fixture::new();
        fx.set_default_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        )));
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.advance(TimeDelta::from_millis(1));

        let calls_before = fx.download_calls();
        handler.hint_degraded_recoverability_changed(HintReason::PersistentAuthErrorResolved);

        assert_eq!(calls_before + 1, fx.download_calls());
        expect_unique_sample(
            &thread_histograms(),
            CHROME_SYNC_HINT,
            HintReason::PersistentAuthErrorResolved as i64,
            1,
        );
    }

    #[test]
    fn should_refresh_once_per_short_period() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(Some(DegradedRecoverabilityValue::kDegraded), Some(fx.now())),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        handler.get_is_recoverability_degraded(Box::new(|_| {}));

        fx.advance(SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD + TimeDelta::from_millis(1));

        assert_eq!(1, fx.download_calls());
    }

    #[test]
    fn should_refresh_once_per_long_period() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(
                Some(DegradedRecoverabilityValue::kNotDegraded),
                Some(fx.now()),
            ),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        handler.get_is_recoverability_degraded(Box::new(|_| {}));

        fx.advance(SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD + TimeDelta::from_millis(1));
        assert_eq!(0, fx.download_calls());

        fx.advance(
            LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD
                - SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD,
        );
        assert_eq!(1, fx.download_calls());
    }

    #[test]
    fn should_switch_to_short_period() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::Degraded,
        )));

        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.advance(TimeDelta::from_millis(1));

        assert_eq!(
            vec![SecurityDomainId::ChromeSync],
            fx.delegate.borrow().changed
        );
        let calls_before = fx.download_calls();
        fx.advance(SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD + TimeDelta::from_millis(1));
        assert_eq!(calls_before + 1, fx.download_calls());
    }

    #[test]
    fn should_switch_to_long_period() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(Some(DegradedRecoverabilityValue::kDegraded), Some(fx.now())),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        )));

        fx.advance(SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD + TimeDelta::from_millis(1));
        assert_eq!(
            vec![SecurityDomainId::ChromeSync],
            fx.delegate.borrow().changed
        );
        assert_eq!(1, fx.download_calls());

        fx.advance(SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD + TimeDelta::from_millis(1));
        assert_eq!(1, fx.download_calls());

        fx.advance(
            LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD
                - SHORT_DEGRADED_RECOVERABILITY_REFRESH_PERIOD,
        );
        assert_eq!(2, fx.download_calls());
    }

    #[test]
    fn should_write_the_state_immediately_with_recoverability_degraded_and_current_time() {
        let fx = Fixture::new();
        fx.set_default_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        )));
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.advance(TimeDelta::from_millis(1));

        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::Degraded,
        )));
        handler.hint_degraded_recoverability_changed(HintReason::RecoveryMethodAdded);
        fx.flush();

        let stored = fx.stored_degraded(SecurityDomainId::ChromeSync);
        assert_eq!(
            DegradedRecoverabilityValue::kDegraded,
            stored.degraded_recoverability_value()
        );
        assert_eq!(
            time_to_proto_time(fx.now()),
            stored.last_refresh_time_millis_since_unix_epoch()
        );
    }

    #[test]
    fn should_write_the_state_immediately_with_recoverability_not_degraded_and_current_time() {
        let fx = Fixture::new();
        fx.set_default_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::Degraded,
        )));
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.advance(TimeDelta::from_millis(1));

        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        )));
        handler.hint_degraded_recoverability_changed(HintReason::RecoveryMethodAdded);
        fx.flush();

        let stored = fx.stored_degraded(SecurityDomainId::ChromeSync);
        assert_eq!(
            DegradedRecoverabilityValue::kNotDegraded,
            stored.degraded_recoverability_value()
        );
        assert_eq!(
            time_to_proto_time(fx.now()),
            stored.last_refresh_time_millis_since_unix_epoch()
        );
    }

    #[test]
    fn should_compute_the_next_refresh_time_based_on_the_stored_state() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(None, Some(fx.now() - TimeDelta::from_minutes(1))),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        assert_eq!(0, fx.download_calls());

        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.advance(
            LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD - TimeDelta::from_minutes(1)
                + TimeDelta::from_millis(1),
        );

        assert_eq!(1, fx.download_calls());
    }

    #[test]
    fn should_record_degraded_recoverability_status_on_request_completion() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        let name = CHROME_SYNC_COMPLETION;

        // Not degraded.
        fx.set_default_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        )));
        let before = fx.histograms.samples(name).len();
        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.advance(TimeDelta::from_millis(1));
        assert_eq!(
            vec![TrustedVaultRecoverabilityStatus::NotDegraded as i64],
            samples_since(&fx.histograms, name, before)
        );

        // Degraded, from a hint.
        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::Degraded,
        )));
        let before = fx.histograms.samples(name).len();
        handler.hint_degraded_recoverability_changed(HintReason::RecoveryMethodAdded);
        fx.flush();
        assert_eq!(
            vec![TrustedVaultRecoverabilityStatus::Degraded as i64],
            samples_since(&fx.histograms, name, before)
        );

        // Error, from a hint.
        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::Error,
        )));
        let before = fx.histograms.samples(name).len();
        handler.hint_degraded_recoverability_changed(HintReason::RecoveryMethodAdded);
        fx.flush();
        assert_eq!(
            vec![TrustedVaultRecoverabilityStatus::Error as i64],
            samples_since(&fx.histograms, name, before)
        );
    }

    #[test]
    fn should_record_histograms_for_passkeys_security_domain() {
        let fx = Fixture::new();
        fx.set_default_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        )));
        let mut handler = fx.handler(SecurityDomainId::Passkeys);

        handler.get_is_recoverability_degraded(Box::new(|_| {}));
        fx.advance(TimeDelta::from_millis(1));

        expect_unique_sample(
            &fx.histograms,
            "TrustedVault.TrustedVaultDegradedRecoverabilityValue.HwProtected",
            i64::from(DegradedRecoverabilityValue::kUnknown.0),
            1,
        );
        expect_unique_sample(
            &fx.histograms,
            "TrustedVault.RecoverabilityStatusOnRequestCompletion.HwProtected",
            TrustedVaultRecoverabilityStatus::NotDegraded as i64,
            1,
        );

        handler.hint_degraded_recoverability_changed(HintReason::PersistentAuthErrorResolved);
        expect_unique_sample(
            &thread_histograms(),
            "TrustedVault.TrustedVaultHintDegradedRecoverabilityChangedReason.HwProtected",
            HintReason::PersistentAuthErrorResolved as i64,
            1,
        );
    }

    #[test]
    fn should_reset_cached_state_stop_refresh_and_notify_delegate() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(Some(DegradedRecoverabilityValue::kDegraded), Some(fx.now())),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);

        let (initial_future, initial_callback) = bool_slot();
        handler.get_is_recoverability_degraded(initial_callback);
        fx.flush();
        assert_eq!(Some(true), *initial_future.borrow());

        handler.reset();
        assert_eq!(
            vec![SecurityDomainId::ChromeSync],
            fx.delegate.borrow().changed
        );
        let calls_before = fx.download_calls();
        fx.advance(LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD + TimeDelta::from_millis(1));
        assert_eq!(calls_before, fx.download_calls());

        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        )));
        let (refreshed_future, refreshed_callback) = bool_slot();
        handler.get_is_recoverability_degraded(refreshed_callback);
        fx.advance(TimeDelta::from_millis(1));
        assert_eq!(Some(false), *refreshed_future.borrow());
        assert_eq!(calls_before + 1, fx.download_calls());
    }

    #[test]
    fn should_resolve_pending_callback_on_reset() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        // The download callback is dropped, so the request never completes.
        fx.set_default_reply(Reply::Silent);
        let (pending_future, pending_callback) = bool_slot();

        handler.get_is_recoverability_degraded(pending_callback);
        fx.advance(TimeDelta::from_millis(1));
        assert_eq!(None, *pending_future.borrow());
        assert_eq!(0, fx.changed_count());

        handler.reset();
        fx.flush();

        assert_eq!(Some(false), *pending_future.borrow());
    }

    #[test]
    fn should_return_enrolled_fresh_immediately_when_local_non_stale_key_exists() {
        let fx = Fixture::new();
        fx.store_keys(SecurityDomainId::Passkeys, key_123());
        let mut handler = fx.handler(SecurityDomainId::Passkeys);
        let (future, callback) = enrolled_slot();

        handler.is_enrolled(callback);
        assert_eq!(None, *future.borrow());
        fx.flush();

        assert_eq!(Some((true, Staleness::Fresh)), *future.borrow());
        assert_eq!(0, fx.delegate.borrow().fetch_calls);
        assert_eq!(0, fx.download_calls());
    }

    #[test]
    fn should_not_short_circuit_is_enrolled_when_only_constant_key_exists() {
        let fx = Fixture::new();
        fx.store_keys(
            SecurityDomainId::ChromeSync,
            vec![get_constant_trusted_vault_key()],
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        fx.push_reply(Reply::Respond(enrollment(
            TrustedVaultEnrollmentStatus::NotEnrolled,
        )));
        let (future, callback) = enrolled_slot();

        handler.is_enrolled(callback);
        fx.flush();

        assert_eq!(Some((false, Staleness::Fresh)), *future.borrow());
        assert_eq!(0, fx.delegate.borrow().fetch_calls);
        assert_eq!(1, fx.download_calls());
    }

    #[test]
    fn should_query_server_for_is_enrolled_without_starting_recoverability_polling() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::Passkeys);
        let cases = [
            (
                TrustedVaultEnrollmentStatus::Enrolled,
                true,
                Staleness::Fresh,
            ),
            (
                TrustedVaultEnrollmentStatus::NotEnrolled,
                false,
                Staleness::Fresh,
            ),
            (
                TrustedVaultEnrollmentStatus::Error,
                false,
                Staleness::Unknown,
            ),
        ];
        let name = "TrustedVault.RecoverabilityStatusOnRequestCompletion.HwProtected";

        for (server_status, expected_is_enrolled, expected_staleness) in cases {
            fx.push_reply(Reply::Respond(SecurityDomainState {
                enrollment_status: server_status,
                recoverability_status: TrustedVaultRecoverabilityStatus::Degraded,
            }));
            let (future, callback) = enrolled_slot();
            handler.is_enrolled(callback);
            fx.flush();
            assert_eq!(
                Some((expected_is_enrolled, expected_staleness)),
                *future.borrow()
            );
        }

        expect_total_count(&fx.histograms, name, 0);
        assert_eq!(
            DegradedRecoverabilityValue::kDegraded,
            fx.stored_degraded(SecurityDomainId::Passkeys)
                .degraded_recoverability_value()
        );
        assert_eq!(1, fx.changed_count());

        let calls_before = fx.download_calls();
        fx.advance(LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD + TimeDelta::from_millis(1));
        assert_eq!(calls_before, fx.download_calls());
    }

    #[test]
    fn should_reschedule_periodic_refresh_on_spontaneous_is_enrolled() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(
                Some(DegradedRecoverabilityValue::kNotDegraded),
                Some(fx.now()),
            ),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        let (initial_future, initial_callback) = bool_slot();
        handler.get_is_recoverability_degraded(initial_callback);
        fx.flush();
        assert_eq!(Some(false), *initial_future.borrow());

        fx.advance(LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD - TimeDelta::from_minutes(5));
        assert_eq!(0, fx.download_calls());

        fx.push_reply(Reply::Respond(SecurityDomainState {
            enrollment_status: TrustedVaultEnrollmentStatus::NotEnrolled,
            recoverability_status: TrustedVaultRecoverabilityStatus::NotDegraded,
        }));
        let (is_enrolled_future, is_enrolled_callback) = enrolled_slot();
        handler.is_enrolled(is_enrolled_callback);
        fx.flush();
        assert_eq!(
            Some((false, Staleness::Fresh)),
            *is_enrolled_future.borrow()
        );
        assert_eq!(1, fx.download_calls());

        fx.advance(LONG_DEGRADED_RECOVERABILITY_REFRESH_PERIOD - TimeDelta::from_minutes(1));
        assert_eq!(1, fx.download_calls());

        fx.advance(TimeDelta::from_minutes(1) + TimeDelta::from_millis(1));
        assert_eq!(2, fx.download_calls());
    }

    #[test]
    fn should_fetch_keys_and_return_fresh_when_stale_local_keys_recovered() {
        let fx = Fixture::new();
        fx.store_keys(SecurityDomainId::Passkeys, key_123());
        fx.set_stale(SecurityDomainId::Passkeys, true);
        fx.set_fetch_reply(FetchReply::Capture);
        let mut handler = fx.handler(SecurityDomainId::Passkeys);
        let (future1, callback1) = enrolled_slot();
        let (future2, callback2) = enrolled_slot();

        handler.is_enrolled(callback1);
        handler.is_enrolled(callback2);
        assert_eq!(1, fx.delegate.borrow().fetch_calls);
        assert_eq!(1, fx.captured_fetches());
        assert_eq!(0, fx.download_calls());

        fx.set_stale(SecurityDomainId::Passkeys, false);
        fx.complete_captured_fetch(&[TrustedVaultKeyAndVersion::new(vec![1, 2, 3], 1)]);
        fx.flush();

        assert_eq!(Some((true, Staleness::Fresh)), *future1.borrow());
        assert_eq!(Some((true, Staleness::Fresh)), *future2.borrow());
    }

    #[test]
    fn should_fallback_to_server_when_stale_local_key_recovery_fails() {
        let fx = Fixture::new();
        fx.store_keys(SecurityDomainId::Passkeys, key_123());
        fx.set_stale(SecurityDomainId::Passkeys, true);
        let mut handler = fx.handler(SecurityDomainId::Passkeys);
        let cases = [
            (
                TrustedVaultEnrollmentStatus::Enrolled,
                true,
                Staleness::Fresh,
            ),
            (
                TrustedVaultEnrollmentStatus::NotEnrolled,
                false,
                Staleness::Fresh,
            ),
            (TrustedVaultEnrollmentStatus::Error, true, Staleness::Stale),
        ];

        for (server_status, expected_is_enrolled, expected_staleness) in cases {
            fx.set_fetch_reply(FetchReply::SyncWithKey);
            fx.push_reply(Reply::Respond(enrollment(server_status)));
            let (future, callback) = enrolled_slot();

            handler.is_enrolled(callback);
            fx.flush();

            assert_eq!(
                Some((expected_is_enrolled, expected_staleness)),
                *future.borrow()
            );
        }
    }

    #[test]
    fn should_coalesce_concurrent_is_enrolled_server_requests() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::Passkeys);
        fx.push_reply(Reply::Capture);
        let (future1, callback1) = enrolled_slot();
        let (future2, callback2) = enrolled_slot();

        handler.is_enrolled(callback1);
        handler.is_enrolled(callback2);
        assert_eq!(1, fx.download_calls());
        assert_eq!(1, fx.captured_downloads());

        fx.complete_captured_download(enrollment(TrustedVaultEnrollmentStatus::Enrolled));
        fx.flush();

        assert_eq!(Some((true, Staleness::Fresh)), *future1.borrow());
        assert_eq!(Some((true, Staleness::Fresh)), *future2.borrow());
    }

    #[test]
    fn should_share_domain_state_request_between_refresh_and_is_enrolled() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        fx.push_reply(Reply::Capture);
        let (degraded_future, degraded_callback) = bool_slot();
        handler.get_is_recoverability_degraded(degraded_callback);
        fx.advance(TimeDelta::from_millis(1));
        assert_eq!(1, fx.captured_downloads());

        let (enrolled_future, enrolled_callback) = enrolled_slot();
        handler.is_enrolled(enrolled_callback);
        assert_eq!(1, fx.download_calls());

        fx.complete_captured_download(SecurityDomainState {
            enrollment_status: TrustedVaultEnrollmentStatus::Enrolled,
            recoverability_status: TrustedVaultRecoverabilityStatus::Degraded,
        });
        fx.flush();

        assert_eq!(Some(true), *degraded_future.borrow());
        assert_eq!(Some((true, Staleness::Fresh)), *enrolled_future.borrow());
        assert_eq!(
            vec![SecurityDomainId::ChromeSync],
            fx.delegate.borrow().changed
        );
    }

    #[test]
    fn should_restart_in_flight_is_enrolled_request_on_recoverability_hint() {
        let fx = Fixture::new();
        fx.store_degraded(
            SecurityDomainId::ChromeSync,
            stored_state(
                Some(DegradedRecoverabilityValue::kNotDegraded),
                Some(fx.now()),
            ),
        );
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        let (initial_future, initial_callback) = bool_slot();
        handler.get_is_recoverability_degraded(initial_callback);
        fx.flush();
        assert_eq!(Some(false), *initial_future.borrow());

        fx.push_reply(Reply::Capture);
        fx.push_reply(Reply::Capture);
        let (future1, callback1) = enrolled_slot();
        let (future2, callback2) = enrolled_slot();
        handler.is_enrolled(callback1);
        handler.is_enrolled(callback2);
        assert_eq!(1, fx.captured_downloads());

        handler.hint_degraded_recoverability_changed(HintReason::Enrolled);
        assert_eq!(2, fx.captured_downloads());

        fx.complete_captured_download(SecurityDomainState {
            enrollment_status: TrustedVaultEnrollmentStatus::Enrolled,
            recoverability_status: TrustedVaultRecoverabilityStatus::Degraded,
        });
        fx.flush();

        assert_eq!(Some((true, Staleness::Fresh)), *future1.borrow());
        assert_eq!(Some((true, Staleness::Fresh)), *future2.borrow());
        assert_eq!(
            vec![SecurityDomainId::ChromeSync],
            fx.delegate.borrow().changed
        );
    }

    #[test]
    fn should_reevaluate_or_restart_pending_is_enrolled_on_reset() {
        let fx = Fixture::new();
        {
            let mut handler = fx.handler(SecurityDomainId::Passkeys);
            fx.push_reply(Reply::Capture);
            fx.push_reply(Reply::Capture);
            let (future, callback) = enrolled_slot();

            handler.is_enrolled(callback);
            assert_eq!(1, fx.captured_downloads());

            handler.reset();
            assert_eq!(None, *future.borrow());
            assert_eq!(2, fx.captured_downloads());

            fx.complete_captured_download(enrollment(TrustedVaultEnrollmentStatus::NotEnrolled));
            fx.flush();
            assert_eq!(Some((false, Staleness::Fresh)), *future.borrow());
        }
        {
            let mut handler = fx.handler(SecurityDomainId::Passkeys);
            fx.push_reply(Reply::Silent);
            let (future, callback) = enrolled_slot();

            handler.is_enrolled(callback);
            assert_eq!(3, fx.download_calls());

            fx.store_keys(SecurityDomainId::Passkeys, key_123());
            fx.set_stale(SecurityDomainId::Passkeys, false);
            handler.reset();
            fx.flush();

            assert_eq!(Some((true, Staleness::Fresh)), *future.borrow());
        }
        {
            fx.store_keys(SecurityDomainId::Passkeys, key_123());
            fx.set_stale(SecurityDomainId::Passkeys, true);
            let mut handler = fx.handler(SecurityDomainId::Passkeys);
            fx.set_fetch_reply(FetchReply::Capture);
            let (future, callback) = enrolled_slot();

            handler.is_enrolled(callback);
            assert_eq!(1, fx.captured_fetches());

            fx.clear_domain_data(SecurityDomainId::Passkeys);
            let calls_before = fx.download_calls();
            handler.reset();
            fx.flush();
            assert_eq!(None, *future.borrow());
            assert_eq!(calls_before, fx.download_calls());

            fx.push_reply(Reply::Respond(enrollment(
                TrustedVaultEnrollmentStatus::NotEnrolled,
            )));
            fx.complete_captured_fetch(&[]);
            fx.flush();
            assert_eq!(Some((false, Staleness::Fresh)), *future.borrow());
        }
    }

    #[test]
    fn should_not_invoke_pending_is_enrolled_on_destruction() {
        let fx = Fixture::new();
        {
            let mut handler = Box::new(fx.handler(SecurityDomainId::Passkeys));
            fx.push_reply(Reply::Silent);
            let (future, callback) = enrolled_slot();

            handler.is_enrolled(callback);
            assert_eq!(1, fx.download_calls());
            drop(handler);
            fx.flush();

            assert_eq!(None, *future.borrow());
        }
        {
            fx.store_keys(SecurityDomainId::Passkeys, key_123());
            fx.set_stale(SecurityDomainId::Passkeys, true);
            fx.set_fetch_reply(FetchReply::Capture);
            let mut handler = Box::new(fx.handler(SecurityDomainId::Passkeys));
            let (future, callback) = enrolled_slot();

            handler.is_enrolled(callback);
            assert_eq!(1, fx.captured_fetches());
            drop(handler);
            fx.flush();

            let calls_before = fx.download_calls();
            fx.complete_captured_fetch(&[]);
            fx.flush();

            assert_eq!(calls_before, fx.download_calls());
            assert_eq!(None, *future.borrow());
        }
    }

    #[test]
    fn should_not_persist_recoverability_error_from_standalone_is_enrolled() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        let before = fx.histograms.samples(CHROME_SYNC_COMPLETION).len();
        fx.push_reply(Reply::Respond(SecurityDomainState {
            enrollment_status: TrustedVaultEnrollmentStatus::NotEnrolled,
            recoverability_status: TrustedVaultRecoverabilityStatus::Error,
        }));
        let (is_enrolled_future, is_enrolled_callback) = enrolled_slot();

        handler.is_enrolled(is_enrolled_callback);
        fx.flush();

        assert_eq!(
            Some((false, Staleness::Fresh)),
            *is_enrolled_future.borrow()
        );
        assert!(samples_since(&fx.histograms, CHROME_SYNC_COMPLETION, before).is_empty());
        assert!(fx
            .stored_degraded(SecurityDomainId::ChromeSync)
            .last_refresh_time_millis_since_unix_epoch
            .is_none());

        fx.push_reply(Reply::Respond(recoverability(
            TrustedVaultRecoverabilityStatus::Degraded,
        )));
        let (degraded_future, degraded_callback) = bool_slot();
        handler.get_is_recoverability_degraded(degraded_callback);
        fx.advance(TimeDelta::from_millis(1));

        assert_eq!(Some(true), *degraded_future.borrow());
    }

    #[test]
    fn should_restart_in_flight_periodic_refresh_on_recoverability_hint() {
        let fx = Fixture::new();
        let mut handler = fx.handler(SecurityDomainId::ChromeSync);
        fx.push_reply(Reply::Capture);
        fx.push_reply(Reply::Capture);
        let (degraded_future, degraded_callback) = bool_slot();

        handler.get_is_recoverability_degraded(degraded_callback);
        fx.advance(TimeDelta::from_millis(1));
        assert_eq!(1, fx.captured_downloads());

        handler.hint_degraded_recoverability_changed(HintReason::Enrolled);
        assert_eq!(2, fx.captured_downloads());

        fx.complete_captured_download(recoverability(
            TrustedVaultRecoverabilityStatus::NotDegraded,
        ));
        fx.flush();

        assert_eq!(Some(false), *degraded_future.borrow());
    }
}
