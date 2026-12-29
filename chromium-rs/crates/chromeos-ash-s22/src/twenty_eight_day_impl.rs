// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/actives/
//! twenty_eight_day_impl.{h,cc}`.
//!
//! [`TwentyEightDayImpl`] is the use case object. Its logic that needs no request
//! is in free functions, which take the active timestamp, the actives cache, the
//! high entropy seed and the primitives as arguments. The window of 28 days is the
//! days `day_0` (the active day) to `day_27`, both in UTC.

use std::rc::{Rc, Weak};

use ash_constants_s1::ash_features::DEVICE_ACTIVE_CLIENT28_DAY_ACTIVE_CHECK_MEMBERSHIP;
use chromeos_ash_s12::device_metadata_utils::{
    get_chrome_channel, get_chrome_milestone, get_full_hardware_class,
};
use chromeos_ash_s12::machine_statistics::MachineStatistics;
use chromeos_ash_s12::time_utils::time_to_yyyymmdd_string;
use chromeos_ash_s21::network_utils::{
    generate_resource_request, get_import_request_timeout, get_import_request_url,
    get_max_fresnel_response_size_bytes, get_oprf_request_timeout, get_oprf_request_url,
    get_query_request_timeout, get_query_request_url,
};
use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::{
    PsmClientLibrary, PsmClientManager,
};
use chromeos_ash_s5::report::device_metrics::use_case::use_case::{UseCase, UseCaseParameters};
use chromeos_ash_s5::report::utils::psm_utils::generate_psm_identifier;
use chromeos_ash_s5::report::utils::uma_utils::{
    record_is_device_ping_required, record_net_error_code, PsmRequest, PsmUseCase,
};
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::{
    Channel, DeviceMetadata, FresnelImportData, FresnelImportDataRequest,
    FresnelPsmRlweOprfRequest, FresnelPsmRlweOprfResponse, FresnelPsmRlweQueryRequest,
    FresnelPsmRlweQueryResponse, MarketSegment,
};
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfRequest, PrivateMembershipRlweOprfResponse,
    PrivateMembershipRlweQueryRequest, PrivateMembershipRlweQueryResponse, RlweMembershipResponses,
    RlweMembershipResponses_MembershipResponseEntry, RlwePlaintextId, RlweUseCase,
};
use chromium_proto::wire::Message;
use components_feature_engagement_s1::version_info_with_user_agent::BaseVersionInfo;
use components_history_s1::fresnel_pref_names::{
    DEVICE_ACTIVE_28DAY_ACTIVE_PING_CACHE, DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP,
};
use components_prefs_s2::pref_service::PrefService;
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::google_api_keys::ApiKeyCache;
use net_base_s2::net_error_list::OK as NET_OK;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;

/// `kPsmUseCase`: the PSM use case of the 28-day-active use case.
pub const PSM_USE_CASE: RlweUseCase = RlweUseCase::CROS_FRESNEL_28DAY_ACTIVE;

/// `RlweUseCase_Name(kPsmUseCase)`: the name of the use case in the PSM hash.
pub const PSM_USE_CASE_NAME: &str = "CROS_FRESNEL_28DAY_ACTIVE";

/// `kRollingWindowSize`: the size of the rolling window, in days.
pub const ROLLING_WINDOW_SIZE: i64 = 28;

/// The device metadata that the import request carries. The C++ takes it from
/// `utils::GetChromeMilestone()`, `utils::GetFullHardwareClass()`,
/// `utils::GetChromeChannel()` and the market segment that chrome passes in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportDeviceMetadata {
    pub chrome_milestone: String,
    pub hardware_id: String,
    pub chromeos_channel: Channel,
    pub market_segment: MarketSegment,
}

/// `base::Time::UTCMidnight()`: the start of the UTC day of `ts`.
pub fn utc_midnight(ts: Time) -> Time {
    const DAY_MICROS: i64 = 86_400_000_000;
    let micros = ts.since_origin().in_micros();
    Time::from_origin(TimeDelta::from_micros(
        micros - micros.rem_euclid(DAY_MICROS),
    ))
}

/// `utils::TimeToYYYYMMDDString`, as the window id of a day.
fn window_id(day: Time) -> String {
    time_to_yyyymmdd_string(day)
}

/// `actives_cache_.FindBool(window_id)`: the value of the key if it is a bool.
fn find_bool(cache: &Dict, key: &str) -> Option<bool> {
    match cache.get(key) {
        Some(Value::Bool(value)) => Some(*value),
        _ => None,
    }
}

/// `actives_cache_.contains(window_id)`.
fn contains(cache: &Dict, key: &str) -> bool {
    cache.contains_key(key)
}

/// `GeneratePsmIdentifier` with the seed and the use case of this use case.
fn psm_identifier(
    primitives: &dyn Primitives,
    high_entropy_seed: &str,
    window: &str,
) -> Option<RlwePlaintextId> {
    generate_psm_identifier(
        primitives,
        high_entropy_seed.as_bytes(),
        PSM_USE_CASE_NAME.as_bytes(),
        window.as_bytes(),
    )
}

/// `IsDevicePingRequired`, from the last ping timestamp and the active
/// timestamp. It is false if the last ping is not before the active timestamp,
/// which guards against clock drift, and when both are on the same day.
pub fn is_device_ping_required(last_ping_ts: Time, cur_ping_ts: Time) -> bool {
    if last_ping_ts >= cur_ping_ts {
        return false;
    }
    window_id(last_ping_ts) != window_id(cur_ping_ts)
}

/// `FilterActivesCache`: keeps the bool entries of the days `[day_0, day_27]`.
/// The C++ also saves the result to the local state, which is not done here.
pub fn filter_actives_cache(cache: &Dict, active_ts: Time) -> Dict {
    let day_0 = utc_midnight(active_ts);
    let day_27 = day_0 + TimeDelta::from_days(ROLLING_WINDOW_SIZE - 1);

    let mut new_cache = Dict::new();
    let mut day = day_0;
    while day <= day_27 {
        let day_window_id = window_id(day);
        if let Some(result) = find_bool(cache, &day_window_id) {
            new_cache.insert(day_window_id, Value::Bool(result));
        }
        day = day + TimeDelta::from_days(1);
    }
    new_cache
}

/// `FindLeftMostKnownMembership`: the latest day of the window that is known
/// to be a member. The Unix epoch when no day is known to be a member.
pub fn find_left_most_known_membership(cache: &Dict, active_ts: Time) -> Time {
    let day_0 = utc_midnight(active_ts);
    let day_27 = day_0 + TimeDelta::from_days(ROLLING_WINDOW_SIZE - 1);

    let mut left_ts = Time::UNIX_EPOCH;
    let mut day = day_0;
    while day <= day_27 {
        let day_window_id = window_id(day);
        if find_bool(cache, &day_window_id) == Some(true) {
            left_ts = day.max(left_ts);
        }
        day = day + TimeDelta::from_days(1);
    }
    left_ts
}

/// `FindRightMostKnownNonMembership`: the earliest day of the window that is
/// known not to be a member. The last day of the window when none is known.
pub fn find_right_most_known_non_membership(cache: &Dict, active_ts: Time) -> Time {
    let day_0 = utc_midnight(active_ts);
    let day_27 = day_0 + TimeDelta::from_days(ROLLING_WINDOW_SIZE - 1);

    let mut right_ts = day_27;
    let mut day = day_27;
    while day >= day_0 {
        let day_window_id = window_id(day);
        if find_bool(cache, &day_window_id) == Some(false) {
            right_ts = day.min(right_ts);
        }
        day = day - TimeDelta::from_days(1);
    }
    right_ts
}

/// The three days of the first phase: day 0, day 26 and day 27 of the window,
/// as midnights, with their window ids.
fn first_phase_days(active_ts: Time) -> [(Time, String); 3] {
    let day_0 = utc_midnight(active_ts);
    let day_26 = utc_midnight(active_ts + TimeDelta::from_days(26));
    let day_27 = utc_midnight(active_ts + TimeDelta::from_days(27));
    [day_0, day_26, day_27].map(|day| (day, window_id(day)))
}

/// `IsFirstPhaseComplete`: one of the days 0, 26 and 27 is in the cache.
pub fn is_first_phase_complete(cache: &Dict, active_ts: Time) -> bool {
    let [(_, window_id_day_0), (_, window_id_day_26), (_, window_id_day_27)] =
        first_phase_days(active_ts);
    contains(cache, &window_id_day_27)
        || contains(cache, &window_id_day_26)
        || contains(cache, &window_id_day_0)
}

/// `GetPsmIdentifiersToQueryPhaseOne`: the identifiers of the days 0, 26 and 27
/// that are not in the cache yet. Empty when one identifier cannot be made.
pub fn get_psm_identifiers_to_query_phase_one(
    cache: &Dict,
    active_ts: Time,
    primitives: &dyn Primitives,
    high_entropy_seed: &str,
) -> Vec<RlwePlaintextId> {
    let days = first_phase_days(active_ts);
    let mut psm_ids = Vec::with_capacity(days.len());
    for (_, window) in &days {
        match psm_identifier(primitives, high_entropy_seed, window) {
            Some(psm_id) => psm_ids.push(psm_id),
            // The C++ logs an error and returns no identifiers.
            None => return Vec::new(),
        }
    }

    // The queried ids must carry the window id as non-sensitive id.
    let mut query_psm_ids = Vec::new();
    for (psm_id, (_, window)) in psm_ids.into_iter().zip(days.iter()) {
        let mut psm_id = psm_id;
        psm_id.non_sensitive_id = window.clone();
        if !contains(cache, window) {
            query_psm_ids.push(psm_id);
        }
    }
    query_psm_ids
}

/// `IsSecondPhaseComplete`: the second phase is not needed when day 0 is known
/// not to be a member or day 27 is known to be one. Otherwise the phase is
/// complete when the leftmost known member and the rightmost known non-member
/// are one day apart.
pub fn is_second_phase_complete(cache: &Dict, active_ts: Time) -> bool {
    let day_0 = utc_midnight(active_ts);
    let day_27 = day_0 + TimeDelta::from_days(ROLLING_WINDOW_SIZE - 1);
    let window_id_day_0 = window_id(day_0);
    let window_id_day_27 = window_id(day_27);

    let is_member_day_0 = find_bool(cache, &window_id_day_0);
    let is_member_day_27 = find_bool(cache, &window_id_day_27);

    // The C++ logs an error here.
    if is_member_day_0 == Some(false) || is_member_day_27 == Some(true) {
        return true;
    }

    // Leftmost membership ts should be 1 day before rightmost non-membership ts.
    find_left_most_known_membership(cache, active_ts) + TimeDelta::from_days(1)
        == find_right_most_known_non_membership(cache, active_ts)
}

/// `GetPsmIdentifiersToQueryPhaseTwo`: the identifier of the day between the
/// leftmost known member and the rightmost known non-member. Empty when the
/// bounds are not valid, or when an identifier cannot be made.
///
/// # Panics
///
/// Panics when the day to query is already in the cache. The C++ `NOTREACHED`
/// ends the process there.
pub fn get_psm_identifiers_to_query_phase_two(
    cache: &Dict,
    active_ts: Time,
    primitives: &dyn Primitives,
    high_entropy_seed: &str,
) -> Vec<RlwePlaintextId> {
    // Find left and right unknown bounds to check membership between.
    let left_ts = find_left_most_known_membership(cache, active_ts) + TimeDelta::from_days(1);
    let right_ts = find_right_most_known_non_membership(cache, active_ts) - TimeDelta::from_days(1);

    // The C++ logs an error here.
    if left_ts > right_ts {
        return Vec::new();
    }

    let time_diff = right_ts - left_ts;
    let query_day = utc_midnight(left_ts + TimeDelta::from_micros(time_diff.in_micros() / 2));
    let window_id_query_day = window_id(query_day);

    assert!(
        !contains(cache, &window_id_query_day),
        "the window id is contained in the actives cache already: {window_id_query_day}"
    );

    let Some(mut psm_id_query_day) =
        psm_identifier(primitives, high_entropy_seed, &window_id_query_day)
    else {
        return Vec::new();
    };

    // The queried id must carry the window id as non-sensitive id.
    psm_id_query_day.non_sensitive_id = window_id_query_day;
    vec![psm_id_query_day]
}

/// `GenerateImportRequestBody`: the import request for the days of the window
/// that were not reported by the last ping. `last_ping_ts` is the last known
/// ping timestamp. `None` when an identifier cannot be made.
pub fn generate_import_request_body(
    primitives: &dyn Primitives,
    high_entropy_seed: &str,
    active_ts: Time,
    last_ping_ts: Time,
    metadata: &ImportDeviceMetadata,
) -> Option<FresnelImportDataRequest> {
    let mut import_request = FresnelImportDataRequest {
        use_case: Some(PSM_USE_CASE),
        device_metadata: Some(DeviceMetadata {
            chrome_milestone: Some(metadata.chrome_milestone.clone()),
            hardware_id: Some(metadata.hardware_id.clone()),
            chromeos_channel: Some(metadata.chromeos_channel),
            market_segment: Some(metadata.market_segment),
            ..Default::default()
        }),
        ..Default::default()
    };

    // Normalize current ts and last known ts to midnight.
    // Not doing so will cause missing imports depending on the HH/MM/SS.
    let cur_ping_ts_midnight = utc_midnight(active_ts);
    let last_ping_ts_midnight = utc_midnight(last_ping_ts);

    // Iterate from days [cur_ts, cur_ts+27], which represents the 28 day window.
    for i in 0..ROLLING_WINDOW_SIZE {
        let day_n = cur_ping_ts_midnight + TimeDelta::from_days(i);

        // Only generate import data for new identifiers to import.
        // last_known_ping_ts + 27 gives us the last day we previously sent an
        // import data request for.
        if day_n <= last_ping_ts_midnight + TimeDelta::from_days(ROLLING_WINDOW_SIZE - 1) {
            continue;
        }

        let window = window_id(day_n);
        let psm_id = psm_identifier(primitives, high_entropy_seed, &window);
        let Some(psm_id) = psm_id.filter(|_| !window.is_empty()) else {
            // The C++ logs an error here.
            return None;
        };

        import_request.import_data.push(FresnelImportData {
            window_identifier: Some(window),
            plaintext_id: Some(psm_id.sensitive_id),
            is_pt_window_identifier: Some(true),
            ..Default::default()
        });
    }

    Some(import_request)
}

/// `PsmClientManager` with the calls that change it. The C++ use case reaches the
/// manager through a pointer and calls its non-const methods. The parameters hold
/// the manager shared, so the use case takes it through this trait with `&mut`.
/// [`PsmClientManager`] implements the trait.
pub trait PsmClientMut<L: PsmClientLibrary> {
    /// `SetPsmRlweClient`.
    fn set_psm_rlwe_client(&mut self, use_case: RlweUseCase, plaintext_ids: &[RlwePlaintextId]);

    /// `GetPsmRlweClient`: `None` when the client is not set.
    fn get_psm_rlwe_client(&self) -> Option<&L::Client>;

    /// `CreateOprfRequest`.
    fn create_oprf_request(&mut self) -> Result<PrivateMembershipRlweOprfRequest, L::Error>;

    /// `CreateQueryRequest`.
    fn create_query_request(
        &mut self,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, L::Error>;

    /// `ProcessQueryResponse`.
    fn process_query_response(
        &mut self,
        query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, L::Error>;
}

impl<L: PsmClientLibrary> PsmClientMut<L> for PsmClientManager<L> {
    fn set_psm_rlwe_client(&mut self, use_case: RlweUseCase, plaintext_ids: &[RlwePlaintextId]) {
        PsmClientManager::set_psm_rlwe_client(self, use_case, plaintext_ids);
    }

    fn get_psm_rlwe_client(&self) -> Option<&L::Client> {
        PsmClientManager::get_psm_rlwe_client(self)
    }

    fn create_oprf_request(&mut self) -> Result<PrivateMembershipRlweOprfRequest, L::Error> {
        PsmClientManager::create_oprf_request(self)
    }

    fn create_query_request(
        &mut self,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, L::Error> {
        PsmClientManager::create_query_request(self, oprf_response)
    }

    fn process_query_response(
        &mut self,
        query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, L::Error> {
        PsmClientManager::process_query_response(self, query_response)
    }
}

/// One request of the use case, as the C++ builds it for `SimpleURLLoader`.
pub struct FresnelRequest {
    /// The request from `GenerateResourceRequest`: the URL, the method and the headers.
    pub resource_request: Box<ResourceRequest>,
    /// The traffic annotation of the request.
    pub annotation: NetworkTrafficAnnotationTag,
    /// The body, which is sent with the content type `application/x-protobuf`.
    pub body: Vec<u8>,
    /// `SetTimeoutDuration`.
    pub timeout: TimeDelta,
    /// The limit of `DownloadToString`, in bytes.
    pub max_response_size: usize,
}

/// A request that is on its way: the `network::SimpleURLLoader` of the C++ use case,
/// once `DownloadToString` has been called.
pub trait UrlLoader {
    /// `NetError()`. Read once the response has arrived. It is `OK` for a 2xx
    /// response, and `ERR_HTTP_RESPONSE_CODE_FAILURE` for another status.
    fn net_error(&self) -> i32;
}

/// Starts the requests of the use case. The response is not delivered here: the
/// caller hands it to the use case with [`TwentyEightDayImpl::complete_request`].
pub trait RequestSender {
    /// `SimpleURLLoader::Create`, `AttachStringForUpload`, `SetTimeoutDuration` and
    /// `DownloadToString` on `url_loader_factory`.
    fn send(
        &mut self,
        request: FresnelRequest,
        url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    ) -> Box<dyn UrlLoader>;
}

/// The services that the use case uses besides its parameters. Some of the C++
/// reads them from globals (the version info, the statistics provider, the API
/// keys, the feature list, the histograms, the crypto primitives). The C++ parameters
/// hold the PSM client manager, which this takes with `&mut` instead.
pub struct Services<'a, L: PsmClientLibrary> {
    /// The PSM client manager, with the mutable calls.
    pub psm_client: &'a mut dyn PsmClientMut<L>,
    /// Starts the requests.
    pub requests: &'a mut dyn RequestSender,
    /// The primitives that the PSM identifiers are hashed with.
    pub primitives: &'a dyn Primitives,
    /// `base::FeatureList`.
    pub features: &'a FeatureList,
    /// The UMA histograms.
    pub histograms: &'a Histograms,
    /// `version_info::GetVersion`, as the major version is used.
    pub version: &'a dyn BaseVersionInfo,
    /// `system::StatisticsProvider`, for the hardware class.
    pub statistics: &'a dyn MachineStatistics,
    /// The API key of the Fresnel requests.
    pub api_keys: &'a dyn ApiKeyCache,
}

/// Which response the use case waits for.
enum PendingRequest {
    /// `CheckMembershipOprfFirstPhase`.
    OprfFirstPhase,
    /// `CheckMembershipQueryFirstPhase`.
    QueryFirstPhase,
    /// `CheckMembershipOprfSecondPhase`.
    OprfSecondPhase,
    /// `CheckMembershipQuerySecondPhase`.
    QuerySecondPhase,
    /// `CheckIn`, with the import request that the response completes.
    CheckIn(Box<FresnelImportDataRequest>),
}

/// `TwentyEightDayImpl`: the 28-day-active use case. The C++ object sends its
/// requests and receives the responses through callbacks. Here the caller starts the
/// use case with [`UseCase::run`], and hands each response to
/// [`TwentyEightDayImpl::complete_request`].
pub struct TwentyEightDayImpl<'a, L: PsmClientLibrary> {
    params: &'a UseCaseParameters<'a, L>,
    services: Services<'a, L>,
    // `callback_`: run once the use case is done.
    callback: Option<Box<dyn FnOnce() + 'a>>,
    // `url_loader_`: the request in progress, with the phase that it belongs to.
    url_loader: Option<(Box<dyn UrlLoader>, PendingRequest)>,
    // `actives_cache_`: the rolling history of the 28 days, by window id.
    actives_cache: Dict,
    // `weak_factory_`: the weak pointers of the object point at this token.
    alive: Rc<()>,
}

/// `base::WeakPtr<TwentyEightDayImpl>`: it stays alive while the object is alive.
#[derive(Clone, Default)]
pub struct TwentyEightDayImplWeakPtr {
    alive: Weak<()>,
}

impl TwentyEightDayImplWeakPtr {
    /// Whether the object is still alive, as `base::WeakPtr::get()` is not null.
    pub fn is_alive(&self) -> bool {
        self.alive.strong_count() > 0
    }
}

/// The response of an OPRF request. `None` when the body is missing, does not parse,
/// or has no OPRF response.
fn parse_oprf_response(response_body: Option<&[u8]>) -> Option<PrivateMembershipRlweOprfResponse> {
    let parsed = FresnelPsmRlweOprfResponse::decode(response_body?).ok()?;
    parsed.rlwe_oprf_response
}

/// The response of a query request. `None` when the body is missing, does not parse,
/// or has no query response.
fn parse_query_response(
    response_body: Option<&[u8]>,
) -> Option<PrivateMembershipRlweQueryResponse> {
    let parsed = FresnelPsmRlweQueryResponse::decode(response_body?).ok()?;
    parsed.rlwe_query_response
}

/// `is_member` of a membership response entry. Unset is false, as in proto2.
fn entry_is_member(entry: &RlweMembershipResponses_MembershipResponseEntry) -> bool {
    entry
        .membership_response
        .as_ref()
        .is_some_and(|response| response.is_member)
}

impl<'a, L: PsmClientLibrary> TwentyEightDayImpl<'a, L> {
    /// `TwentyEightDayImpl(UseCaseParameters*)`: loads the actives cache from the
    /// local state.
    ///
    /// # Panics
    ///
    /// Panics when the parameters have no local state.
    pub fn new(params: &'a UseCaseParameters<'a, L>, services: Services<'a, L>) -> Self {
        let mut this = Self {
            params,
            services,
            callback: None,
            url_loader: None,
            actives_cache: Dict::new(),
            alive: Rc::new(()),
        };
        this.load_actives_cache_pref();
        this
    }

    /// `GetWeakPtr`: a weak pointer that tells whether this object is still alive.
    pub fn get_weak_ptr(&self) -> TwentyEightDayImplWeakPtr {
        TwentyEightDayImplWeakPtr {
            alive: Rc::downgrade(&self.alive),
        }
    }

    /// `GetParams()->GetLocalState()`.
    ///
    /// # Panics
    ///
    /// Panics when the parameters have no local state.
    fn local_state(&self) -> &'a PrefService {
        match self.params.get_local_state() {
            Some(local_state) => local_state,
            None => panic!("the 28-day-active use case needs the local state"),
        }
    }

    /// `GetParams()->GetActiveTs()`.
    fn active_ts(&self) -> Time {
        self.params.get_active_ts()
    }

    /// `std::move(callback_).Run()`. The callback is taken out before it runs.
    ///
    /// # Panics
    ///
    /// Panics when no callback is set.
    fn finish(&mut self) {
        let Some(callback) = self.callback.take() else {
            panic!("the 28-day-active use case has no callback to run");
        };
        callback();
    }

    /// The UMA record of a response code of a request.
    fn record_net_error(&self, request: PsmRequest, net_code: i32) {
        record_net_error_code(
            self.services.histograms,
            PsmUseCase::TwentyEightDA,
            request,
            net_code,
        );
    }

    /// `GetParams()->GetChromeDeviceParams()` and the device metadata that the import
    /// request carries.
    fn import_device_metadata(&self) -> ImportDeviceMetadata {
        let chrome = self.params.get_chrome_device_params();
        ImportDeviceMetadata {
            chrome_milestone: get_chrome_milestone(self.services.version),
            hardware_id: get_full_hardware_class(self.services.statistics),
            chromeos_channel: get_chrome_channel(chrome.chrome_channel),
            market_segment: chrome.market_segment,
        }
    }

    /// Starts a request, and remembers which phase it belongs to. `DCHECK(!url_loader_)`.
    fn start_request(
        &mut self,
        resource_request: Box<ResourceRequest>,
        annotation: NetworkTrafficAnnotationTag,
        body: Vec<u8>,
        timeout: TimeDelta,
        pending: PendingRequest,
    ) {
        debug_assert!(self.url_loader.is_none());
        let request = FresnelRequest {
            resource_request,
            annotation,
            body,
            timeout,
            max_response_size: get_max_fresnel_response_size_bytes(),
        };
        let url_loader = self
            .services
            .requests
            .send(request, self.params.get_url_loader_factory());
        self.url_loader = Some((url_loader, pending));
    }

    /// The OPRF request with the PSM request body, as `CheckMembershipOprf*Phase`.
    fn send_oprf_request(
        &mut self,
        oprf_request: PrivateMembershipRlweOprfRequest,
        pending: PendingRequest,
    ) {
        let fresnel_request = FresnelPsmRlweOprfRequest {
            rlwe_oprf_request: Some(oprf_request),
            ..Default::default()
        };
        let resource_request =
            generate_resource_request(&get_oprf_request_url(), self.services.api_keys);
        let annotation = self.get_check_membership_traffic_tag();
        self.start_request(
            resource_request,
            annotation,
            fresnel_request.encode(),
            get_oprf_request_timeout(),
            pending,
        );
    }

    /// The query request with the PSM request body, as `CheckMembershipQuery*Phase`.
    fn send_query_request(
        &mut self,
        query_request: PrivateMembershipRlweQueryRequest,
        pending: PendingRequest,
    ) {
        let fresnel_request = FresnelPsmRlweQueryRequest {
            rlwe_query_request: Some(query_request),
            ..Default::default()
        };
        let resource_request =
            generate_resource_request(&get_query_request_url(), self.services.api_keys);
        let annotation = self.get_check_membership_traffic_tag();
        self.start_request(
            resource_request,
            annotation,
            fresnel_request.encode(),
            get_query_request_timeout(),
            pending,
        );
    }

    /// `IsDevicePingRequired`: the last ping compared with the active timestamp.
    fn device_ping_required(&mut self) -> bool {
        let last_ping_ts = self.get_last_ping_timestamp();
        is_device_ping_required(last_ping_ts, self.active_ts())
    }

    /// `LoadActivesCachePref`.
    fn load_actives_cache_pref(&mut self) {
        self.actives_cache = self
            .local_state()
            .get_dict(DEVICE_ACTIVE_28DAY_ACTIVE_PING_CACHE);
    }

    /// `SaveActivesCachePref`.
    fn save_actives_cache_pref(&mut self) {
        let local_state = self.local_state();
        local_state.set_dict(
            DEVICE_ACTIVE_28DAY_ACTIVE_PING_CACHE,
            self.actives_cache.clone(),
        );
    }

    /// `FilterActivesCache`: keeps the days of the window, then saves the cache.
    fn filter_actives_cache(&mut self) {
        self.actives_cache = filter_actives_cache(&self.actives_cache, self.active_ts());
        self.save_actives_cache_pref();
    }

    /// `FindLeftMostKnownMembership`.
    fn find_left_most_known_membership(&self) -> Time {
        find_left_most_known_membership(&self.actives_cache, self.active_ts())
    }

    /// `IsFirstPhaseComplete`.
    fn is_first_phase_complete(&self) -> bool {
        is_first_phase_complete(&self.actives_cache, self.active_ts())
    }

    /// `GetPsmIdentifiersToQueryPhaseOne`.
    fn get_psm_identifiers_to_query_phase_one(&self) -> Vec<RlwePlaintextId> {
        let params = self.params;
        get_psm_identifiers_to_query_phase_one(
            &self.actives_cache,
            params.get_active_ts(),
            self.services.primitives,
            params.get_high_entropy_seed(),
        )
    }

    /// `IsSecondPhaseComplete`.
    fn is_second_phase_complete(&self) -> bool {
        is_second_phase_complete(&self.actives_cache, self.active_ts())
    }

    /// `GetPsmIdentifiersToQueryPhaseTwo`.
    fn get_psm_identifiers_to_query_phase_two(&self) -> Vec<RlwePlaintextId> {
        let params = self.params;
        get_psm_identifiers_to_query_phase_two(
            &self.actives_cache,
            params.get_active_ts(),
            self.services.primitives,
            params.get_high_entropy_seed(),
        )
    }

    /// `CheckMembershipOprfFirstPhase`.
    fn check_membership_oprf_first_phase(&mut self) {
        debug_assert!(self.url_loader.is_none());
        let query_ids = self.get_psm_identifiers_to_query_phase_one();
        self.services
            .psm_client
            .set_psm_rlwe_client(PSM_USE_CASE, &query_ids);

        // LOG(ERROR): the PSM RLWE client could not be initialized.
        if self.services.psm_client.get_psm_rlwe_client().is_none() {
            self.finish();
            return;
        }

        // LOG(ERROR): failed to create the first phase OPRF request.
        let Ok(oprf_request) = self.services.psm_client.create_oprf_request() else {
            self.finish();
            return;
        };
        self.send_oprf_request(oprf_request, PendingRequest::OprfFirstPhase);
    }

    /// `OnCheckMembershipOprfCompleteFirstPhase`.
    fn on_check_membership_oprf_complete_first_phase(
        &mut self,
        net_code: i32,
        response_body: Option<Vec<u8>>,
    ) {
        self.record_net_error(PsmRequest::Oprf, net_code);
        // LOG(ERROR): the body was not set, could not be parsed, or has no response.
        let Some(oprf_response) = parse_oprf_response(response_body.as_deref()) else {
            self.finish();
            return;
        };
        self.check_membership_query_first_phase(&oprf_response);
    }

    /// `CheckMembershipQueryFirstPhase`.
    fn check_membership_query_first_phase(
        &mut self,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) {
        debug_assert!(self.url_loader.is_none());
        // LOG(ERROR): failed to create the query request.
        let Ok(query_request) = self.services.psm_client.create_query_request(oprf_response) else {
            self.finish();
            return;
        };
        self.send_query_request(query_request, PendingRequest::QueryFirstPhase);
    }

    /// `OnCheckMembershipQueryCompleteFirstPhase`.
    fn on_check_membership_query_complete_first_phase(
        &mut self,
        net_code: i32,
        response_body: Option<Vec<u8>>,
    ) {
        self.record_net_error(PsmRequest::Query, net_code);
        // LOG(ERROR): the body was not set, could not be parsed, or has no response.
        let Some(query_response) = parse_query_response(response_body.as_deref()) else {
            self.finish();
            return;
        };
        // LOG(ERROR): failed to process the query response.
        let Ok(membership_responses) = self
            .services
            .psm_client
            .process_query_response(&query_response)
        else {
            self.finish();
            return;
        };
        // LOG(ERROR): the first phase queries more than 0 memberships.
        if membership_responses.membership_responses.is_empty() {
            self.finish();
            return;
        }

        // The window ids and PSM ids of days 0, 26 and 27.
        let params = self.params;
        let active_ts = params.get_active_ts();
        let primitives = self.services.primitives;
        let seed = params.get_high_entropy_seed();
        let day_0 = utc_midnight(active_ts);
        let day_26 = utc_midnight(active_ts + TimeDelta::from_days(26));
        let day_27 = utc_midnight(active_ts + TimeDelta::from_days(27));
        let windows = [day_0, day_26, day_27].map(window_id);
        let psm_ids = windows
            .each_ref()
            .map(|window| psm_identifier(primitives, seed, window));

        // Update the cache from the membership responses of the first phase.
        for response in &membership_responses.membership_responses {
            let searched_psm_id = response.plaintext_id.clone().unwrap_or_default();
            let is_psm_id_member = entry_is_member(response);
            for (psm_id, window) in psm_ids.iter().zip(windows.iter()) {
                let found = psm_id
                    .as_ref()
                    .is_some_and(|id| id.sensitive_id == searched_psm_id.sensitive_id);
                if found {
                    self.actives_cache
                        .insert(window.clone(), Value::Bool(is_psm_id_member));
                }
            }
        }
        self.save_actives_cache_pref();

        // The three ids are expected in the cache. A response that lacks one of them
        // ends the use case here, without a check in.
        let (Some(is_day_0_member), Some(is_day_26_member), Some(is_day_27_member)) = (
            find_bool(&self.actives_cache, &windows[0]),
            find_bool(&self.actives_cache, &windows[1]),
            find_bool(&self.actives_cache, &windows[2]),
        ) else {
            self.finish();
            return;
        };

        // Decide whether to check in, or whether the second phase is needed.
        if !is_day_0_member {
            self.set_last_ping_timestamp(day_0 - TimeDelta::from_days(28));
            self.check_in();
        } else if is_day_27_member {
            // LOG(ERROR): the device had already pinged today.
            self.set_last_ping_timestamp(day_0);
            self.finish();
        } else if is_day_26_member {
            // LOG(ERROR): the device last pinged yesterday.
            self.set_last_ping_timestamp(day_0 - TimeDelta::from_days(1));
            self.check_in();
        } else {
            self.check_membership_oprf_second_phase();
        }
    }

    /// `CheckMembershipOprfSecondPhase`.
    ///
    /// # Panics
    ///
    /// Panics when the first phase is not complete, as the C++ `NOTREACHED` ends the
    /// process.
    fn check_membership_oprf_second_phase(&mut self) {
        debug_assert!(self.url_loader.is_none());
        assert!(
            self.is_first_phase_complete(),
            "NOTREACHED: the first phase of check membership is not complete"
        );
        let query_ids = self.get_psm_identifiers_to_query_phase_two();
        self.services
            .psm_client
            .set_psm_rlwe_client(PSM_USE_CASE, &query_ids);

        // LOG(ERROR): the PSM RLWE client could not be initialized.
        if self.services.psm_client.get_psm_rlwe_client().is_none() {
            self.finish();
            return;
        }

        // LOG(ERROR): failed to create the OPRF request.
        let Ok(oprf_request) = self.services.psm_client.create_oprf_request() else {
            self.finish();
            return;
        };
        self.send_oprf_request(oprf_request, PendingRequest::OprfSecondPhase);
    }

    /// `OnCheckMembershipOprfCompleteSecondPhase`.
    fn on_check_membership_oprf_complete_second_phase(
        &mut self,
        net_code: i32,
        response_body: Option<Vec<u8>>,
    ) {
        self.record_net_error(PsmRequest::Oprf, net_code);
        // LOG(ERROR): the body was not set, could not be parsed, or has no response.
        let Some(oprf_response) = parse_oprf_response(response_body.as_deref()) else {
            self.finish();
            return;
        };
        self.check_membership_query_second_phase(&oprf_response);
    }

    /// `CheckMembershipQuerySecondPhase`.
    fn check_membership_query_second_phase(
        &mut self,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) {
        debug_assert!(self.url_loader.is_none());
        // LOG(ERROR): failed to create the query request.
        let Ok(query_request) = self.services.psm_client.create_query_request(oprf_response) else {
            self.finish();
            return;
        };
        self.send_query_request(query_request, PendingRequest::QuerySecondPhase);
    }

    /// `OnCheckMembershipQueryCompleteSecondPhase`.
    fn on_check_membership_query_complete_second_phase(
        &mut self,
        net_code: i32,
        response_body: Option<Vec<u8>>,
    ) {
        self.record_net_error(PsmRequest::Query, net_code);
        // LOG(ERROR): the body was not set, could not be parsed, or has no response.
        let Some(query_response) = parse_query_response(response_body.as_deref()) else {
            self.finish();
            return;
        };
        // LOG(ERROR): failed to process the query response.
        let Ok(membership_responses) = self
            .services
            .psm_client
            .process_query_response(&query_response)
        else {
            self.finish();
            return;
        };
        // LOG(ERROR): the second phase does exactly one membership.
        let [entry] = membership_responses.membership_responses.as_slice() else {
            self.finish();
            return;
        };

        let searched_psm_id = entry.plaintext_id.clone().unwrap_or_default();
        let is_psm_id_member = entry_is_member(entry);
        // Update the window id of the searched PSM id with the membership result.
        self.actives_cache.insert(
            searched_psm_id.non_sensitive_id,
            Value::Bool(is_psm_id_member),
        );
        self.save_actives_cache_pref();

        if self.is_second_phase_complete() {
            let last_ping_ts = self.find_left_most_known_membership() - TimeDelta::from_days(28);
            // LOG(ERROR): the device pinged last on last_ping_ts.
            self.set_last_ping_timestamp(last_ping_ts);
            self.check_in();
            return;
        }

        self.check_membership_oprf_second_phase();
    }

    /// `OnCheckInCompleteCustom`: the import request completed.
    fn on_check_in_complete_custom(
        &mut self,
        import_request: FresnelImportDataRequest,
        net_code: i32,
        _response_body: Option<Vec<u8>>,
    ) {
        self.record_net_error(PsmRequest::Import, net_code);

        if net_code == NET_OK {
            // Record that the device reported an active.
            self.set_last_ping_timestamp(self.active_ts());

            // Add the newly imported window ids to the actives cache.
            for import_data in &import_request.import_data {
                if let Some(window_identifier) = &import_data.window_identifier {
                    self.actives_cache
                        .insert(window_identifier.clone(), Value::Bool(true));
                }
            }
            self.save_actives_cache_pref();
        }
        // LOG(ERROR) when the net code is not OK.

        // The check in completed, and the use case is done running.
        self.finish();
    }

    /// Hands the response of the request in progress to the use case. This is the
    /// completion callback of the C++ `SimpleURLLoader`. The net error is read from the
    /// loader, which is then dropped, as the C++ RAII reset does.
    ///
    /// # Panics
    ///
    /// Panics when no request is in progress.
    pub fn complete_request(&mut self, response_body: Option<Vec<u8>>) {
        let Some((url_loader, pending)) = self.url_loader.take() else {
            panic!("no request of the 28-day-active use case is in progress");
        };
        let net_code = url_loader.net_error();
        drop(url_loader);

        match pending {
            PendingRequest::OprfFirstPhase => {
                self.on_check_membership_oprf_complete_first_phase(net_code, response_body)
            }
            PendingRequest::QueryFirstPhase => {
                self.on_check_membership_query_complete_first_phase(net_code, response_body)
            }
            PendingRequest::OprfSecondPhase => {
                self.on_check_membership_oprf_complete_second_phase(net_code, response_body)
            }
            PendingRequest::QuerySecondPhase => {
                self.on_check_membership_query_complete_second_phase(net_code, response_body)
            }
            PendingRequest::CheckIn(import_request) => {
                self.on_check_in_complete_custom(*import_request, net_code, response_body)
            }
        }
    }
}

impl<'a, L: PsmClientLibrary> UseCase<'a, L> for TwentyEightDayImpl<'a, L> {
    fn run(&mut self, callback: Box<dyn FnOnce() + 'a>) {
        self.filter_actives_cache();
        self.callback = Some(callback);

        if !self.device_ping_required() {
            record_is_device_ping_required(
                self.services.histograms,
                PsmUseCase::TwentyEightDA,
                false,
            );
            self.finish();
            return;
        }

        record_is_device_ping_required(self.services.histograms, PsmUseCase::TwentyEightDA, true);

        // Check membership when the local state pref has its default value. This avoids
        // a duplicate check when the device has pinged already.
        let last_ping_ts = self.get_last_ping_timestamp();
        if self
            .services
            .features
            .is_enabled(&DEVICE_ACTIVE_CLIENT28_DAY_ACTIVE_CHECK_MEMBERSHIP)
            && (last_ping_ts == Time::UNIX_EPOCH || last_ping_ts == Time::default())
        {
            self.check_membership_oprf_first_phase();
        } else {
            self.check_in();
        }
    }

    /// `CheckMembershipOprf`: `NOTREACHED` in the C++ 28-day use case.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED` ends the process.
    fn check_membership_oprf(&mut self) {
        unreachable!(
            "NOTREACHED: the 28-day-active use case does not override CheckMembershipOprf"
        );
    }

    /// `OnCheckMembershipOprfComplete`: `NOTREACHED` in the C++ 28-day use case.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED` ends the process.
    fn on_check_membership_oprf_complete(&mut self, _response_body: Option<Vec<u8>>) {
        unreachable!(
            "NOTREACHED: the 28-day-active use case does not override OnCheckMembershipOprfComplete"
        );
    }

    /// `CheckMembershipQuery`: `NOTREACHED` in the C++ 28-day use case.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED` ends the process.
    fn check_membership_query(&mut self, _oprf_response: &PrivateMembershipRlweOprfResponse) {
        unreachable!(
            "NOTREACHED: the 28-day-active use case does not override CheckMembershipQuery"
        );
    }

    /// `OnCheckMembershipQueryComplete`: `NOTREACHED` in the C++ 28-day use case.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED` ends the process.
    fn on_check_membership_query_complete(&mut self, _response_body: Option<Vec<u8>>) {
        unreachable!(
            "NOTREACHED: the 28-day-active use case does not override OnCheckMembershipQueryComplete"
        );
    }

    /// `CheckIn`: builds the import request and sends it.
    fn check_in(&mut self) {
        // LOG(ERROR): failed to create the import request body.
        let Some(import_request) = self.generate_import_request_body() else {
            self.finish();
            return;
        };

        let body = import_request.encode();
        let resource_request =
            generate_resource_request(&get_import_request_url(), self.services.api_keys);
        let annotation = self.get_check_in_traffic_tag();
        self.start_request(
            resource_request,
            annotation,
            body,
            get_import_request_timeout(),
            PendingRequest::CheckIn(Box::new(import_request)),
        );
    }

    /// `OnCheckInComplete`: `NOTREACHED` in the C++ 28-day use case, which uses
    /// `OnCheckInCompleteCustom`.
    ///
    /// # Panics
    ///
    /// Always panics, as the C++ `NOTREACHED` ends the process.
    fn on_check_in_complete(&mut self, _response_body: Option<Vec<u8>>) {
        unreachable!("NOTREACHED: the 28-day-active use case does not override OnCheckInComplete");
    }

    /// `GetLastPingTimestamp`.
    fn get_last_ping_timestamp(&mut self) -> Time {
        self.local_state()
            .get_time(DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP)
    }

    /// `SetLastPingTimestamp`.
    fn set_last_ping_timestamp(&mut self, ts: Time) {
        self.local_state()
            .set_time(DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP, ts);
    }

    /// `GetPsmIdentifiersToQuery`: the first phase identifiers.
    fn get_psm_identifiers_to_query(&mut self) -> Vec<RlwePlaintextId> {
        self.get_psm_identifiers_to_query_phase_one()
    }

    /// `GenerateImportRequestBody`.
    fn generate_import_request_body(&mut self) -> Option<FresnelImportDataRequest> {
        let metadata = self.import_device_metadata();
        let last_ping_ts = self.get_last_ping_timestamp();
        let params = self.params;
        generate_import_request_body(
            self.services.primitives,
            params.get_high_entropy_seed(),
            params.get_active_ts(),
            last_ping_ts,
            &metadata,
        )
    }

    fn get_params(&self) -> &UseCaseParameters<'a, L> {
        self.params
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    /// 2023-08-01 12:00:00 UTC as a Time.
    fn noon_utc(day: i64) -> Time {
        // 2023-08-01 is 19570 days after the Unix epoch.
        Time::UNIX_EPOCH + TimeDelta::from_days(19_570 + day) + TimeDelta::from_secs(12 * 3600)
    }

    fn cache_with(entries: &[(Time, bool)]) -> Dict {
        entries
            .iter()
            .map(|(day, value)| (window_id(*day), Value::Bool(*value)))
            .collect()
    }

    fn metadata() -> ImportDeviceMetadata {
        ImportDeviceMetadata {
            chrome_milestone: "116".to_owned(),
            hardware_id: "HW".to_owned(),
            chromeos_channel: Channel(1),
            market_segment: MarketSegment(0),
        }
    }

    #[test]
    fn utc_midnight_is_the_start_of_the_day() {
        let ts = noon_utc(0);
        let midnight = utc_midnight(ts);
        assert_eq!(window_id(midnight), "20230801");
        assert_eq!(midnight, Time::UNIX_EPOCH + TimeDelta::from_days(19_570));
        assert_eq!(utc_midnight(midnight), midnight);
    }

    #[test]
    fn ping_is_required_only_on_a_new_day() {
        let day0 = noon_utc(0);
        assert!(!is_device_ping_required(day0, day0));
        assert!(!is_device_ping_required(noon_utc(1), day0));
        assert!(is_device_ping_required(day0, noon_utc(1)));
        assert!(!is_device_ping_required(Time::UNIX_EPOCH, Time::UNIX_EPOCH));
    }

    #[test]
    fn filter_keeps_bool_entries_in_window() {
        let active = noon_utc(0);
        let mut cache = cache_with(&[(noon_utc(0), true), (noon_utc(27), false)]);
        cache.insert(window_id(noon_utc(-1)), Value::Bool(true));
        cache.insert(window_id(noon_utc(28)), Value::Bool(true));
        cache.insert(window_id(noon_utc(5)), Value::Int(3));
        let filtered = filter_actives_cache(&cache, active);
        let keys: Vec<&String> = filtered.keys().collect();
        assert_eq!(
            keys,
            vec![&window_id(noon_utc(0)), &window_id(noon_utc(27))]
        );
    }

    #[test]
    fn left_most_and_right_most_bounds() {
        let active = noon_utc(0);
        let empty = Dict::new();
        assert_eq!(
            find_left_most_known_membership(&empty, active),
            Time::UNIX_EPOCH
        );
        assert_eq!(
            find_right_most_known_non_membership(&empty, active),
            utc_midnight(noon_utc(27))
        );
        let cache = cache_with(&[
            (noon_utc(2), true),
            (noon_utc(9), true),
            (noon_utc(10), false),
            (noon_utc(20), false),
        ]);
        assert_eq!(
            find_left_most_known_membership(&cache, active),
            utc_midnight(noon_utc(9))
        );
        assert_eq!(
            find_right_most_known_non_membership(&cache, active),
            utc_midnight(noon_utc(10))
        );
    }

    #[test]
    fn first_phase_completes_with_a_known_edge_day() {
        let active = noon_utc(0);
        assert!(!is_first_phase_complete(&Dict::new(), active));
        assert!(is_first_phase_complete(
            &cache_with(&[(noon_utc(26), false)]),
            active
        ));
        assert!(is_first_phase_complete(
            &cache_with(&[(noon_utc(0), false)]),
            active
        ));
    }

    #[test]
    fn first_phase_queries_only_unknown_edge_days() {
        let active = noon_utc(0);
        let primitives = ReferencePrimitives;
        let ids = get_psm_identifiers_to_query_phase_one(
            &cache_with(&[(noon_utc(0), false)]),
            active,
            &primitives,
            "seed",
        );
        let windows: Vec<&str> = ids.iter().map(|id| id.non_sensitive_id.as_str()).collect();
        // Day 0 (20230801) is cached, so days 26 and 27 are queried.
        assert_eq!(windows, vec!["20230827", "20230828"]);
        assert!(ids.iter().all(|id| !id.sensitive_id.is_empty()));
    }

    #[test]
    fn first_phase_queries_nothing_without_seed() {
        let ids = get_psm_identifiers_to_query_phase_one(
            &Dict::new(),
            noon_utc(0),
            &ReferencePrimitives,
            "",
        );
        assert!(ids.is_empty());
    }

    #[test]
    fn second_phase_is_done_when_edges_are_known() {
        let active = noon_utc(0);
        assert!(is_second_phase_complete(
            &cache_with(&[(noon_utc(0), false)]),
            active
        ));
        assert!(is_second_phase_complete(
            &cache_with(&[(noon_utc(27), true)]),
            active
        ));
        let bounded = cache_with(&[(noon_utc(10), true), (noon_utc(11), false)]);
        assert!(is_second_phase_complete(&bounded, active));
        assert!(!is_second_phase_complete(&Dict::new(), active));
    }

    #[test]
    fn second_phase_queries_the_middle_day() {
        let active = noon_utc(0);
        let cache = cache_with(&[(noon_utc(2), true), (noon_utc(20), false)]);
        let ids =
            get_psm_identifiers_to_query_phase_two(&cache, active, &ReferencePrimitives, "seed");
        assert_eq!(ids.len(), 1);
        // Left is day 3, right is day 19: the middle is day 11.
        assert_eq!(ids[0].non_sensitive_id, "20230812");
    }

    #[test]
    fn second_phase_queries_nothing_for_crossed_bounds() {
        let active = noon_utc(0);
        let cache = cache_with(&[(noon_utc(5), true), (noon_utc(6), false)]);
        let ids =
            get_psm_identifiers_to_query_phase_two(&cache, active, &ReferencePrimitives, "seed");
        assert!(ids.is_empty());
    }

    #[test]
    fn import_body_covers_days_after_the_last_ping() {
        let active = noon_utc(0);
        let request = generate_import_request_body(
            &ReferencePrimitives,
            "seed",
            active,
            Time::UNIX_EPOCH,
            &metadata(),
        );
        let request = request.unwrap_or_default();
        assert_eq!(request.import_data.len(), ROLLING_WINDOW_SIZE as usize);
        assert_eq!(request.use_case, Some(PSM_USE_CASE));
        assert_eq!(
            request.import_data[0].window_identifier.as_deref(),
            Some("20230801")
        );
        assert_eq!(
            request.import_data[27].window_identifier.as_deref(),
            Some("20230828")
        );
        assert_eq!(request.import_data[0].is_pt_window_identifier, Some(true));
    }

    #[test]
    fn import_body_skips_days_already_reported() {
        let active = noon_utc(10);
        let last = noon_utc(5);
        let request =
            generate_import_request_body(&ReferencePrimitives, "seed", active, last, &metadata());
        let request = request.unwrap_or_default();
        // The last ping covered days 5 to 32. The new days are 33 to 37, from
        // 2023-09-03 on.
        assert_eq!(request.import_data.len(), 5);
        assert_eq!(
            request.import_data[0].window_identifier.as_deref(),
            Some("20230903")
        );
    }

    #[test]
    fn import_body_is_none_without_seed() {
        let request = generate_import_request_body(
            &ReferencePrimitives,
            "",
            noon_utc(0),
            Time::UNIX_EPOCH,
            &metadata(),
        );
        assert!(request.is_none());
    }
}

#[cfg(test)]
mod object_tests;
