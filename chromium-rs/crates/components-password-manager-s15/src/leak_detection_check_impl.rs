// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/leak_detection_check_impl.{h,cc}`.
//!
//! The check starts an access token request (only for signed-in users) and
//! the payload preparation at the same time. When both are done, the network
//! request runs, and its response is analyzed. The C++ `RequestPayloadHelper`
//! is a part of the state of [`LeakDetectionCheckImpl`]. The callbacks of the
//! token request, the payload and the network response hold a `Weak` to the
//! state, so they do nothing once the check is dropped, as C++ `WeakPtr`s do.
//!
//! The identity manager, the URL loader factory and the network request are
//! traits or type parameters: the caller supplies them. The C++ `TimeCallback`
//! measures elapsed time with a `base::ElapsedTimer`. Here the time is read from
//! the [`Clock`] in [`LeakDetectionCheckDeps`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeTicks};
use components_autofill_s6::components::password_manager::core::browser::leak_detection::leak_detection_types::{
    IsLeaked, LeakDetectionError,
};
use components_autofill_s14::save_password_progress_logger::{
    SavePasswordProgressLogger, StringId,
};
use components_password_manager_s1::browser::features::password_features::MARK_ALL_CREDENTIALS_AS_LEAKED;
use components_password_manager_s1::common::password_manager_pref_names::PASSWORD_LEAK_DETECTION_ENABLED;
use components_password_manager_s2::browser::leak_detection::leak_detection_check::{
    LeakDetectionCallback, LeakDetectionCheck,
};
use components_password_manager_s2::browser::leak_detection::single_lookup_response::SingleLookupResponse;
use components_password_manager_s3::encryption_utils::CommutativeCipherLibrary;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s5::leak_detection::leak_detection_request_factory::{
    LeakDetectionRequestFactory, LeakDetectionRequestInterface, LookupSingleLeakCallback,
};
use components_password_manager_s7::password_manager_client::LeakDetectionInitiator;
use components_password_manager_s9::leak_detection_request_utils::{
    analyze_response, prepare_single_leak_request_data, request_access_token,
    AnalyzeResponseResult, IdentityManagerForLeakDetection, LookupSingleLeakData,
    LookupSingleLeakPayload,
};
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s3::safe_browsing_prefs::is_url_allowlisted_by_policy;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s5::access_token_fetcher::TokenCallback;
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use url_s2::gurl::GURL;

/// `LeakDetectionCheckImpl` histogram of the access token request.
const OBTAIN_ACCESS_TOKEN_TIME: &str = "PasswordManager.LeakDetection.ObtainAccessTokenTime";
/// `LeakDetectionCheckImpl` histogram of the network response.
const RECEIVE_SINGLE_LEAK_RESPONSE_TIME: &str =
    "PasswordManager.LeakDetection.ReceiveSingleLeakResponseTime";
/// `LeakDetectionCheckImpl` histogram of the analysis of the response.
const ANALYZE_SINGLE_LEAK_RESPONSE_RESULT: &str =
    "PasswordManager.LeakDetection.AnalyzeSingleLeakResponseResult";

/// `RequestPayloadHelper::Step::kPayloadData`.
const STEP_PAYLOAD_DATA: u32 = 1 << 0;
/// `RequestPayloadHelper::Step::kAccessToken`.
const STEP_ACCESS_TOKEN: u32 = 1 << 1;
/// `RequestPayloadHelper::Step::kAll`.
const STEP_ALL: u32 = STEP_PAYLOAD_DATA | STEP_ACCESS_TOKEN;

/// The calls of `signin::IdentityManager` that the check makes, on top of
/// [`IdentityManagerForLeakDetection`].
pub trait LeakDetectionIdentityManager: IdentityManagerForLeakDetection {
    /// `HasPrimaryAccount(signin::ConsentLevel::kSignin)`. A sync account also
    /// counts, because it implies a sign-in.
    fn has_primary_account_for_sign_in(&self) -> bool;
}

/// The services that the check uses, besides the identity manager and the
/// network request.
#[derive(Clone)]
pub struct LeakDetectionCheckDeps {
    /// The queue on which the callbacks of the payload and the analysis run.
    pub queue: TaskQueue,
    /// The hashes and the scrypt of the payload.
    pub primitives: Rc<dyn Primitives>,
    /// The commutative cipher of the payload.
    pub library: Rc<dyn CommutativeCipherLibrary>,
    /// The clock that measures the elapsed time for the histograms.
    pub clock: Rc<dyn Clock>,
    /// The histograms that the check records.
    pub histograms: Histograms,
    /// The feature states. `kMarkAllCredentialsAsLeaked` is read from here.
    pub features: Rc<FeatureList>,
}

/// `RequestPayloadHelper`: the token request and the payload, which are done in
/// parallel. The network request starts when both are done.
struct PayloadHelper<I: LeakDetectionIdentityManager, U: ?Sized> {
    /// Bit mask of the steps that are done.
    steps: u32,
    /// The identity manager of the profile.
    identity_manager: Rc<I>,
    /// The URL loader factory of the network request.
    url_loader_factory: Rc<U>,
    /// The request for the token. It is dropped when the token is received.
    token_fetcher: Option<I::Fetcher>,
    /// The token of a signed-in user. `None` for signed-out users.
    access_token: Option<String>,
    /// The API key of a signed-out user.
    api_key: Option<String>,
    /// The payload of the request.
    payload: LookupSingleLeakData,
}

/// The state of the check. It is shared with the callbacks through a `Weak`.
struct Inner<I, R>
where
    I: LeakDetectionIdentityManager,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload>,
{
    deps: LeakDetectionCheckDeps,
    /// The callback that gets the result. It is run once.
    callback: Option<LeakDetectionCallback>,
    /// `payload_helper_`. It is taken out when the network request starts.
    payload_helper: Option<PayloadHelper<I, R::UrlLoaderFactory>>,
    /// The network request. It is kept until the response arrives.
    request: Option<Box<R>>,
    /// `network_request_factory_`.
    network_request_factory: Box<dyn LeakDetectionRequestFactory<Request = R>>,
    /// The key of the client side encryption, used to analyze the response.
    encryption_key: Vec<u8>,
}

/// Performs a leak-check for {username, password} for Chrome users.
pub struct LeakDetectionCheckImpl<I, R>
where
    I: LeakDetectionIdentityManager,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload>,
{
    inner: Rc<RefCell<Inner<I, R>>>,
}

/// The time between `start` and the moment that `clock` is read, in milliseconds.
fn elapsed_millis(clock: &dyn Clock, start: TimeTicks) -> i64 {
    (clock.now_ticks() - start).in_millis()
}

/// Wraps a callback so that the elapsed time is recorded to `histogram` when the
/// callback runs (`TimeCallback`). The time is recorded before the callback
/// runs, even when the check has been dropped.
fn time_callback<A: 'static>(
    deps: &LeakDetectionCheckDeps,
    histogram: &'static str,
    callback: impl FnOnce(A) + 'static,
) -> impl FnOnce(A) + 'static {
    let clock = Rc::clone(&deps.clock);
    let histograms = deps.histograms.clone();
    let start = clock.now_ticks();
    move |arg| {
        histograms.record(histogram, elapsed_millis(&*clock, start));
        callback(arg)
    }
}

/// `IsURLBlockedByPolicy`. Logs the reason to `logger` when the URL is blocked.
pub fn is_url_blocked_by_policy(
    prefs: &PrefService,
    form_url: &GURL,
    logger: Option<&mut dyn SavePasswordProgressLogger>,
) -> bool {
    let is_blocked = is_url_allowlisted_by_policy(form_url, prefs);
    if let (true, Some(logger)) = (is_blocked, logger) {
        logger.log_message(StringId::LeakDetectionUrlBlocked);
    }
    is_blocked
}

/// `LeakDetectionCheck::CanStartLeakCheck`. Logs the reason to `logger` when the
/// check may not start.
pub fn can_start_leak_check(
    prefs: &PrefService,
    form_url: &GURL,
    mut logger: Option<&mut dyn SavePasswordProgressLogger>,
) -> bool {
    let is_leak_protection_on = prefs.get_boolean(PASSWORD_LEAK_DETECTION_ENABLED);
    if let (false, Some(logger)) = (is_leak_protection_on, logger.as_deref_mut()) {
        logger.log_message(StringId::LeakDetectionDisabledFeature);
    }
    is_leak_protection_on && !is_url_blocked_by_policy(prefs, form_url, logger)
}

impl<I, R> LeakDetectionCheckImpl<I, R>
where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    /// `LeakDetectionCheckImpl(identity_manager, url_loader_factory, api_key)`.
    /// `network_request_factory` is the factory that the C++ constructor makes by
    /// default. It is a parameter, since there is no default network request.
    pub fn new(
        identity_manager: Rc<I>,
        url_loader_factory: Rc<R::UrlLoaderFactory>,
        api_key: Option<String>,
        deps: LeakDetectionCheckDeps,
        network_request_factory: Box<dyn LeakDetectionRequestFactory<Request = R>>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                deps,
                callback: None,
                payload_helper: Some(PayloadHelper {
                    steps: 0,
                    identity_manager,
                    url_loader_factory,
                    token_fetcher: None,
                    access_token: None,
                    api_key,
                    payload: LookupSingleLeakData::default(),
                }),
                request: None,
                network_request_factory,
                encryption_key: Vec::new(),
            })),
        }
    }

    /// `HasAccountForRequest`: whether there is a Google account to use for the
    /// leak detection check. The primary account for sign-in is used. A missing
    /// identity manager has no account.
    pub fn has_account_for_request(identity_manager: Option<&I>) -> bool {
        identity_manager.is_some_and(|manager| manager.has_primary_account_for_sign_in())
    }

    /// `set_network_factory`, which the C++ compiles for unit tests only.
    pub fn set_network_factory(
        &mut self,
        factory: Box<dyn LeakDetectionRequestFactory<Request = R>>,
    ) {
        let old = std::mem::replace(
            &mut self.inner.borrow_mut().network_request_factory,
            factory,
        );
        drop(old);
    }
}

/// `RequestPayloadHelper::OnGotAccessToken`, and `OnAccessTokenRequestCompleted`
/// when the token was received.
fn on_got_access_token<I, R>(inner: &Rc<RefCell<Inner<I, R>>>, access_token: Option<String>)
where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    let old_fetcher = {
        let mut guard = inner.borrow_mut();
        let Some(helper) = guard.payload_helper.as_mut() else {
            return;
        };
        helper.access_token = access_token;
        helper.steps |= STEP_ACCESS_TOKEN;
        helper.token_fetcher.take()
    };
    // The fetcher is dropped outside the borrow, since dropping it can run code.
    drop(old_fetcher);
    check_all_steps_done(inner);
}

/// `RequestPayloadHelper::OnGotPayload`.
fn on_got_payload<I, R>(inner: &Rc<RefCell<Inner<I, R>>>, data: LookupSingleLeakData)
where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    {
        let mut guard = inner.borrow_mut();
        let Some(helper) = guard.payload_helper.as_mut() else {
            return;
        };
        helper.payload = data;
        helper.steps |= STEP_PAYLOAD_DATA;
    }
    check_all_steps_done(inner);
}

/// `RequestPayloadHelper::CheckAllStepsDone`. When both the token and the
/// payload are ready, the network request starts (`DoLeakRequest`).
fn check_all_steps_done<I, R>(inner: &Rc<RefCell<Inner<I, R>>>)
where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    let helper = {
        let mut guard = inner.borrow_mut();
        match guard.payload_helper.as_ref() {
            Some(helper) if helper.steps == STEP_ALL => {}
            _ => return,
        }
        guard.payload_helper.take()
    };
    let Some(helper) = helper else {
        return;
    };
    let PayloadHelper {
        token_fetcher,
        access_token,
        api_key,
        url_loader_factory,
        payload,
        ..
    } = helper;
    drop(token_fetcher);
    do_leak_request(inner, payload, access_token, api_key, url_loader_factory);
}

/// `LeakDetectionCheckImpl::DoLeakRequest`.
fn do_leak_request<I, R>(
    inner: &Rc<RefCell<Inner<I, R>>>,
    data: LookupSingleLeakData,
    access_token: Option<String>,
    api_key: Option<String>,
    url_loader_factory: Rc<R::UrlLoaderFactory>,
) where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    let LookupSingleLeakData {
        payload,
        encryption_key,
    } = data;
    let deps = {
        let mut guard = inner.borrow_mut();
        guard.encryption_key = encryption_key;
        guard.deps.clone()
    };
    if deps.features.is_enabled(&MARK_ALL_CREDENTIALS_AS_LEAKED) {
        on_analyze_single_leak_response(inner, AnalyzeResponseResult::Leaked);
        return;
    }

    let weak: Weak<RefCell<Inner<I, R>>> = Rc::downgrade(inner);
    let timed = time_callback(
        &deps,
        RECEIVE_SINGLE_LEAK_RESPONSE_TIME,
        move |(response, error): (
            Option<Box<SingleLookupResponse>>,
            Option<LeakDetectionError>,
        )| {
            if let Some(inner) = weak.upgrade() {
                on_lookup_single_leak_response(&inner, response, error);
            }
        },
    );
    let on_response: LookupSingleLeakCallback =
        Box::new(move |response, error| timed((response, error)));

    let mut request = {
        let guard = inner.borrow();
        guard.network_request_factory.create_network_request()
    };
    request.lookup_single_leak(
        &*url_loader_factory,
        access_token.as_deref(),
        api_key.as_deref(),
        payload,
        on_response,
    );
    let old = inner.borrow_mut().request.replace(request);
    drop(old);
}

/// `LeakDetectionCheckImpl::OnLookupSingleLeakResponse`. A missing response
/// with no error is reported as an invalid server response.
fn on_lookup_single_leak_response<I, R>(
    inner: &Rc<RefCell<Inner<I, R>>>,
    response: Option<Box<SingleLookupResponse>>,
    error: Option<LeakDetectionError>,
) where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    let old_request = inner.borrow_mut().request.take();
    drop(old_request);

    let Some(response) = response else {
        run_callback(
            inner,
            Err(error.unwrap_or(LeakDetectionError::InvalidServerResponse)),
        );
        return;
    };

    let (deps, encryption_key) = {
        let guard = inner.borrow();
        (guard.deps.clone(), guard.encryption_key.clone())
    };
    let weak = Rc::downgrade(inner);
    analyze_response(
        &deps.queue,
        &*deps.primitives,
        &*deps.library,
        *response,
        &encryption_key,
        move |result| {
            if let Some(inner) = weak.upgrade() {
                on_analyze_single_leak_response(&inner, result);
            }
        },
    );
}

/// `LeakDetectionCheckImpl::OnAnalyzeSingleLeakResponse`.
fn on_analyze_single_leak_response<I, R>(
    inner: &Rc<RefCell<Inner<I, R>>>,
    result: AnalyzeResponseResult,
) where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    let histograms = inner.borrow().deps.histograms.clone();
    histograms.record(ANALYZE_SINGLE_LEAK_RESPONSE_RESULT, result as i64);
    let is_leaked = result == AnalyzeResponseResult::Leaked;
    run_callback(inner, Ok(IsLeaked(is_leaked)));
}

/// Runs the result callback, once, outside the borrow of the state.
fn run_callback<I, R>(
    inner: &Rc<RefCell<Inner<I, R>>>,
    result: Result<IsLeaked, LeakDetectionError>,
) where
    I: LeakDetectionIdentityManager,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload>,
{
    let callback = inner.borrow_mut().callback.take();
    if let Some(callback) = callback {
        callback(result);
    }
}

impl<I, R> LeakDetectionCheck for LeakDetectionCheckImpl<I, R>
where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    type Initiator = LeakDetectionInitiator;
    type Form = PasswordForm;

    /// `LeakDetectionCheckImpl::Start`. The credentials are read here only: the
    /// result does not need them afterwards.
    fn start(
        &mut self,
        initiator: LeakDetectionInitiator,
        credentials: &PasswordForm,
        callback: LeakDetectionCallback,
    ) {
        let (identity_manager, deps, weak) = {
            let mut guard = self.inner.borrow_mut();
            debug_assert!(guard.payload_helper.is_some());
            debug_assert!(guard.request.is_none());
            guard.callback = Some(callback);
            let Some(helper) = guard.payload_helper.as_ref() else {
                return;
            };
            (
                Rc::clone(&helper.identity_manager),
                guard.deps.clone(),
                Rc::downgrade(&self.inner),
            )
        };

        if Self::has_account_for_request(Some(&*identity_manager)) {
            let token_weak = weak.clone();
            let timed = time_callback(
                &deps,
                OBTAIN_ACCESS_TOKEN_TIME,
                move |(error, info): (GoogleServiceAuthError, AccessTokenInfo)| {
                    if let Some(inner) = token_weak.upgrade() {
                        on_access_token_request_completed(&inner, error, info);
                    }
                },
            );
            let token_callback: TokenCallback = Box::new(move |error, info| timed((error, info)));
            let fetcher = request_access_token(&*identity_manager, token_callback);
            let old = {
                let mut guard = self.inner.borrow_mut();
                match guard.payload_helper.as_mut() {
                    Some(helper) => helper.token_fetcher.replace(fetcher),
                    None => None,
                }
            };
            drop(old);
        } else {
            on_got_access_token(&self.inner, None);
        }

        let payload_weak = weak;
        prepare_single_leak_request_data(
            &deps.queue,
            &*deps.primitives,
            &*deps.library,
            initiator,
            &credentials.username_value,
            &credentials.password_value,
            move |data| {
                if let Some(inner) = payload_weak.upgrade() {
                    on_request_data_ready(&inner, data);
                }
            },
        );
    }

    /// `LeakDetectionCheck::CanStartLeakCheck`, without a logger.
    fn can_start_leak_check(prefs: &PrefService, form_url: &GURL) -> bool {
        can_start_leak_check(prefs, form_url, None)
    }
}

/// `LeakDetectionCheckImpl::OnAccessTokenRequestCompleted`.
fn on_access_token_request_completed<I, R>(
    inner: &Rc<RefCell<Inner<I, R>>>,
    error: GoogleServiceAuthError,
    access_token_info: AccessTokenInfo,
) where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    if error.state() != State::None {
        run_callback(inner, Err(LeakDetectionError::TokenRequestFailure));
        return;
    }
    on_got_access_token(inner, Some(access_token_info.token));
}

/// `LeakDetectionCheckImpl::OnRequestDataReady`.
fn on_request_data_ready<I, R>(inner: &Rc<RefCell<Inner<I, R>>>, data: LookupSingleLeakData)
where
    I: LeakDetectionIdentityManager + 'static,
    R: LeakDetectionRequestInterface<Payload = LookupSingleLeakPayload> + 'static,
{
    if data.encryption_key.is_empty() {
        run_callback(inner, Err(LeakDetectionError::HashingFailure));
        return;
    }
    on_got_payload(inner, data);
}

#[cfg(test)]
mod tests;
