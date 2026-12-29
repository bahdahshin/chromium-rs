// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/internal/identity_manager/account_fetcher_service.{h,cc}`.
//!
//! The service keeps the account information of the tracker up to date. It
//! starts the user info and capabilities fetches of the accounts that have a
//! refresh token, refreshes them every 24 hours (across restarts), and
//! downloads the account images.
//!
//! The network is not part of this crate. The fetches of user info and of
//! capabilities are made through [`AccountFetcherFactory`], and the image
//! downloads through [`ImageFetcher`]. The C++ `AccountInfoFetcherGaia`,
//! `AccountCapabilitiesFetcher` and `ImageFetcherImpl` are not ported here.
//!
//! Differences from the C++:
//!
//! - `Initialize` is part of [`AccountFetcherService::new`], which takes the
//!   dependencies at once. The C++ registers the service as an observer of the
//!   token service. Here the token service calls
//!   [`AccountFetcherService::on_refresh_token_available`],
//!   [`AccountFetcherService::on_refresh_token_revoked`] and
//!   [`AccountFetcherService::on_refresh_tokens_loaded`] itself.
//! - The image fetcher is created on the first image download, as in C++. The
//!   download is not cancelled when its request is replaced or destroyed. Its
//!   callback then does nothing, which is what the C++ `WeakPtr` does.
//! - Network fetches do not check an access token first. A fetch that is started
//!   is pending until its request completes or is dropped.
//! - The `TimeTicks::Now()` of the C++ is read from the task queue, and the
//!   wall clock of the persistent timer is the task queue's clock.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::Value;
use components_metrics_s2::persistent_repeating_timer::PersistentRepeatingTimer;
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s3::signin_switches::FETCH_ACCOUNT_CAPABILITIES_ON_RESTART;
use components_signin_s4::avatar_icon_util::{
    get_avatar_image_url_with_options, AvatarCropType, ACCOUNT_INFO_IMAGE_SIZE,
};
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use ui_gfx_s1::image::Image;
use url_parse_s1::{gurl, Url};

use crate::account_capabilities::AccountCapabilities;
use crate::account_tracker_service::{AccountTrackerService, TrackedAccountInfo};

/// Registers the last update pref on a registry, as the C++ `RegisterTimePref`
/// with the default `base::Time()`. The fixtures of the tests use it too.
pub(crate) fn register_prefs_on(registry: &PrefRegistry) {
    registry.register_preference(
        AccountFetcherService::LAST_UPDATE_PREF,
        Value::String(Time::default().since_origin().in_micros().to_string()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Time,
    );
}

/// `kImageFetcherUmaClient`.
pub const IMAGE_FETCHER_UMA_CLIENT: &str = "AccountFetcherService";

/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;

/// `kRefreshFromTokenServiceDelay`: the user info of every account is refreshed
/// once a day.
fn refresh_from_token_service_delay() -> TimeDelta {
    TimeDelta::from_hours(24)
}

/// `AccountFetcherService::FetchPriority` of `AccountCapabilitiesFetcher`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchPriority {
    /// A user-visible operation, which should complete as quickly as possible.
    Foreground,
    /// The capabilities are already known, so the fetch can wait.
    Background,
}

/// The client that the service uses from `SigninClient`.
pub trait AccountFetcherClient {
    /// `SigninClient::DoFinalInit`.
    fn do_final_init(&self);
    /// `SigninClient::GetPrefs`. The timer keeps its last run time here.
    fn get_prefs(&self) -> Rc<PrefService>;
}

/// The calls that the service makes on `ProfileOAuth2TokenService`.
pub trait AccountFetcherTokenService {
    /// `ProfileOAuth2TokenService::GetAccounts`.
    fn get_accounts(&self) -> Vec<CoreAccountId>;
    /// `ProfileOAuth2TokenService::RefreshTokenIsAvailable`.
    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool;
    /// `ProfileOAuth2TokenService::AreAllCredentialsLoaded`.
    fn are_all_credentials_loaded(&self) -> bool;
}

/// `AccountInfoFetcher`: fetches the user info of one account. Fetching starts
/// with [`AccountInfoFetcher::start`]. Dropping the fetcher cancels it.
pub trait AccountInfoFetcher {
    /// `AccountInfoFetcher::Start`.
    fn start(&self);
}

/// `AccountCapabilitiesFetcher`: fetches the capabilities of one account.
/// Dropping the fetcher cancels it.
pub trait AccountCapabilitiesFetcher {
    /// `AccountCapabilitiesFetcher::Start`.
    fn start(&self);
}

/// `AccountCapabilitiesFetcher::OnSomeCapabilitiesFetchedCallback`.
pub type OnSomeCapabilitiesFetched = Rc<dyn Fn(&CoreAccountId, &AccountCapabilities)>;

/// `AccountCapabilitiesFetcher::OnAllFetchesCompleteCallback`.
pub type OnAllFetchesComplete = Box<dyn FnOnce(&CoreAccountId)>;

/// `AccountFetcherFactory`: creates the fetchers of an account.
pub trait AccountFetcherFactory {
    /// `AccountFetcherFactory::CreateAccountInfoFetcher`. The callback receives
    /// the user info, or `None` when the fetch fails.
    fn create_account_info_fetcher(
        &self,
        account_id: &CoreAccountId,
        callback: Box<dyn FnOnce(Option<TrackedAccountInfo>)>,
    ) -> Rc<dyn AccountInfoFetcher>;

    /// `AccountFetcherFactory::CreateAccountCapabilitiesFetcher`.
    fn create_account_capabilities_fetcher(
        &self,
        account_info: &CoreAccountInfo,
        fetch_priority: FetchPriority,
        on_some_capabilities_fetched: OnSomeCapabilitiesFetched,
        on_all_fetches_complete: OnAllFetchesComplete,
    ) -> Rc<dyn AccountCapabilitiesFetcher>;

    /// `AccountFetcherFactory::PrepareForFetchingAccountCapabilities`. A hint
    /// only: does nothing by default.
    fn prepare_for_fetching_account_capabilities(&self) {}
}

/// `ImageFetcherImpl`: downloads and decodes an account image.
pub trait ImageFetcher {
    /// `ImageFetcher::FetchImage`. The callback receives the decoded image,
    /// which is empty when the download fails, and the HTTP response code.
    fn fetch_image(&self, url: &str, uma_client: &str, callback: Box<dyn FnOnce(Image, i32)>);
}

/// The dependencies of [`AccountFetcherService`], given to
/// [`AccountFetcherService::new`]. These are the arguments of `Initialize`.
pub struct AccountFetcherDependencies {
    /// `SigninClient`.
    pub client: Rc<dyn AccountFetcherClient>,
    /// `ProfileOAuth2TokenService`.
    pub token_service: Rc<dyn AccountFetcherTokenService>,
    /// The tracker that the service updates. Not owned by C++; shared here.
    pub tracker: Rc<AccountTrackerService>,
    /// Creates the image fetcher on the first download. The C++ takes the
    /// image decoder for this, and creates the fetcher lazily.
    pub image_fetcher: Box<dyn FnOnce() -> Rc<dyn ImageFetcher>>,
    /// `AccountFetcherFactory`.
    pub account_fetcher_factory: Box<dyn AccountFetcherFactory>,
    /// Runs the persistent timer, and gives the time for the histograms.
    pub task_queue: TaskQueue,
    /// The histograms that the service records.
    pub histograms: Histograms,
    /// Read for `FetchAccountCapabilitiesOnRestart`.
    pub features: FeatureList,
}

/// A download of an account image, as the C++ `AccountImageRequest`. It is
/// superseded when the picture URL changes, and its callback is ignored once
/// the request is dropped.
struct AccountImageRequest {
    url_with_size: String,
    /// The fetch's callback holds a `Weak` to this. The request drops it, so a
    /// late callback does nothing.
    _alive: Rc<()>,
}

/// The per-account state of the service, as the C++ `AccountFetchState`.
#[derive(Default)]
struct AccountFetchState {
    user_info_request: Option<Rc<dyn AccountInfoFetcher>>,
    capabilities_request: Option<Rc<dyn AccountCapabilitiesFetcher>>,
    image_request: Option<AccountImageRequest>,
    /// Set while a user info fetch runs. Empty (`None`) when it does not.
    user_info_fetch_start_time: Option<TimeTicks>,
}

/// The mutable state of the service.
struct State {
    network_fetches_enabled: bool,
    network_initialized: bool,
    refresh_tokens_loaded: bool,
    enable_account_removal_for_test: bool,
    persistent_repeating_timer: Option<Rc<PersistentRepeatingTimer>>,
    account_fetches: BTreeMap<CoreAccountId, AccountFetchState>,
    /// Taken when the image fetcher is created.
    image_fetcher_factory: Option<Box<dyn FnOnce() -> Rc<dyn ImageFetcher>>>,
    image_fetcher: Option<Rc<dyn ImageFetcher>>,
}

/// `AccountFetcherService`: fetches the user info, the capabilities and the
/// images of the accounts, and updates the [`AccountTrackerService`].
pub struct AccountFetcherService {
    weak_self: Weak<Self>,
    client: Rc<dyn AccountFetcherClient>,
    token_service: Rc<dyn AccountFetcherTokenService>,
    tracker: Rc<AccountTrackerService>,
    account_fetcher_factory: Box<dyn AccountFetcherFactory>,
    task_queue: TaskQueue,
    histograms: Histograms,
    features: FeatureList,
    state: RefCell<State>,
}

impl AccountFetcherService {
    /// `kLastUpdatePref`: the time at which the account information was last
    /// refreshed. It was in the `AccountTrackerService` before.
    pub const LAST_UPDATE_PREF: &'static str = "account_tracker_service_last_update";

    /// `AccountFetcherService::AccountFetcherService` and `Initialize`. If the
    /// token service has already loaded its credentials, the refresh starts
    /// here, as in C++.
    pub fn new(deps: AccountFetcherDependencies) -> Rc<Self> {
        let credentials_loaded = deps.token_service.are_all_credentials_loaded();
        let service = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            client: deps.client,
            token_service: deps.token_service,
            tracker: deps.tracker,
            account_fetcher_factory: deps.account_fetcher_factory,
            task_queue: deps.task_queue,
            histograms: deps.histograms,
            features: deps.features,
            state: RefCell::new(State {
                network_fetches_enabled: false,
                network_initialized: false,
                refresh_tokens_loaded: false,
                enable_account_removal_for_test: false,
                persistent_repeating_timer: None,
                account_fetches: BTreeMap::new(),
                image_fetcher_factory: Some(deps.image_fetcher),
                image_fetcher: None,
            }),
        });
        if credentials_loaded {
            service.on_refresh_tokens_loaded();
        }
        service
    }

    /// `AccountFetcherService::RegisterPrefs`.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        register_prefs_on(registry.registry());
    }

    /// `AccountFetcherService::account_tracker_service`.
    pub fn account_tracker_service(&self) -> Rc<AccountTrackerService> {
        self.tracker.clone()
    }

    /// `AccountFetcherService::IsAllUserInfoFetched`. False while a user info
    /// fetch is pending.
    pub fn is_all_user_info_fetched(&self) -> bool {
        self.state
            .borrow()
            .account_fetches
            .values()
            .all(|fetch| fetch.user_info_request.is_none())
    }

    /// `AccountFetcherService::AreAllAccountCapabilitiesFetched`. False while a
    /// capabilities fetch is pending.
    pub fn are_all_account_capabilities_fetched(&self) -> bool {
        self.state
            .borrow()
            .account_fetches
            .values()
            .all(|fetch| fetch.capabilities_request.is_none())
    }

    /// `AccountFetcherService::OnNetworkInitialized`. Network fetches are not
    /// enabled until the network is initialized (crbug.com/441399).
    pub fn on_network_initialized(&self) {
        {
            let mut state = self.state.borrow_mut();
            debug_assert!(!state.network_initialized);
            debug_assert!(!state.network_fetches_enabled);
            state.network_initialized = true;
        }
        self.maybe_enable_network_fetches();
    }

    /// `AccountFetcherService::EnableNetworkFetchesForTest`. Only for tests that
    /// also control the URL loader factory of the client.
    pub fn enable_network_fetches_for_test(&self) {
        let (network_initialized, refresh_tokens_loaded) = {
            let state = self.state.borrow();
            (state.network_initialized, state.refresh_tokens_loaded)
        };
        if !network_initialized {
            self.on_network_initialized();
        }
        if !refresh_tokens_loaded {
            self.on_refresh_tokens_loaded();
        }
    }

    /// `AccountFetcherService::EnableAccountRemovalForTest`.
    pub fn enable_account_removal_for_test(&self) {
        self.state.borrow_mut().enable_account_removal_for_test = true;
    }

    /// `AccountFetcherService::GetAccountFetcherFactoryForTest`.
    pub fn account_fetcher_factory_for_test(&self) -> &dyn AccountFetcherFactory {
        self.account_fetcher_factory.as_ref()
    }

    /// `AccountFetcherService::PrepareForFetchingAccountCapabilities`.
    pub fn prepare_for_fetching_account_capabilities(&self) {
        self.account_fetcher_factory
            .prepare_for_fetching_account_capabilities();
    }

    /// `AccountFetcherService::ForceRefreshUserInfo`. Refetches the user info of
    /// a tracked account, even if the cached info is valid. Does nothing before
    /// the network fetches are enabled, or for an account that is not tracked.
    pub fn force_refresh_user_info(&self, account_id: &CoreAccountId) {
        if !self.state.borrow().network_fetches_enabled || account_id.empty() {
            return;
        }
        if !self.token_service.refresh_token_is_available(account_id)
            || !self.tracker.is_tracking_account(account_id)
        {
            return;
        }
        self.start_fetching_user_info(account_id);
    }

    /// `AccountFetcherService::DestroyFetchers`. Cancels the fetches of
    /// `account_id`, and drops its image download.
    pub fn destroy_fetchers(&self, account_id: &CoreAccountId) {
        let removed = self.state.borrow_mut().account_fetches.remove(account_id);
        drop(removed);
    }

    /// `AccountFetcherService::OnRefreshTokenAvailable`.
    pub fn on_refresh_token_available(&self, account_id: &CoreAccountId) {
        // The client does its final init once a refresh token is present.
        self.client.do_final_init();
        if !self.state.borrow().network_fetches_enabled {
            return;
        }
        self.refresh_account_info(account_id, true);
    }

    /// `AccountFetcherService::OnRefreshTokenRevoked`.
    pub fn on_refresh_token_revoked(&self, account_id: &CoreAccountId) {
        // Network fetches are not enabled: only the test flag removes the account.
        if !self.state.borrow().network_fetches_enabled {
            if self.state.borrow().enable_account_removal_for_test {
                self.tracker.stop_tracking_account(account_id);
            }
            return;
        }
        self.destroy_fetchers(account_id);
        self.tracker.stop_tracking_account(account_id);
    }

    /// `AccountFetcherService::OnRefreshTokensLoaded`.
    pub fn on_refresh_tokens_loaded(&self) {
        self.state.borrow_mut().refresh_tokens_loaded = true;
        self.maybe_enable_network_fetches();
    }

    /// Refreshes the account info of every account with a refresh token.
    fn refresh_all_account_info(&self, only_fetch_if_invalid: bool) {
        for account in self.token_service.get_accounts() {
            self.refresh_account_info(&account, only_fetch_if_invalid);
        }
    }

    /// `AccountFetcherService::RefreshAllAccountCapabilities`. Unconditionally
    /// fetches the capabilities of every account with a refresh token.
    fn refresh_all_account_capabilities(&self) {
        for account in self.token_service.get_accounts() {
            // No-op if a capabilities fetch is already in progress.
            let info = self.tracker.get_account_info(&account);
            self.start_fetching_account_capabilities(info.get_core_account_info());
        }
    }

    /// `AccountFetcherService::MaybeEnableNetworkFetches`.
    fn maybe_enable_network_fetches(&self) {
        let (ready, newly_enabled) = {
            let mut state = self.state.borrow_mut();
            if !state.network_initialized || !state.refresh_tokens_loaded {
                (false, false)
            } else if state.network_fetches_enabled {
                (true, false)
            } else {
                state.network_fetches_enabled = true;
                (true, true)
            }
        };
        if !ready {
            return;
        }

        if newly_enabled {
            // Schedule a fetch 24 hours after the last one, which may be long
            // ago: the timer runs at once in that case.
            let weak = self.weak_self.clone();
            let task: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(service) = weak.upgrade() {
                    service.refresh_all_account_info(false);
                }
            });
            let timer = PersistentRepeatingTimer::new(
                self.client.get_prefs(),
                Self::LAST_UPDATE_PREF,
                refresh_from_token_service_delay(),
                task,
                self.task_queue.clone(),
                None,
            );
            {
                let mut state = self.state.borrow_mut();
                assert!(state.persistent_repeating_timer.is_none());
                state.persistent_repeating_timer = Some(timer.clone());
            }
            // The task may run here, so no borrow is held.
            timer.start();
        }

        self.refresh_all_account_info(true);

        // With FetchAccountCapabilitiesOnRestart the capabilities are fetched
        // unconditionally. The user info is not, to spare the endpoint.
        if self
            .features
            .is_enabled(&FETCH_ACCOUNT_CAPABILITIES_ON_RESTART)
        {
            self.refresh_all_account_capabilities();
        }
    }

    /// `AccountFetcherService::StartFetchingUserInfo`. Starts a user info fetch,
    /// unless one is already pending.
    fn start_fetching_user_info(&self, account_id: &CoreAccountId) {
        debug_assert!(self.state.borrow().network_fetches_enabled);
        let pending = self
            .state
            .borrow()
            .account_fetches
            .get(account_id)
            .is_some_and(|fetch| fetch.user_info_request.is_some());
        if pending {
            return;
        }

        let weak = self.weak_self.clone();
        let completed_id = account_id.clone();
        let callback = Box::new(move |fetched: Option<TrackedAccountInfo>| {
            if let Some(service) = weak.upgrade() {
                service.on_user_info_fetch_completed(&completed_id, fetched);
            }
        });
        let request = self
            .account_fetcher_factory
            .create_account_info_fetcher(account_id, callback);
        {
            let mut state = self.state.borrow_mut();
            let fetch = state.account_fetches.entry(account_id.clone()).or_default();
            fetch.user_info_fetch_start_time = Some(self.task_queue.now_ticks());
            fetch.user_info_request = Some(request.clone());
        }
        request.start();
    }

    /// `AccountFetcherService::StartFetchingAccountCapabilities`. Starts a
    /// capabilities fetch, unless one is already pending.
    fn start_fetching_account_capabilities(&self, account_info: &CoreAccountInfo) {
        debug_assert!(self.state.borrow().network_fetches_enabled);
        let account_id = account_info.account_id.clone();
        let pending = self
            .state
            .borrow()
            .account_fetches
            .get(&account_id)
            .is_some_and(|fetch| fetch.capabilities_request.is_some());
        if pending {
            return;
        }

        let tracked = self.tracker.get_account_info(&account_id);
        let priority = if tracked
            .get_account_capabilities()
            .are_any_capabilities_known()
        {
            FetchPriority::Background
        } else {
            FetchPriority::Foreground
        };

        let weak_some = self.weak_self.clone();
        let on_some: OnSomeCapabilitiesFetched = Rc::new(move |id, capabilities| {
            if let Some(service) = weak_some.upgrade() {
                service.on_some_account_capabilities_fetched(id, capabilities);
            }
        });
        let weak_all = self.weak_self.clone();
        let on_all: OnAllFetchesComplete = Box::new(move |id| {
            if let Some(service) = weak_all.upgrade() {
                service.on_account_capabilities_fetch_complete(id);
            }
        });
        let request = self
            .account_fetcher_factory
            .create_account_capabilities_fetcher(account_info, priority, on_some, on_all);
        self.state
            .borrow_mut()
            .account_fetches
            .entry(account_id)
            .or_default()
            .capabilities_request = Some(request.clone());
        request.start();
    }

    /// `AccountFetcherService::RefreshAccountInfo`. Starts tracking the account,
    /// then fetches what is missing. With `only_fetch_if_invalid` false, the
    /// user info is fetched even when it is valid.
    fn refresh_account_info(&self, account_id: &CoreAccountId, only_fetch_if_invalid: bool) {
        debug_assert!(self.state.borrow().network_fetches_enabled);
        // The C++ comment at crbug.com/40283608 asks why the tracker starts
        // tracking here. The call is kept as it is.
        self.histograms.record(
            "Signin.AccountTracker.RefreshAccountInfo.IsAlreadyTrackingAccount",
            i64::from(self.tracker.is_tracking_account(account_id)),
        );
        self.tracker.start_tracking_account(account_id);

        let info = self.tracker.get_account_info(account_id);

        if !only_fetch_if_invalid || !info.get_account_capabilities().are_all_capabilities_known() {
            self.start_fetching_account_capabilities(info.get_core_account_info());
        }

        // `only_fetch_if_invalid` is false when the service is due for a timed
        // update.
        if !only_fetch_if_invalid || !info.is_valid() {
            // Fetching the user info also fetches the account image.
            self.start_fetching_user_info(account_id);
            return;
        }

        // The user info is valid. The image is fetched if it is missing, and not
        // again if it was downloaded already.
        self.fetch_account_image(account_id);
    }

    /// `AccountFetcherService::OnUserInfoFetchCompleted`.
    fn on_user_info_fetch_completed(
        &self,
        account_id: &CoreAccountId,
        fetched_account_info: Option<TrackedAccountInfo>,
    ) {
        self.histograms.record(
            "Signin.AccountFetcher.AccountInfoFetchSuccess",
            i64::from(fetched_account_info.is_some()),
        );
        let Some(info) = fetched_account_info else {
            // The C++ logs a warning here.
            let old_request = {
                let mut state = self.state.borrow_mut();
                state.account_fetches.get_mut(account_id).and_then(|fetch| {
                    fetch.user_info_fetch_start_time = None;
                    fetch.user_info_request.take()
                })
            };
            drop(old_request);
            return;
        };

        self.tracker
            .set_account_info_from_user_info(account_id, &info);

        let (start_time, old_request) = {
            let mut state = self.state.borrow_mut();
            match state.account_fetches.get_mut(account_id) {
                Some(fetch) => (
                    fetch.user_info_fetch_start_time.take(),
                    fetch.user_info_request.take(),
                ),
                None => (None, None),
            }
        };
        if let Some(start_time) = start_time {
            let elapsed = self.task_queue.now_ticks().since_origin() - start_time.since_origin();
            self.histograms.record(
                "Signin.AccountFetcher.AccountUserInfoFetchTime",
                elapsed.in_millis(),
            );
        }
        drop(old_request);
        // Fetching the user info also fetches the account image.
        self.fetch_account_image(account_id);
    }

    /// `AccountFetcherService::GetOrCreateImageFetcher`. The image fetcher is
    /// created on first use, because the URL loader may not be ready when the
    /// service is created. `None` only if the factory is already taken, which
    /// does not happen.
    fn get_or_create_image_fetcher(&self) -> Option<Rc<dyn ImageFetcher>> {
        let factory = {
            let mut state = self.state.borrow_mut();
            if let Some(fetcher) = &state.image_fetcher {
                return Some(fetcher.clone());
            }
            state.image_fetcher_factory.take()
        };
        let fetcher = factory?();
        self.state.borrow_mut().image_fetcher = Some(fetcher.clone());
        Some(fetcher)
    }

    /// `AccountFetcherService::FetchAccountImage`. Downloads the avatar of the
    /// account at the size of the tracker, unless it was downloaded already or
    /// the same download is pending.
    fn fetch_account_image(&self, account_id: &CoreAccountId) {
        let account_info = self.tracker.get_account_info(account_id);
        let Some(avatar_url) = account_info.get_avatar_url().map(str::to_owned) else {
            return;
        };

        let picture_url = gurl(&avatar_url);
        if !picture_url.is_valid() {
            return;
        }
        let image_url_with_size = get_avatar_image_url_with_options(
            &Url::default(),
            &picture_url,
            ACCOUNT_INFO_IMAGE_SIZE,
            true,
            AvatarCropType::Default,
        );
        let image_url_with_size = String::from_utf8_lossy(image_url_with_size.spec()).into_owned();

        if account_info.get_last_downloaded_avatar_url_with_size()
            == Some(image_url_with_size.as_str())
        {
            return;
        }
        let pending = self
            .state
            .borrow()
            .account_fetches
            .get(account_id)
            .and_then(|fetch| fetch.image_request.as_ref())
            .is_some_and(|request| request.url_with_size == image_url_with_size);
        if pending {
            return;
        }

        let alive = Rc::new(());
        let alive_weak = Rc::downgrade(&alive);
        let weak_self = self.weak_self.clone();
        let completed_id = account_id.clone();
        let completed_url = image_url_with_size.clone();
        let callback = Box::new(move |image: Image, http_response_code: i32| {
            // The request was superseded or dropped: do nothing, as the C++
            // WeakPtr does.
            if alive_weak.upgrade().is_none() {
                return;
            }
            if let Some(service) = weak_self.upgrade() {
                service.on_image_fetched(&completed_id, &completed_url, image, http_response_code);
            }
        });

        // A superseded request is dropped here, and its callback stops.
        let superseded = {
            let mut state = self.state.borrow_mut();
            state
                .account_fetches
                .entry(account_id.clone())
                .or_default()
                .image_request
                .replace(AccountImageRequest {
                    url_with_size: image_url_with_size.clone(),
                    _alive: alive,
                })
        };
        drop(superseded);

        if let Some(image_fetcher) = self.get_or_create_image_fetcher() {
            image_fetcher.fetch_image(&image_url_with_size, IMAGE_FETCHER_UMA_CLIENT, callback);
        }
    }

    /// `AccountFetcherService::OnSomeAccountCapabilitiesFetched`.
    fn on_some_account_capabilities_fetched(
        &self,
        account_id: &CoreAccountId,
        account_capabilities: &AccountCapabilities,
    ) {
        self.tracker
            .set_account_capabilities(account_id, account_capabilities);
    }

    /// `AccountFetcherService::OnAccountCapabilitiesFetchComplete`.
    fn on_account_capabilities_fetch_complete(&self, account_id: &CoreAccountId) {
        let old_request = {
            let mut state = self.state.borrow_mut();
            state
                .account_fetches
                .get_mut(account_id)
                .and_then(|fetch| fetch.capabilities_request.take())
        };
        drop(old_request);
    }

    /// `AccountFetcherService::OnImageFetched`.
    fn on_image_fetched(
        &self,
        account_id: &CoreAccountId,
        image_url_with_size: &str,
        image: Image,
        http_response_code: i32,
    ) {
        let old_request = {
            let mut state = self.state.borrow_mut();
            state
                .account_fetches
                .get_mut(account_id)
                .and_then(|fetch| fetch.image_request.take())
        };
        drop(old_request);

        if http_response_code != HTTP_OK {
            debug_assert!(image.is_empty());
            return;
        }
        self.tracker
            .set_account_image(account_id, image_url_with_size, &image);
    }
}
