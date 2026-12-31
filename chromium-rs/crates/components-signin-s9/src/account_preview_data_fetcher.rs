// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/core/browser/account_preview_data_fetcher.{h,cc}`.
//!
//! The fetcher gets an access token for the account, then requests the statistics
//! and the device previews of the account from the preview service, and calls
//! back with the parsed [`AccountPreviewData`].
//!
//! The C++ object talks to `IdentityManager`, to the network and to the task
//! queue. These are the traits [`AccountPreviewIdentityManager`] and
//! [`PreviewRequests`]. The caller supplies them, and the task queue is a
//! [`TaskQueue`].
//!
//! The C++ `WeakPtr` callbacks are `Weak` handles here: a callback that arrives
//! after the fetcher is dropped does nothing.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeTicks};
use chromium_base::value::Value;
use chromium_proto::wire::EnumType;
use components_history_s2::base::sync_util::is_igsa_sync_user_agent;
use components_metrics_s2::account_preview_data::{AccountPreviewData, DevicePreview};
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s3::signin_switches::{
    ACCOUNT_PREVIEW_DATA_MEDIUM_PRIORITY, ACCOUNT_PREVIEW_DATA_REDUCED_TYPES,
    ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS, ENABLE_ACCOUNT_PREVIEW_ENTITY_PREVIEWS,
};
use components_signin_s5::access_token_fetcher::Mode;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_base_2::data_type::{
    get_data_type_from_specifics_field_number, get_specifics_field_number_from_data_type,
    is_real_data_type, DataType,
};
use components_sync_s1::base::time::proto_time_to_time;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, State as AuthErrorState,
};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use url_s2::gurl::GURL;

use crate::metrics::record;

/// `kStablePreviewUrl`.
const STABLE_PREVIEW_URL: &str = "https://chromesyncpreview.pa.googleapis.com/v1";
/// `kStagingPreviewUrl`. This URL is also used for testing.
const STAGING_PREVIEW_URL: &str =
    "https://alpha-chromesyncpreview-googleapis.pa.sandbox.google.com/v1";

const FETCH_STATE_HISTOGRAM: &str = "Signin.AccountPreviewData.FetchState";
const FETCH_HIT_429_HISTOGRAM: &str = "Signin.AccountPreviewData.FetchHit429";
const FETCH_DURATION_SUCCESS_HISTOGRAM: &str = "Signin.AccountPreviewData.FetchDuration.Success";
const FETCH_DURATION_FAILURE_HISTOGRAM: &str = "Signin.AccountPreviewData.FetchDuration.Failure";
const FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM: &str =
    "Signin.AccountPreviewData.FetchDuration.NetworkSuccess";
const FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM: &str =
    "Signin.AccountPreviewData.FetchDuration.NetworkFailure";
const FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM: &str =
    "Signin.AccountPreviewData.FetchDuration.TokenSuccess";
const FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM: &str =
    "Signin.AccountPreviewData.FetchDuration.TokenFailure";

/// The HTTP status codes that the fetcher checks (`net/http/http_status_code.h`).
const HTTP_OK: i32 = 200;
const HTTP_TOO_MANY_REQUESTS: i32 = 429;

/// The response code that is used when there is no response (`-1`).
pub const NO_RESPONSE_CODE: i32 = -1;

/// `kRequestedDataTypes`. The C++ header includes `Extensions` only when
/// `ENABLE_DICE_SUPPORT` is set; this port always includes it.
pub const REQUESTED_DATA_TYPES: &[DataType] = &[
    DataType::Passwords,
    DataType::Bookmarks,
    DataType::Autofill,
    DataType::AutofillWalletMetadata,
    DataType::ReadingList,
    DataType::Extensions,
];

/// `kLegacyRequestedDataTypes`.
pub const LEGACY_REQUESTED_DATA_TYPES: &[DataType] = &[
    DataType::Autofill,
    DataType::Bookmarks,
    DataType::Preferences,
    DataType::Themes,
    DataType::Passwords,
    DataType::Extensions,
    DataType::Apps,
    DataType::Sessions,
    DataType::DeviceInfo,
    DataType::AutofillWalletMetadata,
    DataType::ReadingList,
    DataType::AutofillWalletCredential,
];

/// `AccountPreviewDataFetcher::FetchState`. These values are persisted to logs.
/// Entries should not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FetchState {
    /// The fetch was requested.
    Requested = 0,
    /// The entity preview request has a result.
    EntityPreviewHasResult = 1,
    /// The entity preview request has an empty result.
    EntityPreviewEmptyResult = 2,
    /// The statistics request has a result.
    StatisticsHasResult = 3,
    /// The statistics request has an empty result.
    StatisticsEmptyResult = 4,
    /// At least one requested endpoint succeeded (including when only partial
    /// results were obtained).
    CompletedWithResults = 5,
    /// All requested endpoints failed.
    CompletedWithoutResults = 6,
    /// At least one requested endpoint succeeded and at least one failed. This
    /// is recorded in addition to `CompletedWithResults`.
    CompletedWithPartialResults = 7,
}

impl FetchState {
    /// `kMaxValue`.
    pub const MAX_VALUE: FetchState = FetchState::CompletedWithPartialResults;
}

/// `kCredentialsMode`, which is `network::mojom::CredentialsMode::kOmit`: the
/// requests send no credentials. [`PreviewRequests::start_get`] always omits them.
pub const CREDENTIALS_MODE_IS_OMIT: bool = true;

/// `GetRequestedDataTypes`: the reduced list when both the optimizations and the
/// reduced types are enabled, otherwise the legacy list.
pub fn get_requested_data_types(features: &FeatureList) -> &'static [DataType] {
    if features.is_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS)
        && ACCOUNT_PREVIEW_DATA_REDUCED_TYPES.get(features)
    {
        return REQUESTED_DATA_TYPES;
    }
    LEGACY_REQUESTED_DATA_TYPES
}

/// `GetBaseUrl`: the URL of the preview service for the channel.
fn get_base_url(channel: Channel) -> &'static str {
    if channel == Channel::Stable || channel == Channel::Beta {
        return STABLE_PREVIEW_URL;
    }
    STAGING_PREVIEW_URL
}

/// The unique ID of the network traffic annotation of the fetcher.
pub fn get_traffic_annotation_unique_id() -> &'static str {
    "chrome_sync_preview_fetcher"
}

/// The policy text of the annotation, as the C++ `DefineNetworkTrafficAnnotation`
/// raw string has it.
const TRAFFIC_ANNOTATION_PROTO: &str = r#"
        semantics {
          sender: "Chrome Sync Preview Fetcher"
          description:
            "Fetches preview data (statistics and entities previews) for "
            "signed-in Google accounts to personalize sign-in promotions."
          trigger:
            "Triggered once every 24 hours for each signed-in account, or on "
            "startup."
          data:
            "OAuth2 access token for the account."
          destination: GOOGLE_OWNED_SERVICE
          api_service_name: "chromesyncpreview.pa.googleapis.com"
          internal {
            contacts {
              email: "chrome-signin-team@google.com"
            }
          }
          user_data {
            type: ACCESS_TOKEN
          }
          last_reviewed: "2026-05-22"
        }
        policy {
          cookies_allowed: NO
          setting:
            "The fetch is only performed for accounts that have valid cookies."
          chrome_policy {
            BrowserSignin {
              policy_options {mode: MANDATORY}
              BrowserSignin: 0
            }
          }
        }"#;

/// `AccountPreviewDataFetcher::GetTrafficAnnotation`. The policy text is given
/// to `define_network_traffic_annotation`, which does not keep it, so the result
/// carries the unique ID only.
pub fn get_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new(get_traffic_annotation_unique_id()),
        TRAFFIC_ANNOTATION_PROTO,
    )
}

/// `AccountPreviewDataFetcher::GetBaseUrlForChannel`.
pub fn get_base_url_for_channel(channel: Channel) -> GURL {
    url_parse_s1::gurl(get_base_url(channel))
}

/// `AccountPreviewDataFetcher::GetStatsUrlForChannel`: the statistics URL, with
/// one `dataTypes` query parameter per requested data type.
pub fn get_stats_url_for_channel(channel: Channel, features: &FeatureList) -> GURL {
    let mut url = url_parse_s1::gurl(&format!(
        "{}/dataTypes/-/dataTypesStatistics",
        get_base_url(channel)
    ));
    let url_functions = url_parse_s1::Url::default();
    for &data_type in get_requested_data_types(features) {
        url = net_base_s1::url_util::append_query_parameter(
            &url_functions,
            &url,
            "dataTypes",
            &specifics_field_number(data_type).to_string(),
        );
    }
    url
}

/// `AccountPreviewDataFetcher::GetPreviewsUrlForChannel`: the URL of the device
/// previews, which requests only `DEVICE_INFO`.
pub fn get_previews_url_for_channel(channel: Channel) -> GURL {
    url_parse_s1::gurl(&format!(
        "{}/dataTypes/{}/entitiesPreviews",
        get_base_url(channel),
        specifics_field_number(DataType::DeviceInfo)
    ))
}

/// `syncer::GetSpecificsFieldNumberFromDataType`.
///
/// # Panics
///
/// Panics for a type that is not a protocol type, as the C++ `CHECK` does. The
/// callers pass only the requested types, and all of them are protocol types.
fn specifics_field_number(data_type: DataType) -> i32 {
    let Some(number) = get_specifics_field_number_from_data_type(data_type) else {
        panic!("CHECK(ProtocolTypes().Has(data_type)) failed");
    };
    number
}

/// `base::StringToInt64` and `base::StringToInt` of `base/strings`, with the
/// value that C++ writes when parsing fails.
///
/// Returns `(value, valid)`. Leading whitespace is not allowed, one leading `+`
/// or `-` is, and overflow saturates to the limit of the type with `valid` false.
/// On a bad character the value read so far is returned with `valid` false.
pub fn string_to_int64_like_cpp(input: &str) -> (i64, bool) {
    let bytes = input.as_bytes();
    let is_ascii_whitespace = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let leading_whitespace = bytes
        .iter()
        .take_while(|&&b| is_ascii_whitespace(b))
        .count();
    let has_leading_whitespace = leading_whitespace > 0;
    let mut rest = bytes.get(leading_whitespace..).unwrap_or_default();
    let negative = rest.first() == Some(&b'-');
    if negative || rest.first() == Some(&b'+') {
        rest = rest.get(1..).unwrap_or_default();
    }
    let (value, valid) = parse_digits(rest, negative);
    (value, valid && !has_leading_whitespace)
}

/// The digit loop of `StringToNumberParser::Base::Invoke`, base 10.
fn parse_digits(digits: &[u8], negative: bool) -> (i64, bool) {
    if digits.is_empty() {
        return (0, false);
    }
    let mut value: i128 = 0;
    for &c in digits {
        if !c.is_ascii_digit() {
            return (clamp_to_i64(value), false);
        }
        let digit = i128::from(c - b'0');
        value = if negative {
            value * 10 - digit
        } else {
            value * 10 + digit
        };
        if value > i128::from(i64::MAX) {
            return (i64::MAX, false);
        }
        if value < i128::from(i64::MIN) {
            return (i64::MIN, false);
        }
    }
    (clamp_to_i64(value), true)
}

fn clamp_to_i64(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX })
}

/// `ParseDataTypeId`: the number in `dataTypes/{number}/dataTypeStatistics`.
fn parse_data_type_id(name: &str) -> Option<i32> {
    const PREFIX: &str = "dataTypes/";
    const SUFFIX: &str = "/dataTypeStatistics";
    // A name that is too short to hold both the prefix and the suffix does not
    // match.
    if name.len() < PREFIX.len() + SUFFIX.len()
        || !name.starts_with(PREFIX)
        || !name.ends_with(SUFFIX)
    {
        return None;
    }
    let number_str = name.get(PREFIX.len()..name.len() - SUFFIX.len())?;
    let (value, valid) = string_to_int64_like_cpp(number_str);
    if !valid {
        return None;
    }
    // `base::StringToInt` reads an `int`, so a value outside it is invalid.
    i32::try_from(value).ok()
}

/// `ParseStatsResponse`. Returns false when the body is not a JSON object.
pub fn parse_stats_response(response_body: &str, data: &mut AccountPreviewData) -> bool {
    let Some(value) = Value::from_json(response_body) else {
        return false;
    };
    let Some(dict) = value.as_dict() else {
        return false;
    };
    let Some(list) = dict.get("dataTypeStatistics").and_then(Value::as_list) else {
        // An empty valid result is still considered a success.
        return true;
    };
    for item in list {
        let Some(data_type_statistic) = item.as_dict() else {
            continue;
        };
        let name = data_type_statistic.get("name").and_then(Value::as_str);
        let count_str = data_type_statistic.get("count").and_then(Value::as_str);
        let (Some(name), Some(count_str)) = (name, count_str) else {
            continue;
        };
        let Some(type_id) = parse_data_type_id(name) else {
            continue;
        };
        let data_type = get_data_type_from_specifics_field_number(type_id);
        if !is_real_data_type(data_type) {
            continue;
        }

        // The count is used even when the parse fails, as in C++.
        let (count_int64, _valid) = string_to_int64_like_cpp(count_str);
        // Counts should always be non-negative.
        let count = usize::try_from(count_int64).unwrap_or(0);
        data.counts.insert(data_type, count);
    }
    true
}

/// `ParsePreviewsResponse`. Returns false when the body is not a JSON object.
pub fn parse_previews_response(
    response_body: &str,
    data: &mut AccountPreviewData,
    current_device_cache_guids: &BTreeSet<String>,
) -> bool {
    let Some(value) = Value::from_json(response_body) else {
        return false;
    };
    let Some(dict) = value.as_dict() else {
        return false;
    };
    let Some(list) = dict.get("entitiesPreviews").and_then(Value::as_list) else {
        // An empty valid result is still considered a success.
        return true;
    };

    data.devices.clear();
    for item in list {
        let Some(item_dict) = item.as_dict() else {
            continue;
        };
        let Some(specifics_preview) = item_dict.get("specificsPreview").and_then(Value::as_dict)
        else {
            continue;
        };
        let Some(device_info_preview) = specifics_preview
            .get("deviceInfoPreview")
            .and_then(Value::as_dict)
        else {
            continue;
        };

        let Some(cache_guid) = device_info_preview.get("cacheGuid").and_then(Value::as_str) else {
            continue;
        };

        // Filter out the current device.
        if current_device_cache_guids.contains(cache_guid) {
            continue;
        }

        let sync_user_agent = device_info_preview
            .get("syncUserAgent")
            .and_then(Value::as_str);
        // Filter out non-Chrome devices (e.g. Google Play Services or iGSA).
        let has_chrome_version_info = device_info_preview
            .get("chromeVersionInfo")
            .and_then(Value::as_dict)
            .is_some();
        if !has_chrome_version_info || sync_user_agent.is_some_and(is_igsa_sync_user_agent) {
            continue;
        }

        let mut device = DevicePreview {
            cache_guid: cache_guid.to_string(),
            ..DevicePreview::default()
        };

        // ProtoJSON serializes uint64/int64 values as strings (or numbers).
        let mut timestamp: i64 = 0;
        if let Some(ts_str) = device_info_preview
            .get("lastUpdatedTimestamp")
            .and_then(Value::as_str)
        {
            timestamp = string_to_int64_like_cpp(ts_str).0;
        } else if let Some(ts_double) = device_info_preview
            .get("lastUpdatedTimestamp")
            .and_then(Value::as_double)
        {
            // The value is truncated towards zero. Here a value outside the range
            // of `i64` saturates to its limit, and NaN gives 0.
            timestamp = ts_double as i64;
        }
        device.last_updated = proto_time_to_time(timestamp);

        let os_type_int = device_info_preview
            .get("osType")
            .and_then(Value::as_int)
            .unwrap_or(0);
        device.os_type =
            chromium_proto::components::sync::protocol::sync_enums::SyncEnums_OsType::from_number(
                os_type_int,
            );

        let form_factor_int = device_info_preview
            .get("deviceFormFactor")
            .and_then(Value::as_int)
            .unwrap_or(0);
        device.form_factor =
            chromium_proto::components::sync::protocol::sync_enums::SyncEnums_DeviceFormFactor::from_number(
                form_factor_int,
            );

        if let Some(invalidation_fields) = device_info_preview
            .get("invalidationFieldsPreview")
            .and_then(Value::as_dict)
        {
            if let Some(interested_ids) = invalidation_fields
                .get("interestedDataTypeIds")
                .and_then(Value::as_list)
            {
                for id_val in interested_ids {
                    if let Some(id) = id_val.as_int() {
                        let data_type = get_data_type_from_specifics_field_number(id);
                        if is_real_data_type(data_type) {
                            device.interested_data_types.put(data_type);
                        }
                    }
                }
            }
        }

        data.devices.push(device);
    }
    true
}

/// The access token fetcher and the identity manager that the fetcher reads.
pub trait AccountPreviewIdentityManager {
    /// The token fetcher. Dropping it cancels the request.
    type TokenFetcher;

    /// `IdentityManager::FindExtendedAccountInfoByGaiaId`. An empty account when
    /// there is none.
    fn find_extended_account_info_by_gaia_id(&self, gaia_id: &GaiaId) -> CoreAccountInfo;

    /// `IdentityManager::CreateAccessTokenFetcherForAccount`. `callback` gets the
    /// result of the request.
    fn create_access_token_fetcher_for_account(
        &self,
        account_id: &CoreAccountId,
        oauth_consumer_id: OAuthConsumerId,
        callback: Box<dyn FnOnce(GoogleServiceAuthError, AccessTokenInfo)>,
        mode: Mode,
    ) -> Self::TokenFetcher;
}

/// The two HTTP GET requests of the fetcher. It stands for `SimpleURLLoader` on
/// the `SharedURLLoaderFactory`.
pub trait PreviewRequests {
    /// The loader. Dropping it cancels the request.
    type Loader;

    /// Starts a GET of `url` with the `Authorization: Bearer` header and the
    /// credentials omitted. `medium_priority` asks for `net::MEDIUM`.
    /// `on_done` gets the body, if any, and the response code, or
    /// [`NO_RESPONSE_CODE`] when there is no response.
    fn start_get(
        &self,
        url: &GURL,
        access_token: &str,
        medium_priority: bool,
        on_done: Box<dyn FnOnce(Option<Vec<u8>>, i32)>,
    ) -> Self::Loader;
}

/// The callback of the fetcher: the Gaia ID, the data if it was fetched, and
/// whether a request was rate limited (HTTP 429).
pub type FetchCompleteCallback = Box<dyn FnOnce(&GaiaId, Option<AccountPreviewData>, bool)>;

/// The fields of the fetcher that the callbacks change.
pub struct Inner<I: AccountPreviewIdentityManager, N: PreviewRequests> {
    gaia_id: GaiaId,
    identity_manager: Rc<I>,
    requests: Rc<N>,
    channel: Channel,
    features: Rc<FeatureList>,
    task_queue: TaskQueue,
    current_device_cache_guids: BTreeSet<String>,
    callback: Option<FetchCompleteCallback>,

    token_fetcher: Option<I::TokenFetcher>,
    stats_url_loader: Option<N::Loader>,
    previews_url_loader: Option<N::Loader>,

    /// Starts as the empty but valid structure, and may be cleared when all
    /// the responses are malformed or failed.
    fetched_data: Option<AccountPreviewData>,
    /// The results of the requests so far, in the order that they arrived. The
    /// barrier runs `OnFetchCompleted` once `barrier_expected` results are in.
    barrier_results: Vec<bool>,
    barrier_expected: usize,

    is_started: bool,
    hit_429_error: bool,
    fetch_timer: Option<TimeTicks>,
    network_fetch_timer: Option<TimeTicks>,

    on_fetch_completed_for_testing: Option<Box<dyn FnOnce()>>,
}

/// `signin::AccountPreviewDataFetcher`.
pub struct AccountPreviewDataFetcher<I: AccountPreviewIdentityManager, N: PreviewRequests> {
    inner: Rc<RefCell<Inner<I, N>>>,
}

/// Runs `f` on the fetcher state when the fetcher still exists.
fn with_inner<I, N, R>(
    weak: &Weak<RefCell<Inner<I, N>>>,
    f: impl FnOnce(&Rc<RefCell<Inner<I, N>>>) -> R,
) -> Option<R>
where
    I: AccountPreviewIdentityManager,
    N: PreviewRequests,
{
    weak.upgrade().map(|inner| f(&inner))
}

impl<I: AccountPreviewIdentityManager + 'static, N: PreviewRequests + 'static>
    AccountPreviewDataFetcher<I, N>
{
    /// The constructor.
    ///
    /// `task_queue` is the sequence that the callback runs on. It is the
    /// `SequencedTaskRunner::GetCurrentDefault()` of the C++ code.
    // The C++ constructor takes the same eight arguments.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gaia_id: GaiaId,
        identity_manager: Rc<I>,
        requests: Rc<N>,
        channel: Channel,
        features: Rc<FeatureList>,
        task_queue: TaskQueue,
        current_device_cache_guids: BTreeSet<String>,
        callback: FetchCompleteCallback,
    ) -> Self {
        AccountPreviewDataFetcher {
            inner: Rc::new(RefCell::new(Inner {
                gaia_id,
                identity_manager,
                requests,
                channel,
                features,
                task_queue,
                current_device_cache_guids,
                callback: Some(callback),
                token_fetcher: None,
                stats_url_loader: None,
                previews_url_loader: None,
                fetched_data: Some(AccountPreviewData::default()),
                barrier_results: Vec::new(),
                barrier_expected: 1,
                is_started: false,
                hit_429_error: false,
                fetch_timer: None,
                network_fetch_timer: None,
                on_fetch_completed_for_testing: None,
            })),
        }
    }

    /// `is_started()`.
    pub fn is_started(&self) -> bool {
        self.inner.borrow().is_started
    }

    /// `SetOnFetchCompletedForTesting`.
    pub fn set_on_fetch_completed_for_testing(&self, closure: Box<dyn FnOnce()>) {
        self.inner.borrow_mut().on_fetch_completed_for_testing = Some(closure);
    }

    /// `Start`: looks up the account and starts the token request. Does nothing
    /// when it has started already.
    pub fn start(&self) {
        let (identity_manager, gaia_id) = {
            let mut inner = self.inner.borrow_mut();
            if inner.is_started {
                return;
            }
            inner.is_started = true;
            inner.fetch_timer = Some(inner.task_queue.now_ticks());
            (Rc::clone(&inner.identity_manager), inner.gaia_id.clone())
        };

        // Called without the borrow: the identity manager may call back.
        let account_info = identity_manager.find_extended_account_info_by_gaia_id(&gaia_id);
        if account_info.is_empty() {
            self.inner.borrow_mut().fetched_data = None;
            Self::complete_fetch(&self.inner);
            return;
        }

        let weak = Rc::downgrade(&self.inner);
        let token_fetcher = identity_manager.create_access_token_fetcher_for_account(
            &account_info.account_id,
            OAuthConsumerId::SyncPreview,
            Box::new(move |error, token_info| {
                with_inner(&weak, |inner| {
                    Self::on_access_token_received(inner, error, token_info);
                });
            }),
            Mode::Immediate,
        );
        // Stored after the call, as the C++ assignment is.
        let previous = self.inner.borrow_mut().token_fetcher.replace(token_fetcher);
        drop(previous);
    }

    /// `OnAccessTokenReceived`.
    ///
    /// # Panics
    ///
    /// Panics when `fetch_timer` is not set, as the C++ `CHECK` does.
    fn on_access_token_received(
        inner_rc: &Rc<RefCell<Inner<I, N>>>,
        error: GoogleServiceAuthError,
        token_info: AccessTokenInfo,
    ) {
        // Dropped outside the borrow.
        let fetcher = inner_rc.borrow_mut().token_fetcher.take();
        drop(fetcher);

        let elapsed_ms = {
            let inner = inner_rc.borrow();
            let Some(timer) = inner.fetch_timer else {
                panic!("CHECK(fetch_timer_.has_value()) failed");
            };
            (inner.task_queue.now_ticks() - timer).in_millis()
        };

        if error.state() != AuthErrorState::None {
            record(FETCH_DURATION_TOKEN_FAILURE_HISTOGRAM, elapsed_ms);
            inner_rc.borrow_mut().fetched_data = None;
            Self::complete_fetch(inner_rc);
            return;
        }

        record(FETCH_DURATION_TOKEN_SUCCESS_HISTOGRAM, elapsed_ms);
        Self::start_network_requests(inner_rc, &token_info.token);
    }

    /// `StartNetworkRequests`: the statistics request, and the previews request
    /// when the feature is enabled.
    fn start_network_requests(inner_rc: &Rc<RefCell<Inner<I, N>>>, access_token: &str) {
        let (requests, features, channel) = {
            let mut inner = inner_rc.borrow_mut();
            inner.network_fetch_timer = Some(inner.task_queue.now_ticks());
            (
                Rc::clone(&inner.requests),
                Rc::clone(&inner.features),
                inner.channel,
            )
        };

        let fetch_previews = features.is_enabled(&ENABLE_ACCOUNT_PREVIEW_ENTITY_PREVIEWS);
        {
            let mut inner = inner_rc.borrow_mut();
            inner.barrier_expected = if fetch_previews { 2 } else { 1 };
            inner.barrier_results.clear();
        }

        // `net::MEDIUM` for all the fetches, when the optimizations and the
        // medium priority are enabled.
        let use_medium_priority = features
            .is_enabled(&ENABLE_ACCOUNT_PREVIEW_DATA_FETCH_OPTIMIZATIONS)
            && ACCOUNT_PREVIEW_DATA_MEDIUM_PRIORITY.get(&features);

        // 1. Stats request.
        let stats_url = get_stats_url_for_channel(channel, &features);
        let weak = Rc::downgrade(inner_rc);
        let stats_loader = requests.start_get(
            &stats_url,
            access_token,
            use_medium_priority,
            Box::new(move |body, response_code| {
                with_inner(&weak, |inner| {
                    Self::on_stats_fetch_completed(inner, body, response_code);
                });
            }),
        );
        let previous = inner_rc.borrow_mut().stats_url_loader.replace(stats_loader);
        drop(previous);

        if fetch_previews {
            // 2. Previews request.
            let previews_url = get_previews_url_for_channel(channel);
            let weak = Rc::downgrade(inner_rc);
            let previews_loader = requests.start_get(
                &previews_url,
                access_token,
                use_medium_priority,
                Box::new(move |body, response_code| {
                    with_inner(&weak, |inner| {
                        Self::on_previews_fetch_completed(inner, body, response_code);
                    });
                }),
            );
            let previous = inner_rc
                .borrow_mut()
                .previews_url_loader
                .replace(previews_loader);
            drop(previous);
        }

        record(FETCH_STATE_HISTOGRAM, FetchState::Requested as i64);
    }

    /// `OnStatsFetchCompleted`.
    fn on_stats_fetch_completed(
        inner_rc: &Rc<RefCell<Inner<I, N>>>,
        response_body: Option<Vec<u8>>,
        response_code: i32,
    ) {
        let loader = {
            let mut inner = inner_rc.borrow_mut();
            if response_code == HTTP_TOO_MANY_REQUESTS {
                inner.hit_429_error = true;
            }
            inner.stats_url_loader.take()
        };
        drop(loader);

        let is_http_success = response_code == HTTP_OK;
        let state = if response_body.is_some() && is_http_success {
            FetchState::StatisticsHasResult
        } else {
            FetchState::StatisticsEmptyResult
        };
        record(FETCH_STATE_HISTOGRAM, state as i64);

        let success = {
            let mut inner = inner_rc.borrow_mut();
            match (&response_body, inner.fetched_data.as_mut()) {
                // `base::JSONReader` reads UTF-8 only (`JSON_REPLACE_INVALID_CHARACTERS`
                // is not set here), so a body that is not UTF-8 does not parse.
                (Some(body), Some(data)) if is_http_success => {
                    std::str::from_utf8(body).is_ok_and(|text| parse_stats_response(text, data))
                }
                _ => false,
            }
        };
        Self::barrier_run(inner_rc, success);
    }

    /// `OnPreviewsFetchCompleted`.
    fn on_previews_fetch_completed(
        inner_rc: &Rc<RefCell<Inner<I, N>>>,
        response_body: Option<Vec<u8>>,
        response_code: i32,
    ) {
        let loader = {
            let mut inner = inner_rc.borrow_mut();
            if response_code == HTTP_TOO_MANY_REQUESTS {
                inner.hit_429_error = true;
            }
            inner.previews_url_loader.take()
        };
        drop(loader);

        let is_http_success = response_code == HTTP_OK;
        let state = if response_body.is_some() && is_http_success {
            FetchState::EntityPreviewHasResult
        } else {
            FetchState::EntityPreviewEmptyResult
        };
        record(FETCH_STATE_HISTOGRAM, state as i64);

        let success = {
            let mut inner = inner_rc.borrow_mut();
            let guids = inner.current_device_cache_guids.clone();
            match (&response_body, inner.fetched_data.as_mut()) {
                (Some(body), Some(data)) if is_http_success => std::str::from_utf8(body)
                    .is_ok_and(|text| parse_previews_response(text, data, &guids)),
                _ => false,
            }
        };
        Self::barrier_run(inner_rc, success);
    }

    /// `base::BarrierCallback`: collects the results, and runs `OnFetchCompleted`
    /// once all of them are in.
    fn barrier_run(inner_rc: &Rc<RefCell<Inner<I, N>>>, success: bool) {
        let results = {
            let mut inner = inner_rc.borrow_mut();
            inner.barrier_results.push(success);
            if inner.barrier_results.len() < inner.barrier_expected {
                return;
            }
            std::mem::take(&mut inner.barrier_results)
        };
        Self::on_fetch_completed(inner_rc, &results);
    }

    /// `OnFetchCompleted`.
    ///
    /// # Panics
    ///
    /// Panics when a timer is not set, as the C++ `CHECK`s do.
    fn on_fetch_completed(inner_rc: &Rc<RefCell<Inner<I, N>>>, results: &[bool]) {
        let success_count = results.iter().filter(|&&r| r).count();
        let has_data = {
            let mut inner = inner_rc.borrow_mut();
            // If all requests failed, clear the fetched data.
            if success_count == 0 {
                inner.fetched_data = None;
            }
            inner.fetched_data.is_some()
        };

        let completed = if has_data {
            FetchState::CompletedWithResults
        } else {
            FetchState::CompletedWithoutResults
        };
        record(FETCH_STATE_HISTOGRAM, completed as i64);
        if success_count > 0 && success_count < results.len() {
            record(
                FETCH_STATE_HISTOGRAM,
                FetchState::CompletedWithPartialResults as i64,
            );
        }

        let (hit_429, network_elapsed, total_elapsed) = {
            let inner = inner_rc.borrow();
            let now = inner.task_queue.now_ticks();
            let hit_429 = inner.hit_429_error;
            let Some(network_timer) = inner.network_fetch_timer else {
                panic!("CHECK(network_fetch_timer_.has_value()) failed");
            };
            let Some(fetch_timer) = inner.fetch_timer else {
                panic!("CHECK(fetch_timer_.has_value()) failed");
            };
            (
                hit_429,
                (now - network_timer).in_millis(),
                (now - fetch_timer).in_millis(),
            )
        };
        record(FETCH_HIT_429_HISTOGRAM, i64::from(hit_429));

        record(
            if has_data {
                FETCH_DURATION_NETWORK_SUCCESS_HISTOGRAM
            } else {
                FETCH_DURATION_NETWORK_FAILURE_HISTOGRAM
            },
            network_elapsed,
        );
        record(
            if has_data {
                FETCH_DURATION_SUCCESS_HISTOGRAM
            } else {
                FETCH_DURATION_FAILURE_HISTOGRAM
            },
            total_elapsed,
        );

        Self::complete_fetch(inner_rc);
    }

    /// `CompleteFetch`: posts `RunCallback`, so that the callback never runs
    /// inside the caller's stack. Then runs the testing closure, if any.
    fn complete_fetch(inner_rc: &Rc<RefCell<Inner<I, N>>>) {
        let (task_queue, testing_closure) = {
            let mut inner = inner_rc.borrow_mut();
            (
                inner.task_queue.clone(),
                inner.on_fetch_completed_for_testing.take(),
            )
        };
        let weak = Rc::downgrade(inner_rc);
        task_queue.post(move || {
            with_inner(&weak, |inner| Self::run_callback(inner));
        });
        if let Some(closure) = testing_closure {
            closure();
        }
    }

    /// `RunCallback`.
    ///
    /// # Panics
    ///
    /// Panics when the callback has already run, as the C++ `CHECK` does.
    fn run_callback(inner_rc: &Rc<RefCell<Inner<I, N>>>) {
        let (callback, gaia_id, data, hit_429) = {
            let mut inner = inner_rc.borrow_mut();
            let Some(callback) = inner.callback.take() else {
                panic!("CHECK(callback_) failed");
            };
            (
                callback,
                inner.gaia_id.clone(),
                inner.fetched_data.take(),
                inner.hit_429_error,
            )
        };
        callback(&gaia_id, data, hit_429);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_data_type_id_reads_the_number() {
        assert_eq!(
            parse_data_type_id("dataTypes/12/dataTypeStatistics"),
            Some(12)
        );
        assert_eq!(
            parse_data_type_id("dataTypes/+7/dataTypeStatistics"),
            Some(7)
        );
        assert_eq!(parse_data_type_id("dataTypes/ 7/dataTypeStatistics"), None);
        assert_eq!(parse_data_type_id("dataTypes/x/dataTypeStatistics"), None);
        assert_eq!(parse_data_type_id("dataTypes//dataTypeStatistics"), None);
        assert_eq!(parse_data_type_id("dataTypes/3/other"), None);
        assert_eq!(parse_data_type_id("dataTypes/dataTypeStatistics"), None);
        assert_eq!(
            parse_data_type_id("dataTypes/2147483648/dataTypeStatistics"),
            None
        );
    }

    #[test]
    fn string_to_int64_like_cpp_saturates_and_flags_errors() {
        assert_eq!(string_to_int64_like_cpp("42"), (42, true));
        assert_eq!(string_to_int64_like_cpp("-42"), (-42, true));
        assert_eq!(string_to_int64_like_cpp("+42"), (42, true));
        assert_eq!(string_to_int64_like_cpp(" 42"), (42, false));
        assert_eq!(string_to_int64_like_cpp(""), (0, false));
        assert_eq!(string_to_int64_like_cpp("12x"), (12, false));
        assert_eq!(
            string_to_int64_like_cpp("99999999999999999999"),
            (i64::MAX, false)
        );
        assert_eq!(
            string_to_int64_like_cpp("-99999999999999999999"),
            (i64::MIN, false)
        );
    }

    #[test]
    fn requested_data_types_follow_the_features() {
        let features = FeatureList::default();
        // Both the feature and its parameter are on by default.
        assert_eq!(get_requested_data_types(&features), REQUESTED_DATA_TYPES);
    }

    #[test]
    fn base_url_depends_on_the_channel() {
        assert_eq!(get_base_url(Channel::Stable), STABLE_PREVIEW_URL);
        assert_eq!(get_base_url(Channel::Beta), STABLE_PREVIEW_URL);
        assert_eq!(get_base_url(Channel::Dev), STAGING_PREVIEW_URL);
        assert_eq!(get_base_url(Channel::Canary), STAGING_PREVIEW_URL);
        assert_eq!(get_base_url(Channel::Unknown), STAGING_PREVIEW_URL);
    }
}

#[cfg(test)]
mod max_value_tests {
    use super::*;

    #[test]
    fn fetch_state_max_value_is_the_last_state() {
        assert_eq!(FetchState::MAX_VALUE as i32, 7);
        assert_eq!(
            FetchState::MAX_VALUE,
            FetchState::CompletedWithPartialResults
        );
    }
}

#[cfg(test)]
mod unittests;
