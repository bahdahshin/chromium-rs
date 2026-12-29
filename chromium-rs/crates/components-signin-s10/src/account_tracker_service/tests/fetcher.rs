// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `account_tracker_service_unittest.cc` that run the
//! tracker together with the real [`AccountFetcherService`].
//!
//! The C++ fixture makes its Gaia requests with `FakeAccountFetcherFactory`, a
//! `TestURLLoaderFactory` and `FakeProfileOAuth2TokenService`. Here the requests
//! of the user info, the capabilities and the images are fakes that the test
//! answers. A fetch completes when the test responds to it, with the data of
//! the C++ response. The access token step of the user info requests is not
//! modelled: a request is pending from the moment it is started.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};
use components_signin_s1::account_capabilities_constants::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME;
use components_signin_s1::tribool::Tribool;
use components_signin_s3::signin_switches::FETCH_ACCOUNT_CAPABILITIES_ON_RESTART;
use components_signin_s5::account_info::CoreAccountInfo;
use components_url_formatter_s2::account_capabilities::supported_account_capability_names;

use super::*;
use crate::account_fetcher_service::{
    AccountCapabilitiesFetcher, AccountFetcherClient, AccountFetcherDependencies,
    AccountFetcherFactory, AccountFetcherService, AccountFetcherTokenService, AccountInfoFetcher,
    FetchPriority, ImageFetcher, OnAllFetchesComplete, OnSomeCapabilitiesFetched,
};
use crate::account_info_util::account_info_from_user_info;

const ALPHA: &str = "alpha";
const BETA: &str = "beta";
const INCOMPLETE: &str = "incomplete";

/// `AccountKeyToAccountCapability`: true for alpha, false for the other keys.
fn account_key_to_account_capability(key: &str) -> bool {
    key == ALPHA
}

/// The Gaia user info of `key`, as the parsed `kTokenInfoResponseFormat`.
fn token_info_dict(key: &str, picture_url: &str) -> Dict {
    let fields = [
        ("id", key_gaia_id(key).as_str().to_owned()),
        ("email", key_email(key)),
        ("hd", String::new()),
        ("name", key_full_name(key)),
        ("given_name", key_given_name(key)),
        ("locale", key_locale(key)),
        ("picture", picture_url.to_owned()),
    ];
    let mut dict = Dict::new();
    for (name, value) in fields {
        dict.insert(name.to_owned(), Value::String(value));
    }
    dict
}

/// The user info of `key` of `kTokenInfoIncompleteResponseFormat`: no name,
/// locale or picture.
fn incomplete_token_info_dict(key: &str) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "id".to_owned(),
        Value::String(key_gaia_id(key).as_str().to_owned()),
    );
    dict.insert("email".to_owned(), Value::String(key_email(key)));
    dict.insert("hd".to_owned(), Value::String(String::new()));
    dict
}

/// The image that `FakeImageDecoder` returns for any data: a 2 by 3 image.
fn decoded_image() -> Image {
    let bitmap = Bitmap::new(ImageInfo::n32_premul(2, 3)).expect("bitmap");
    Image::create_from_1x_bitmap(bitmap).expect("image")
}

/// `AccountCapabilitiesTestMutator::SetAllSupportedCapabilities`.
fn all_capabilities(value: bool) -> AccountCapabilities {
    let map: BTreeMap<String, bool> = supported_account_capability_names()
        .into_iter()
        .map(|name| (name.to_owned(), value))
        .collect();
    AccountCapabilities::from(map)
}

/// `CheckAccountDetails`.
fn check_account_details(key: &str, info: &TrackedAccountInfo) {
    assert_eq!(info.get_account_id(), &key_account_id(key));
    assert_eq!(info.get_gaia_id(), &key_gaia_id(key));
    assert_eq!(info.get_email(), key_email(key));
    assert_eq!(info.get_hosted_domain(), Some(""));
    assert_eq!(info.get_full_name(), Some(key_full_name(key).as_str()));
    assert_eq!(info.get_given_name(), Some(key_given_name(key).as_str()));
    assert_eq!(info.get_locale(), Some(key_locale(key).as_str()));
}

/// `CheckAccountCapabilities`.
fn check_account_capabilities(key: &str, info: &TrackedAccountInfo) {
    assert_eq!(
        info.get_account_capabilities(),
        &all_capabilities(account_key_to_account_capability(key))
    );
}

fn updated_event(key: &str) -> TrackingEvent {
    updated(&key_account_id(key), &key_gaia_id(key), &key_email(key))
}

/// A user info request of the fake factory, waiting for its response.
struct FakeUserInfoFetch {
    serial: u64,
    callback: Box<dyn FnOnce(Option<TrackedAccountInfo>)>,
}

/// A capabilities request of the fake factory, waiting for its responses.
struct FakeCapabilitiesFetch {
    serial: u64,
    on_some: OnSomeCapabilitiesFetched,
    on_all: Option<OnAllFetchesComplete>,
}

/// An image download that is pending.
struct FakeImageFetch {
    url: String,
    callback: Box<dyn FnOnce(Image, i32)>,
}

/// The requests that are pending on the fake network.
#[derive(Default)]
struct FakeNetwork {
    serials: u64,
    user_info: BTreeMap<CoreAccountId, FakeUserInfoFetch>,
    capabilities: BTreeMap<CoreAccountId, FakeCapabilitiesFetch>,
    /// In the order of the requests, as `TestURLLoaderFactory` keeps them.
    images: Vec<FakeImageFetch>,
}

impl FakeNetwork {
    fn take_serial(&mut self) -> u64 {
        self.serials += 1;
        self.serials
    }
}

type Network = Rc<RefCell<FakeNetwork>>;

/// The user info request of the fake factory. Dropping it cancels the request.
struct FakeUserInfoRequest {
    network: Network,
    account_id: CoreAccountId,
    serial: u64,
}

impl AccountInfoFetcher for FakeUserInfoRequest {
    fn start(&self) {
        // The request is pending from its creation.
    }
}

impl Drop for FakeUserInfoRequest {
    fn drop(&mut self) {
        let removed = {
            let mut network = self.network.borrow_mut();
            let ours = network
                .user_info
                .get(&self.account_id)
                .is_some_and(|fetch| fetch.serial == self.serial);
            if ours {
                network.user_info.remove(&self.account_id)
            } else {
                None
            }
        };
        drop(removed);
    }
}

/// The capabilities request of the fake factory. Dropping it cancels the
/// request, as the C++ `OnFetcherDestroyed` does.
struct FakeCapabilitiesRequest {
    network: Network,
    account_id: CoreAccountId,
    serial: u64,
}

impl AccountCapabilitiesFetcher for FakeCapabilitiesRequest {
    fn start(&self) {
        // The request is pending from its creation.
    }
}

impl Drop for FakeCapabilitiesRequest {
    fn drop(&mut self) {
        let removed = {
            let mut network = self.network.borrow_mut();
            let ours = network
                .capabilities
                .get(&self.account_id)
                .is_some_and(|fetch| fetch.serial == self.serial);
            if ours {
                network.capabilities.remove(&self.account_id)
            } else {
                None
            }
        };
        drop(removed);
    }
}

/// The image fetcher of the fake network. A download is not cancelled when its
/// request is dropped, as in C++: only its callback is ignored.
struct FakeImageFetcher {
    network: Network,
}

impl ImageFetcher for FakeImageFetcher {
    fn fetch_image(&self, url: &str, _uma_client: &str, callback: Box<dyn FnOnce(Image, i32)>) {
        self.network.borrow_mut().images.push(FakeImageFetch {
            url: url.to_owned(),
            callback,
        });
    }
}

/// `FakeAccountFetcherFactory`.
struct FakeFactory {
    network: Network,
}

impl AccountFetcherFactory for FakeFactory {
    fn create_account_info_fetcher(
        &self,
        account_id: &CoreAccountId,
        callback: Box<dyn FnOnce(Option<TrackedAccountInfo>)>,
    ) -> Rc<dyn AccountInfoFetcher> {
        let serial = self.network.borrow_mut().take_serial();
        self.network
            .borrow_mut()
            .user_info
            .insert(account_id.clone(), FakeUserInfoFetch { serial, callback });
        Rc::new(FakeUserInfoRequest {
            network: self.network.clone(),
            account_id: account_id.clone(),
            serial,
        })
    }

    fn create_account_capabilities_fetcher(
        &self,
        account_info: &CoreAccountInfo,
        _fetch_priority: FetchPriority,
        on_some_capabilities_fetched: OnSomeCapabilitiesFetched,
        on_all_fetches_complete: OnAllFetchesComplete,
    ) -> Rc<dyn AccountCapabilitiesFetcher> {
        let serial = self.network.borrow_mut().take_serial();
        let account_id = account_info.account_id.clone();
        self.network.borrow_mut().capabilities.insert(
            account_id.clone(),
            FakeCapabilitiesFetch {
                serial,
                on_some: on_some_capabilities_fetched,
                on_all: Some(on_all_fetches_complete),
            },
        );
        Rc::new(FakeCapabilitiesRequest {
            network: self.network.clone(),
            account_id,
            serial,
        })
    }
}

/// The token service: the accounts with a refresh token, and whether the
/// credentials are loaded.
struct FakeTokenService {
    tokens: Rc<RefCell<BTreeSet<CoreAccountId>>>,
    loaded: Rc<Cell<bool>>,
}

impl AccountFetcherTokenService for FakeTokenService {
    fn get_accounts(&self) -> Vec<CoreAccountId> {
        self.tokens.borrow().iter().cloned().collect()
    }

    fn refresh_token_is_available(&self, account_id: &CoreAccountId) -> bool {
        self.tokens.borrow().contains(account_id)
    }

    fn are_all_credentials_loaded(&self) -> bool {
        self.loaded.get()
    }
}

/// The client: the preferences, and nothing to do for the final init.
struct FakeClient {
    prefs: Rc<PrefService>,
}

impl AccountFetcherClient for FakeClient {
    fn do_final_init(&self) {}

    fn get_prefs(&self) -> Rc<PrefService> {
        self.prefs.clone()
    }
}

/// The fixture of the C++ `AccountTrackerServiceTest` for the fetcher tests.
struct FetcherFixture {
    f: Fixture,
    network: Network,
    credentials_loaded: Rc<Cell<bool>>,
    fetcher: Option<Rc<AccountFetcherService>>,
}

impl FetcherFixture {
    /// `SetUp`: the tracker and the fetcher, with network fetches enabled, and
    /// the credentials loaded.
    fn new() -> Self {
        let mut this = Self {
            f: Fixture::new(false),
            network: Rc::new(RefCell::new(FakeNetwork::default())),
            credentials_loaded: Rc::new(Cell::new(false)),
            fetcher: None,
        };
        this.reset(true);
        // `LoadCredentials` of the fake token service.
        this.credentials_loaded.set(true);
        this.fetcher().on_refresh_tokens_loaded();
        this
    }

    /// `CreateAccountTracker` after `DeleteAccountTracker`. The fetcher and its
    /// fake network are new, as the C++ creates a new fake factory.
    fn reset(&mut self, network_enabled: bool) {
        self.fetcher = None;
        self.network = Rc::new(RefCell::new(FakeNetwork::default()));
        self.f.reset_tracker();
        let fetcher = AccountFetcherService::new(AccountFetcherDependencies {
            client: Rc::new(FakeClient {
                prefs: self.f.prefs.clone(),
            }),
            token_service: Rc::new(FakeTokenService {
                tokens: self.f.tokens.clone(),
                loaded: self.credentials_loaded.clone(),
            }),
            tracker: self.f.tracker(),
            image_fetcher: {
                let network = self.network.clone();
                Box::new(move || Rc::new(FakeImageFetcher { network }) as Rc<dyn ImageFetcher>)
            },
            account_fetcher_factory: Box::new(FakeFactory {
                network: self.network.clone(),
            }),
            task_queue: self.f.task_queue.clone(),
            histograms: self.f.histograms.clone(),
            features: self.f.features.clone(),
        });
        if network_enabled {
            fetcher.enable_network_fetches_for_test();
        }
        self.fetcher = Some(fetcher);
    }

    /// `ResetAccountTracker`.
    fn reset_tracker(&mut self) {
        self.reset(true);
    }

    /// `ResetAccountTrackerNetworkDisabled`.
    fn reset_tracker_network_disabled(&mut self) {
        self.reset(false);
    }

    fn fetcher(&self) -> Rc<AccountFetcherService> {
        self.fetcher.clone().expect("a fetcher")
    }

    fn tracker(&self) -> Rc<AccountTrackerService> {
        self.f.tracker()
    }

    fn prefs(&self) -> Rc<PrefService> {
        self.f.prefs.clone()
    }

    /// `SimulateTokenAvailable`: the token service issues a refresh token, and
    /// the fetcher is told.
    fn simulate_token_available(&self, key: &str) {
        let account_id = key_account_id(key);
        self.f.tokens.borrow_mut().insert(account_id.clone());
        self.fetcher().on_refresh_token_available(&account_id);
    }

    /// `SimulateTokenRevoked`.
    fn simulate_token_revoked(&self, key: &str) {
        let account_id = key_account_id(key);
        self.f.tokens.borrow_mut().remove(&account_id);
        self.fetcher().on_refresh_token_revoked(&account_id);
    }

    /// The fetch of the access token is not modelled. See the module comment.
    fn issue_access_token(&self, _key: &str) {}

    /// `NumPending` of the URL loader: the user info and image requests that are
    /// pending. The capabilities of the C++ fake do not use the loader.
    fn num_pending(&self) -> usize {
        let network = self.network.borrow();
        network.user_info.len() + network.images.len()
    }

    /// `ReturnFetchResults` for the user info of `key`: answers its request with
    /// `fetched`. The request must be pending.
    fn respond_user_info(&self, key: &str, fetched: Option<TrackedAccountInfo>) {
        let account_id = key_account_id(key);
        let fetch = self.network.borrow_mut().user_info.remove(&account_id);
        let Some(fetch) = fetch else {
            panic!("no pending user info fetch for {key}");
        };
        (fetch.callback)(fetched);
    }

    /// `ReturnAccountInfoFetchSuccess`.
    fn return_account_info_fetch_success(&self, key: &str) {
        self.return_account_info_with_picture(key, &key_picture_url(key));
    }

    /// `GenerateValidTokenInfoResponse` with `picture_url`.
    fn return_account_info_with_picture(&self, key: &str, picture_url: &str) {
        let info =
            account_info_from_user_info(&token_info_dict(key, picture_url), &self.f.features)
                .expect("user info with a Gaia ID and an email");
        self.respond_user_info(key, Some(info));
    }

    /// `ReturnAccountInfoFetchSuccessIncomplete`.
    fn return_account_info_fetch_success_incomplete(&self, key: &str) {
        let info = account_info_from_user_info(&incomplete_token_info_dict(key), &self.f.features)
            .expect("user info with a Gaia ID and an email");
        self.respond_user_info(key, Some(info));
    }

    /// `ReturnAccountInfoFetchFailure`.
    fn return_account_info_fetch_failure(&self, key: &str) {
        self.respond_user_info(key, None);
    }

    /// `ReturnFetchResults` for an image URL: every pending download of `url`
    /// is answered, the most recent first. The image is decoded when `with_body`
    /// is true, and empty otherwise.
    fn respond_image(&self, url: &str, with_body: bool, http_response_code: i32) {
        assert!(
            self.network
                .borrow()
                .images
                .iter()
                .any(|fetch| fetch.url == url),
            "no pending image download for {url}"
        );
        loop {
            let fetch = {
                let mut network = self.network.borrow_mut();
                let position = network.images.iter().rposition(|fetch| fetch.url == url);
                position.map(|index| network.images.remove(index))
            };
            let Some(fetch) = fetch else {
                break;
            };
            let image = if with_body {
                decoded_image()
            } else {
                Image::default()
            };
            (fetch.callback)(image, http_response_code);
        }
    }

    /// `ReturnAccountImageFetchSuccess`.
    fn return_account_image_fetch_success(&self, key: &str) {
        self.respond_image(&key_picture_url_with_size(key), true, 200);
    }

    /// `ReturnAccountImageFetchFailure`.
    fn return_account_image_fetch_failure(&self, key: &str) {
        self.respond_image(&key_picture_url_with_size(key), false, 400);
    }

    /// `ReturnAccountCapabilitiesFetchSuccess`.
    fn return_account_capabilities_fetch_success(&self, key: &str) {
        self.respond_capabilities(
            key,
            Some(all_capabilities(account_key_to_account_capability(key))),
        );
    }

    /// `ReturnAccountCapabilitiesFetchFailure`.
    fn return_account_capabilities_fetch_failure(&self, key: &str) {
        self.respond_capabilities(key, None);
    }

    /// `CompleteAccountCapabilitiesFetch`: the capabilities, if any, are handed
    /// over, and then the fetch completes unless the callback destroyed it.
    fn respond_capabilities(&self, key: &str, capabilities: Option<AccountCapabilities>) {
        let account_id = key_account_id(key);
        let (serial, on_some) = {
            let network = self.network.borrow();
            let fetch = network
                .capabilities
                .get(&account_id)
                .expect("a pending capabilities fetch");
            (fetch.serial, fetch.on_some.clone())
        };
        if let Some(capabilities) = capabilities {
            on_some(&account_id, &capabilities);
            if !self.capabilities_pending(&account_id, serial) {
                return;
            }
        }
        self.complete_capabilities(&account_id);
    }

    fn capabilities_pending(&self, account_id: &CoreAccountId, serial: u64) -> bool {
        self.network
            .borrow()
            .capabilities
            .get(account_id)
            .is_some_and(|fetch| fetch.serial == serial)
    }

    /// Runs the completion callback of the capabilities fetch of `account_id`.
    fn complete_capabilities(&self, account_id: &CoreAccountId) {
        let on_all = self
            .network
            .borrow_mut()
            .capabilities
            .get_mut(account_id)
            .and_then(|fetch| fetch.on_all.take());
        if let Some(on_all) = on_all {
            on_all(account_id);
        }
    }

    /// `UpdateAccountCapabilities`: a first phase of the fetch, without the
    /// completion.
    fn update_account_capabilities(&self, key: &str, capabilities: &AccountCapabilities) {
        let account_id = key_account_id(key);
        let on_some = self
            .network
            .borrow()
            .capabilities
            .get(&account_id)
            .map(|fetch| fetch.on_some.clone())
            .expect("a pending capabilities fetch");
        on_some(&account_id, capabilities);
    }

    /// `CompleteAccountCapabilitiesFetchWithoutCapabilities`.
    fn complete_account_capabilities_fetch_without_capabilities(&self, key: &str) {
        self.complete_capabilities(&key_account_id(key));
    }

    fn check_events(&self, expected: Vec<TrackingEvent>) {
        assert_eq!(self.f.take_events(), expected);
    }

    fn clear_events(&self) {
        self.f.take_events();
    }

    /// `signin_client()->GetPrefs()->SetTime(kLastUpdatePref, time)`.
    fn set_last_update_pref(&self, time: Time) {
        self.prefs()
            .set_time(AccountFetcherService::LAST_UPDATE_PREF, time);
    }

    /// `base::Time::Now() - hours`.
    fn now_minus_hours(&self, hours: i64) -> Time {
        self.f.task_queue.now() - TimeDelta::from_hours(hours)
    }
}

#[test]
fn token_available() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().is_all_user_info_fetched());
    assert!(!f.fetcher().are_all_account_capabilities_fetched());
    f.check_events(vec![]);
}

#[test]
fn token_available_revoked() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.simulate_token_revoked(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    f.check_events(vec![]);
}

#[test]
fn token_available_user_info_image_success() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![updated_event(ALPHA)]);

    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(info.get_avatar_image().is_none());
    assert!(info.get_last_downloaded_avatar_url_with_size().is_none());

    f.return_account_image_fetch_success(ALPHA);
    f.check_events(vec![updated_event(ALPHA)]);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(info.get_avatar_image().is_some());
    assert_eq!(
        info.get_last_downloaded_avatar_url_with_size(),
        Some(key_picture_url_with_size(ALPHA).as_str())
    );
    assert_eq!(
        f.f.histograms
            .total("Signin.AccountFetcher.AccountUserInfoFetchTime"),
        1
    );
    assert_eq!(
        f.f.histograms
            .samples("Signin.AccountFetcher.AccountInfoFetchSuccess"),
        vec![1]
    );
}

#[test]
fn force_refresh_user_info_fetches_fresh_info() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_image_fetch_success(ALPHA);
    f.return_account_capabilities_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    assert_eq!(f.num_pending(), 0);
    f.clear_events();

    // The info is fresh, and is fetched again anyway. Capabilities are not
    // refetched.
    f.fetcher().force_refresh_user_info(&key_account_id(ALPHA));
    assert!(!f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    // A second call while the fetch is in flight does not start another one.
    f.fetcher().force_refresh_user_info(&key_account_id(ALPHA));
    f.issue_access_token(ALPHA);
    assert_eq!(f.num_pending(), 1);

    // Nothing changed in the response, so no observer notification is sent and
    // the image is not downloaded again.
    f.return_account_info_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    assert_eq!(f.num_pending(), 0);
    f.check_events(vec![]);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(info.get_avatar_image().is_some());
    assert_eq!(
        info.get_last_downloaded_avatar_url_with_size(),
        Some(key_picture_url_with_size(ALPHA).as_str())
    );
}

#[test]
fn force_refresh_user_info_downloads_new_image() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_image_fetch_success(ALPHA);
    f.return_account_capabilities_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    f.clear_events();

    f.fetcher().force_refresh_user_info(&key_account_id(ALPHA));
    f.issue_access_token(ALPHA);
    // The user changed their picture: the user info has a new picture URL.
    const NEW_PICTURE_URL: &str = "https://example.com/-alpha/new/photo.jpg";
    f.return_account_info_with_picture(ALPHA, NEW_PICTURE_URL);
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    assert_eq!(f.num_pending(), 1);

    // Another fetch returning the same URL while the image is still downloading
    // does not start a duplicate image fetch or observer notification (checked
    // by the two `UPDATED` events below: one for UserInfo, one for the image).
    f.fetcher().force_refresh_user_info(&key_account_id(ALPHA));
    f.issue_access_token(ALPHA);
    f.return_account_info_with_picture(ALPHA, NEW_PICTURE_URL);
    assert!(f.fetcher().is_all_user_info_fetched());
    assert_eq!(f.num_pending(), 1);

    // The new image is downloaded and replaces the old one.
    let new_picture_url_with_size = get_avatar_image_url_with_options_for(NEW_PICTURE_URL);
    f.respond_image(&new_picture_url_with_size, true, 200);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(info.get_avatar_image().is_some());
    assert_eq!(
        info.get_last_downloaded_avatar_url_with_size(),
        Some(new_picture_url_with_size.as_str())
    );
    f.check_events(vec![updated_event(ALPHA), updated_event(ALPHA)]);
}

/// The picture URL at the tracker's size, for a URL that is not one of the keys.
fn get_avatar_image_url_with_options_for(picture_url: &str) -> String {
    let url = get_avatar_image_url_with_options(
        &Url::default(),
        &gurl(picture_url),
        ACCOUNT_INFO_IMAGE_SIZE,
        true,
        AvatarCropType::Default,
    );
    String::from_utf8_lossy(url.spec()).into_owned()
}

#[test]
fn force_refresh_user_info_ignores_superseded_image_fetch() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    // Complete the initial UserInfo fetch, leaving the initial image download
    // pending.
    f.return_account_info_fetch_success(ALPHA);
    assert_eq!(f.num_pending(), 1);
    f.clear_events();

    // A forced refresh returns a newer picture URL, superseding the in-flight
    // initial image download.
    const NEW_PICTURE_URL: &str = "https://example.com/-alpha/superseded-by/photo.jpg";
    f.fetcher().force_refresh_user_info(&key_account_id(ALPHA));
    f.issue_access_token(ALPHA);
    f.return_account_info_with_picture(ALPHA, NEW_PICTURE_URL);
    assert_eq!(f.num_pending(), 2);

    // The newer image completes first, then the stale initial image arrives late
    // and must be ignored without overwriting the avatar or notifying observers.
    let new_url_with_size = get_avatar_image_url_with_options_for(NEW_PICTURE_URL);
    f.respond_image(&new_url_with_size, true, 200);
    f.clear_events();

    f.return_account_image_fetch_success(ALPHA);
    assert_eq!(
        f.tracker()
            .get_account_info(&key_account_id(ALPHA))
            .get_last_downloaded_avatar_url_with_size(),
        Some(new_url_with_size.as_str())
    );
    f.check_events(vec![]);
}

#[test]
fn force_refresh_user_info_no_op_before_network_enabled() {
    let mut f = FetcherFixture::new();
    f.reset_tracker();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_image_fetch_success(ALPHA);
    f.return_account_capabilities_fetch_success(ALPHA);

    f.reset_tracker_network_disabled();
    assert!(f.fetcher().is_all_user_info_fetched());

    f.fetcher().force_refresh_user_info(&key_account_id(ALPHA));
    assert!(f.fetcher().is_all_user_info_fetched());
    assert_eq!(f.num_pending(), 0);

    // Enabling network fetches does not replay forced refreshes requested before
    // initialization.
    f.fetcher().enable_network_fetches_for_test();
    assert!(f.fetcher().is_all_user_info_fetched());
    assert_eq!(f.num_pending(), 0);
}

#[test]
fn force_refresh_user_info_no_op_when_untracked() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_image_fetch_success(ALPHA);
    let account_id = key_account_id(ALPHA);

    f.fetcher()
        .force_refresh_user_info(&CoreAccountId::default());
    assert!(f.fetcher().is_all_user_info_fetched());

    // Stop tracking the account while its refresh token still exists (reproducing
    // crbug.com/40283608).
    f.tracker().remove_account(&account_id);
    assert!(f.tracker().get_account_info(&account_id).is_empty());

    f.fetcher().force_refresh_user_info(&account_id);
    assert!(f.fetcher().is_all_user_info_fetched());
    assert_eq!(f.num_pending(), 0);
    assert!(f.tracker().get_account_info(&account_id).is_empty());
}

#[test]
fn token_available_user_info_image_failure() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![updated_event(ALPHA)]);

    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(info.get_avatar_image().is_none());
    assert!(info.get_last_downloaded_avatar_url_with_size().is_none());
    f.return_account_image_fetch_failure(ALPHA);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(info.get_avatar_image().is_none());
    assert!(info.get_last_downloaded_avatar_url_with_size().is_none());
    assert_eq!(
        f.f.histograms
            .total("Signin.AccountFetcher.AccountUserInfoFetchTime"),
        1
    );
    assert_eq!(
        f.f.histograms
            .samples("Signin.AccountFetcher.AccountInfoFetchSuccess"),
        vec![1]
    );
}

#[test]
fn token_available_user_info_failed() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_failure(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![]);
    assert_eq!(
        f.f.histograms
            .total("Signin.AccountFetcher.AccountUserInfoFetchTime"),
        0
    );
    assert_eq!(
        f.f.histograms
            .samples("Signin.AccountFetcher.AccountInfoFetchSuccess"),
        vec![0]
    );
}

#[test]
fn token_available_account_capabilities_success() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().are_all_account_capabilities_fetched());

    // An AccountUpdated notification requires the Gaia ID to be known. Set the
    // user info first, to receive an UPDATED event when the capabilities arrive.
    f.return_account_info_fetch_success(ALPHA);
    f.clear_events();

    f.return_account_capabilities_fetch_success(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    f.check_events(vec![updated_event(ALPHA)]);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    check_account_capabilities(ALPHA, &info);
}

#[test]
fn token_available_account_capabilities_failed() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().are_all_account_capabilities_fetched());

    f.return_account_info_fetch_success(ALPHA);
    f.clear_events();

    f.return_account_capabilities_fetch_failure(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    f.check_events(vec![]);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(!info.get_account_capabilities().are_all_capabilities_known());
}

#[test]
fn token_available_account_capabilities_cancelled() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().are_all_account_capabilities_fetched());

    // Issue an access token first, so that the request is not refused for it.
    f.issue_access_token(ALPHA);
    // Revoking a token cancels an ongoing request.
    f.simulate_token_revoked(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    f.check_events(vec![]);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(!info.get_account_capabilities().are_all_capabilities_known());
}

#[test]
fn token_available_account_capabilities_before_user_info() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().are_all_account_capabilities_fetched());
    f.return_account_capabilities_fetch_success(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    check_account_capabilities(ALPHA, &info);
}

#[test]
fn token_available_account_capabilities_fetcher_enabled() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().are_all_account_capabilities_fetched());

    f.return_account_info_fetch_success(ALPHA);
    f.clear_events();

    f.return_account_capabilities_fetch_success(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());
}

#[test]
fn token_available_account_capabilities_multi_phase() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().are_all_account_capabilities_fetched());

    f.return_account_info_fetch_success(ALPHA);
    f.clear_events();

    // Phase 1: update the capabilities, but do not complete the fetch.
    let capabilities = AccountCapabilities::from(BTreeMap::from([(
        CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME.to_owned(),
        true,
    )]));
    f.update_account_capabilities(ALPHA, &capabilities);

    // The capabilities are updated in the tracker, but the fetch is not complete.
    assert!(!f.fetcher().are_all_account_capabilities_fetched());
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert_eq!(
        info.get_account_capabilities()
            .can_fetch_family_member_info(),
        Tribool::True
    );

    // Phase 2: complete the fetch.
    f.complete_account_capabilities_fetch_without_capabilities(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());
}

#[test]
fn token_available_twice_user_info_once() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![updated_event(ALPHA)]);

    f.simulate_token_available(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![]);
}

#[test]
fn token_already_exists() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    assert!(!f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![]);
}

#[test]
fn two_token_available_two_user_info() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.simulate_token_available(BETA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_info_fetch_success(BETA);
    assert!(f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![updated_event(ALPHA), updated_event(BETA)]);
}

#[test]
fn two_token_available_one_user_info() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);
    f.simulate_token_available(BETA);
    f.return_account_info_fetch_success(BETA);
    assert!(!f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![updated_event(BETA)]);

    f.return_account_info_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
    f.check_events(vec![updated_event(ALPHA)]);
}

// Regression test for http://crbug.com/1135958
#[test]
fn account_seeded_token_available_user_info_success() {
    let f = FetcherFixture::new();
    // Seed the account before simulating that its refresh token is available.
    f.tracker().seed_account_info_from_gaia_id_and_email(
        &key_gaia_id(ALPHA),
        &key_email(ALPHA),
        None,
    );

    // The account fetcher service fetches the user info of seeded accounts.
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    assert!(f.fetcher().is_all_user_info_fetched());
}

// Regression test for http://crbug.com/1135958
#[test]
fn refresh_account_fetch_image_success() {
    let f = FetcherFixture::new();
    let account_id = key_account_id(ALPHA);

    // Setup: the user info is fetched, but the account image is missing.
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_image_fetch_failure(ALPHA);
    assert!(f.tracker().get_account_info(&account_id).is_valid());
    assert!(f
        .tracker()
        .get_account_info(&account_id)
        .get_avatar_image()
        .is_none());

    // The account fetcher fetches the image, even when the user info is valid,
    // if the image was not fetched before.
    f.simulate_token_available(ALPHA);
    f.return_account_image_fetch_success(ALPHA);
    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    assert!(info.get_avatar_image().is_some());
    assert_eq!(
        info.get_last_downloaded_avatar_url_with_size(),
        Some(key_picture_url_with_size(ALPHA).as_str())
    );
}

#[test]
fn get_account_info_token_available_enable_network() {
    let mut f = FetcherFixture::new();
    // Create the tracker and the fetcher, but do not enable network fetches.
    f.reset_tracker_network_disabled();

    f.simulate_token_available(ALPHA);
    f.issue_access_token(ALPHA);
    // No fetch has been started yet.
    assert_eq!(f.num_pending(), 0);

    // Enable the network to create the fetch, then issue the access token.
    f.fetcher().enable_network_fetches_for_test();

    // The fetch was created and completes.
    f.return_account_info_fetch_success(ALPHA);

    let info = f.tracker().get_account_info(&key_account_id(ALPHA));
    check_account_details(ALPHA, &info);
}

#[test]
fn upgrade_to_full_account_info() {
    let mut f = FetcherFixture::new();
    // Start with an incomplete account info, and let it be saved to the prefs.
    f.reset_tracker();
    f.simulate_token_available(INCOMPLETE);
    f.return_account_info_fetch_success_incomplete(INCOMPLETE);

    f.reset_tracker();

    // The account info loaded from the prefs is considered invalid.
    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 1);
    assert!(!infos[0].is_valid());

    // The same account gets a refresh token with all its info.
    f.simulate_token_available(INCOMPLETE);
    f.return_account_info_fetch_success(INCOMPLETE);

    // The account is now considered valid.
    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 1);
    assert!(infos[0].is_valid());

    // A new tracker reads the upgraded account info from the prefs, which is
    // valid.
    f.clear_events();
    f.reset_tracker_network_disabled();

    // Enabling network fetches does not fetch anything, since the account infos
    // loaded from the prefs are valid.
    f.fetcher().enable_network_fetches_for_test();

    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 1);
    assert!(infos[0].is_valid());
    // No network fetch was made.
    f.check_events(vec![]);
}

#[test]
fn timer_refresh() {
    let mut f = FetcherFixture::new();
    f.f.features
        .set_enabled(&FETCH_ACCOUNT_CAPABILITIES_ON_RESTART, false);

    // Create a tracker and add a couple of accounts, to be saved to the prefs.
    f.reset_tracker();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_capabilities_fetch_success(ALPHA);
    f.simulate_token_available(BETA);
    f.return_account_info_fetch_success(BETA);
    f.return_account_capabilities_fetch_success(BETA);

    // Rewind the time by half a day, which is not enough to trigger a network
    // refresh.
    f.set_last_update_pref(f.now_minus_hours(12));

    // A new fetcher keeps the persisted accounts, and does no network fetch.
    f.reset_tracker_network_disabled();

    assert!(f.fetcher().is_all_user_info_fetched());
    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 2);
    assert!(infos[0].is_valid());
    assert!(infos[1].is_valid());

    f.fetcher().enable_network_fetches_for_test();
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());

    // Rewind the last update time enough to trigger a network refresh.
    f.set_last_update_pref(f.now_minus_hours(25));

    // A new tracker: the accounts are still valid, but the network fetches start.
    f.reset_tracker_network_disabled();

    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());
    let infos = f.tracker().get_accounts();
    assert_eq!(infos.len(), 2);
    assert!(infos[0].is_valid());
    assert!(infos[1].is_valid());

    f.fetcher().enable_network_fetches_for_test();
    assert!(!f.fetcher().is_all_user_info_fetched());
    assert!(!f.fetcher().are_all_account_capabilities_fetched());
}

#[test]
fn fetch_account_capabilities_on_restart() {
    let mut f = FetcherFixture::new();
    f.f.features
        .set_enabled(&FETCH_ACCOUNT_CAPABILITIES_ON_RESTART, true);

    // Set up the tracker with a valid, persisted account whose user info and
    // capabilities are known.
    f.reset_tracker();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_capabilities_fetch_success(ALPHA);

    // Rewind the time by 12 hours: not enough to trigger the 24-hour timer.
    f.set_last_update_pref(f.now_minus_hours(12));

    // A new fetcher, with network fetches disabled.
    f.reset_tracker_network_disabled();
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());

    // Enable network fetches, as at the end of the startup.
    f.fetcher().enable_network_fetches_for_test();

    // Only the capabilities are fetched, because of the restart feature. The user
    // info is still valid and fresh, so it is not fetched.
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(!f.fetcher().are_all_account_capabilities_fetched());
}

#[test]
fn fetch_account_capabilities_on_restart_timer_still_refreshes_user_info() {
    let mut f = FetcherFixture::new();
    f.f.features
        .set_enabled(&FETCH_ACCOUNT_CAPABILITIES_ON_RESTART, true);

    // Set up the tracker with a valid, persisted account whose user info and
    // capabilities are known.
    f.reset_tracker();
    f.simulate_token_available(ALPHA);
    f.return_account_info_fetch_success(ALPHA);
    f.return_account_capabilities_fetch_success(ALPHA);

    // Rewind the last update time enough to trigger the 24-hour timer.
    f.set_last_update_pref(f.now_minus_hours(25));

    f.reset_tracker_network_disabled();
    assert!(f.fetcher().is_all_user_info_fetched());
    assert!(f.fetcher().are_all_account_capabilities_fetched());

    f.fetcher().enable_network_fetches_for_test();

    // The persistent timer is due, so both the user info and the capabilities
    // are fetched.
    assert!(!f.fetcher().is_all_user_info_fetched());
    assert!(!f.fetcher().are_all_account_capabilities_fetched());
}

#[test]
fn remove_account_before_capabilities_fetched() {
    let f = FetcherFixture::new();
    f.simulate_token_available(ALPHA);

    f.return_account_info_fetch_success(ALPHA);
    f.simulate_token_revoked(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());

    // Add the same account again, and check that its capabilities can be fetched.
    f.simulate_token_available(ALPHA);

    f.return_account_info_fetch_success(ALPHA);
    f.return_account_capabilities_fetch_success(ALPHA);
    assert!(f.fetcher().are_all_account_capabilities_fetched());
}
