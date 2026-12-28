// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the 28-day-active use case object, ported from
//! `twenty_eight_day_impl_unittest.cc`. The C++ fixture runs the object with a
//! `network::TestURLLoaderFactory` and a `StubPsmClientManagerDelegate`. Here the
//! requests are recorded by a stub sender, which the test answers with
//! [`TwentyEightDayImpl::complete_request`], and the PSM delegate is a stub.

use std::cell::RefCell;
use std::rc::Rc;

use ash_constants_s1::ash_features::DEVICE_ACTIVE_CLIENT28_DAY_ACTIVE_CHECK_MEMBERSHIP;
use chromeos_ash_s12::machine_statistics::MachineStatistics;
use chromeos_ash_s21::network_utils::{
    get_import_request_url, get_oprf_request_url, get_query_request_url,
};
use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::{
    Delegate, PsmClientLibrary, PsmClientManager,
};
use chromeos_ash_s5::report::device_metrics::use_case::use_case::{
    ChromeDeviceMetadataParameters, UseCase, UseCaseParameters,
};
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::{
    FresnelPsmRlweOprfResponse, FresnelPsmRlweQueryResponse, MarketSegment,
};
use chromium_proto::third_party::private_membership::src::private_membership::MembershipResponse;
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
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::google_api_keys::{ApiKeyCache, OAuth2Client};
use net_base_s2::net_error_list::{ERR_HTTP_RESPONSE_CODE_FAILURE, OK};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use super::*;

/// `utils::kFakeHighEntropySeed`.
const FAKE_HIGH_ENTROPY_SEED: &str =
    "XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX";

/// `utils::kFakeTimeNowString`, "2023-01-01 00:00:00 GMT": 19358 days after the Unix epoch.
fn fake_time_now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(19_358)
}

/// The PSM client of the tests. The stub delegate makes it.
#[derive(Debug)]
struct FakeClient;

/// The error of the stub PSM library. The tests do not fail in the PSM calls.
#[derive(Debug)]
struct FakeError;

/// The PSM client library of the tests.
struct FakeLibrary;

impl PsmClientLibrary for FakeLibrary {
    type Client = FakeClient;
    type Error = FakeError;
}

/// `StubPsmClientManagerDelegate`: the requests and responses the test sets.
#[derive(Default)]
struct PsmStub {
    oprf_request: PrivateMembershipRlweOprfRequest,
    query_request: PrivateMembershipRlweQueryRequest,
    membership_responses: RlweMembershipResponses,
}

struct StubDelegate {
    client: Option<FakeClient>,
    stub: Rc<RefCell<PsmStub>>,
}

impl Delegate<FakeLibrary> for StubDelegate {
    fn set_psm_rlwe_client(&mut self, _use_case: RlweUseCase, _plaintext_ids: &[RlwePlaintextId]) {
        self.client = Some(FakeClient);
    }

    fn get_psm_rlwe_client(&self) -> Option<&FakeClient> {
        self.client.as_ref()
    }

    fn create(
        &mut self,
        _use_case: RlweUseCase,
        _plaintext_ids: &[RlwePlaintextId],
    ) -> Result<Box<FakeClient>, FakeError> {
        Err(FakeError)
    }

    fn create_for_testing(
        &mut self,
        _use_case: RlweUseCase,
        _plaintext_ids: &[RlwePlaintextId],
        _ec_cipher_key: &[u8],
        _seed: &[u8],
    ) -> Result<Box<FakeClient>, FakeError> {
        Err(FakeError)
    }

    fn create_oprf_request(&mut self) -> Result<PrivateMembershipRlweOprfRequest, FakeError> {
        Ok(self.stub.borrow().oprf_request.clone())
    }

    fn create_query_request(
        &mut self,
        _oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, FakeError> {
        Ok(self.stub.borrow().query_request.clone())
    }

    fn process_query_response(
        &mut self,
        _query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, FakeError> {
        Ok(self.stub.borrow().membership_responses.clone())
    }
}

/// The requests that were sent, and the net error that the next response reports.
#[derive(Default)]
struct NetStub {
    next_net_error: i32,
    last_url: String,
    requests: usize,
}

/// Records each request that the use case sends.
struct StubSender(Rc<RefCell<NetStub>>);

/// The loader of a request. Its net error is the one of the next response.
struct StubLoader(Rc<RefCell<NetStub>>);

impl RequestSender for StubSender {
    fn send(
        &mut self,
        request: FresnelRequest,
        _url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    ) -> Box<dyn UrlLoader> {
        {
            let mut net = self.0.borrow_mut();
            net.last_url =
                String::from_utf8_lossy(request.resource_request.url.spec()).into_owned();
            net.requests += 1;
        }
        Box::new(StubLoader(self.0.clone()))
    }
}

impl UrlLoader for StubLoader {
    fn net_error(&self) -> i32 {
        self.0.borrow().next_net_error
    }
}

/// The Chrome version of the tests.
struct StubVersion;

impl BaseVersionInfo for StubVersion {
    fn version_number(&self) -> String {
        "120.0.0.0".to_owned()
    }

    fn major_version_number(&self) -> String {
        "120".to_owned()
    }
}

/// `FakeStatisticsProvider`: the hardware class of the tests.
struct StubStatistics;

impl MachineStatistics for StubStatistics {
    fn get_machine_statistic(&self, _name: &str) -> Option<&str> {
        Some("FAKE HARDWARE CLASS")
    }
}

/// The API keys of the tests. The keys of the build are not in this tree.
struct StubApiKeys;

impl ApiKeyCache for StubApiKeys {
    fn has_api_key_configured(&self) -> bool {
        true
    }
    fn api_key(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_non_stable(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_remoting(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_soda(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_partial_translate(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_sharing(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_read_aloud(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_fresnel(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_boca(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_cros_system_geo(&self) -> &str {
        "fake-api-key"
    }
    fn api_key_cros_chrome_geo(&self) -> &str {
        "fake-api-key"
    }
    fn cdm_server_certificate(&self) -> &str {
        ""
    }
    fn metrics_key(&self) -> &str {
        ""
    }
    fn has_oauth_client_configured(&self) -> bool {
        false
    }
    fn get_client_id(&self, _client: OAuth2Client) -> &str {
        ""
    }
    fn get_client_secret(&self, _client: OAuth2Client) -> &str {
        ""
    }
    fn is_google_chrome_api_key_used(&self) -> bool {
        false
    }
    fn set_api_key(&mut self, _api_key: &str) {}
    fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}
    fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}
}

/// `ReportController::RegisterPrefs`, for the two prefs of this use case. The time
/// pref is registered with the Unix epoch, and it is stored as microseconds since the
/// Windows epoch in a string. The dictionary pref has an empty default.
fn register_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        DEVICE_ACTIVE_LAST_KNOWN_28DAY_ACTIVE_PING_TIMESTAMP,
        Value::String(Time::UNIX_EPOCH.since_origin().in_micros().to_string()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Time,
    );
    registry.register_preference(
        DEVICE_ACTIVE_28DAY_ACTIVE_PING_CACHE,
        Value::Dict(Dict::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// The local state of the tests, with the prefs registered.
fn make_local_state() -> Rc<PrefService> {
    let registry = PrefRegistry::new();
    register_prefs(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(Rc::new(registry))
}

/// The stubs of the use case, which the object borrows.
struct Parts {
    psm: PsmClientManager<FakeLibrary>,
    psm_stub: Rc<RefCell<PsmStub>>,
    net: Rc<RefCell<NetStub>>,
    sender: StubSender,
    primitives: ReferencePrimitives,
    features: FeatureList,
    histograms: Histograms,
    version: StubVersion,
    statistics: StubStatistics,
    api_keys: StubApiKeys,
}

impl Parts {
    /// `check_membership` is the feature `DeviceActiveClient28DayActiveCheckMembership`.
    fn new(check_membership: bool) -> Self {
        let psm_stub = Rc::new(RefCell::new(PsmStub::default()));
        let delegate = StubDelegate {
            client: None,
            stub: psm_stub.clone(),
        };
        let mut features = FeatureList::default();
        features.set_enabled(
            &DEVICE_ACTIVE_CLIENT28_DAY_ACTIVE_CHECK_MEMBERSHIP,
            check_membership,
        );
        let net = Rc::new(RefCell::new(NetStub::default()));
        Self {
            psm: PsmClientManager::new(Box::new(delegate)),
            psm_stub,
            sender: StubSender(net.clone()),
            net,
            primitives: ReferencePrimitives,
            features,
            histograms: Histograms::default(),
            version: StubVersion,
            statistics: StubStatistics,
            api_keys: StubApiKeys,
        }
    }
}

/// `kFakeChromeParameters` of the fixture: stable, consumer.
fn chrome_parameters() -> ChromeDeviceMetadataParameters {
    ChromeDeviceMetadataParameters {
        chrome_channel: components_variations_s2::channel::Channel::Stable,
        market_segment: MarketSegment::MARKET_SEGMENT_CONSUMER,
        last_powerwash_week: String::new(),
    }
}

/// The parameters of the use case, with the local state.
fn make_params(local_state: &PrefService, active_ts: Time) -> UseCaseParameters<'_, FakeLibrary> {
    UseCaseParameters::new(
        active_ts,
        chrome_parameters(),
        None,
        FAKE_HIGH_ENTROPY_SEED,
        Some(local_state),
        None,
    )
}

/// The use case, with the stubs of `parts`.
fn make_object<'a>(
    params: &'a UseCaseParameters<'a, FakeLibrary>,
    parts: &'a mut Parts,
) -> TwentyEightDayImpl<'a, FakeLibrary> {
    TwentyEightDayImpl::new(
        params,
        Services {
            psm_client: &mut parts.psm,
            requests: &mut parts.sender,
            primitives: &parts.primitives,
            features: &parts.features,
            histograms: &parts.histograms,
            version: &parts.version,
            statistics: &parts.statistics,
            api_keys: &parts.api_keys,
        },
    )
}

/// `SimulateResponseForPendingRequest` and `RunUntilIdle`: the response to the
/// request in progress. A status outside 2xx is a net error, and then the body is
/// not delivered, as `SimpleURLLoader` does.
fn simulate_response(
    obj: &mut TwentyEightDayImpl<'_, FakeLibrary>,
    net: &Rc<RefCell<NetStub>>,
    expected_url: &str,
    body: &[u8],
    status: u16,
) {
    assert_eq!(net.borrow().last_url, expected_url);
    let succeeded = (200..300).contains(&status);
    net.borrow_mut().next_net_error = if succeeded {
        OK
    } else {
        ERR_HTTP_RESPONSE_CODE_FAILURE
    };
    obj.complete_request(succeeded.then(|| body.to_vec()));
}

fn oprf_url() -> String {
    String::from_utf8_lossy(get_oprf_request_url().spec()).into_owned()
}

fn query_url() -> String {
    String::from_utf8_lossy(get_query_request_url().spec()).into_owned()
}

fn import_url() -> String {
    String::from_utf8_lossy(get_import_request_url().spec()).into_owned()
}

/// `GetFresnelOprfResponse`: a well-formed OPRF response with an empty response.
fn fresnel_oprf_response() -> Vec<u8> {
    FresnelPsmRlweOprfResponse {
        rlwe_oprf_response: Some(PrivateMembershipRlweOprfResponse::default()),
        ..Default::default()
    }
    .encode()
}

/// `GetFresnelQueryResponse`: a well-formed query response with an empty response.
fn fresnel_query_response() -> Vec<u8> {
    FresnelPsmRlweQueryResponse {
        rlwe_query_response: Some(PrivateMembershipRlweQueryResponse::default()),
        ..Default::default()
    }
    .encode()
}

/// `GetStubMembershipResponseEntry`: the membership of the window id `date`.
fn stub_membership_entry(
    primitives: &dyn Primitives,
    is_positive: bool,
    date: &str,
) -> RlweMembershipResponses_MembershipResponseEntry {
    let mut plaintext_id = psm_identifier(primitives, FAKE_HIGH_ENTROPY_SEED, date)
        .expect("the seed and the window id are not empty");
    plaintext_id.non_sensitive_id = date.to_owned();
    RlweMembershipResponses_MembershipResponseEntry {
        plaintext_id: Some(plaintext_id),
        membership_response: Some(MembershipResponse {
            is_member: is_positive,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `GetMembershipResponses`: one entry per query id, with the membership of `members`.
fn membership_responses(
    primitives: &dyn Primitives,
    members: &[bool],
    query_ids: &[RlwePlaintextId],
) -> RlweMembershipResponses {
    let membership_responses = members
        .iter()
        .zip(query_ids)
        .map(|(is_positive, query_id)| {
            stub_membership_entry(primitives, *is_positive, &query_id.non_sensitive_id)
        })
        .collect();
    RlweMembershipResponses {
        membership_responses,
        ..Default::default()
    }
}

/// `TwentyEightDayImplDirectCheckIn::QueryFeatureFlagDisabled`.
#[test]
fn direct_check_in_query_feature_flag_disabled() {
    let parts = Parts::new(false);
    assert!(!parts
        .features
        .is_enabled(&DEVICE_ACTIVE_CLIENT28_DAY_ACTIVE_CHECK_MEMBERSHIP));
}

/// `TwentyEightDayImplDirectCheckIn::GracefullyHandleImportResponseFailure`.
#[test]
fn direct_check_in_gracefully_handle_import_response_failure() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(false);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));

    // Set invalid import response body.
    simulate_response(&mut obj, &net, &import_url(), &[], 408);

    // Not updated since PSM flow failed.
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);
}

/// The window ids of the import request that `obj` generates now.
fn import_window_ids(obj: &mut TwentyEightDayImpl<'_, FakeLibrary>) -> Vec<String> {
    let request = obj
        .generate_import_request_body()
        .expect("the import request is made");
    request
        .import_data
        .iter()
        .filter_map(|data| data.window_identifier.clone())
        .collect()
}

/// `TwentyEightDayImplDirectCheckIn::ReportAgainAfterOneDay`.
#[test]
fn direct_check_in_report_again_after_one_day() {
    let local_state = make_local_state();
    let ts = fake_time_now();
    let params = make_params(&local_state, ts);
    let mut parts = Parts::new(false);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    // Set last ping ts to be 1 day before the current fake time.
    obj.set_last_ping_timestamp(ts - TimeDelta::from_days(1));

    obj.run(Box::new(|| {}));

    // Validate import request data that will be sent.
    assert_eq!(import_window_ids(&mut obj), ["20230128"]);

    // Return well formed response bodies for the pending network requests.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);

    assert_eq!(obj.get_last_ping_timestamp(), ts);
}

/// `TwentyEightDayImplDirectCheckIn::ReportAgainAfterOneWeek`.
#[test]
fn direct_check_in_report_again_after_one_week() {
    let local_state = make_local_state();
    let ts = fake_time_now();
    let params = make_params(&local_state, ts);
    let mut parts = Parts::new(false);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    // Set last ping ts to be 7 days before the current fake time.
    obj.set_last_ping_timestamp(ts - TimeDelta::from_days(7));

    obj.run(Box::new(|| {}));

    // Validate import request data that will be sent.
    let window_ids = import_window_ids(&mut obj);
    assert_eq!(window_ids.len(), 7);
    assert_eq!(window_ids.first().map(String::as_str), Some("20230122"));
    assert_eq!(window_ids.last().map(String::as_str), Some("20230128"));

    // Return well formed response bodies for the pending network requests.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);

    assert_eq!(obj.get_last_ping_timestamp(), ts);
}

/// `TwentyEightDayImplDirectCheckIn::ReportAgainAfterOneMonth`.
#[test]
fn direct_check_in_report_again_after_one_month() {
    let local_state = make_local_state();
    let ts = fake_time_now();
    let params = make_params(&local_state, ts);
    let mut parts = Parts::new(false);
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    // Set last ping ts to be 1 month before the current fake time.
    obj.set_last_ping_timestamp(ts - TimeDelta::from_days(31));

    obj.run(Box::new(|| {}));

    // Validate import request data that will be sent.
    let window_ids = import_window_ids(&mut obj);
    assert_eq!(window_ids.len(), 28);
    assert_eq!(window_ids.first().map(String::as_str), Some("20230101"));
    assert_eq!(window_ids.last().map(String::as_str), Some("20230128"));

    // Return well formed response bodies for the pending network requests.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);

    assert_eq!(obj.get_last_ping_timestamp(), ts);
}

/// `TwentyEightDayImplDirectCheckMembership::QueryFeatureFlagEnabled`.
#[test]
fn direct_check_membership_query_feature_flag_enabled() {
    let parts = Parts::new(true);
    assert!(parts
        .features
        .is_enabled(&DEVICE_ACTIVE_CLIENT28_DAY_ACTIVE_CHECK_MEMBERSHIP));
}

/// `TwentyEightDayImplDirectCheckMembership::BrandNewDeviceFlow`: the first phase
/// finds day 0 positive, then the second phase searches the days between day 1 and
/// day 26 until the leftmost member and the rightmost non-member are next to each other.
#[test]
fn direct_check_membership_brand_new_device_flow() {
    let local_state = make_local_state();
    let ts = fake_time_now();
    let params = make_params(&local_state, ts);
    let mut parts = Parts::new(true);
    let psm_stub = parts.psm_stub.clone();
    let net = parts.net.clone();
    // The stub responses are made with primitives of the test, as the C++ does.
    let primitives = ReferencePrimitives;
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));

    // Stub the first phase of check membership: the OPRF, then the query.
    simulate_response(&mut obj, &net, &oprf_url(), &fresnel_oprf_response(), 200);
    let query_ids = obj.get_psm_identifiers_to_query_phase_one();
    assert_eq!(
        query_ids.len(),
        3,
        "First Phase Query should look for 3 ids."
    );
    psm_stub.borrow_mut().membership_responses = membership_responses(
        &primitives,
        // kFirstPhasePositiveNegativeNegative: [T, F, F]
        &[true, false, false],
        &query_ids,
    );
    simulate_response(&mut obj, &net, &query_url(), &fresnel_query_response(), 200);
    assert!(obj.is_first_phase_complete());

    // Stub the second phase of check membership, four times.
    for _ in 0..4 {
        simulate_response(&mut obj, &net, &oprf_url(), &fresnel_oprf_response(), 200);
        let query_ids = obj.get_psm_identifiers_to_query_phase_two();
        assert_eq!(
            query_ids.len(),
            1,
            "Second Phase Query should look for 1 id."
        );
        psm_stub.borrow_mut().membership_responses = membership_responses(
            &primitives,
            // kSecondPhaseNegative: [F]
            &[false],
            &query_ids,
        );
        simulate_response(&mut obj, &net, &query_url(), &fresnel_query_response(), 200);
    }
    assert!(obj.is_second_phase_complete());

    // Stub import data for Check-In.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);
    assert_eq!(obj.get_last_ping_timestamp(), fake_time_now());
}

/// `MemoryPrefStore`: a user pref store that keeps its values in memory. It is
/// always loaded, as the test store of `components_prefs_s2` is.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        // Only a value that was there is a change, as in the C++ stores.
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// `TwentyEightDayImpl::GetWeakPtr`: the weak pointer is alive while the object is,
/// and it is not alive when the object is dropped, as `base::WeakPtr::get()` is null.
#[test]
fn weak_pointer_is_alive_until_the_object_is_dropped() {
    assert!(!TwentyEightDayImplWeakPtr::default().is_alive());

    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new(false);
    let obj = make_object(&params, &mut parts);
    let weak = obj.get_weak_ptr();
    let copy = weak.clone();
    assert!(weak.is_alive());
    assert!(copy.is_alive());

    drop(obj);
    assert!(!weak.is_alive());
    assert!(!copy.is_alive());
}
