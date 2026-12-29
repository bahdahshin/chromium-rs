// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `observation_impl`, ported from `observation_impl_unittest.cc`.
//! The fixture of the C++ test is replaced by the local state and the services
//! that the tests build here: a recording request sender and the PSM stub.

use std::cell::RefCell;
use std::rc::Rc;

use ash_constants_s1::ash_features::{
    DEVICE_ACTIVE_CLIENT_CHURN_OBSERVATION_CHECK_MEMBERSHIP,
    DEVICE_ACTIVE_CLIENT_CHURN_OBSERVATION_NEW_DEVICE_METADATA,
};
use chromeos_ash_s12::machine_statistics::{
    MachineStatistics, ACTIVATE_DATE_KEY, HARDWARE_CLASS_KEY,
};
use chromeos_ash_s21::network_utils::get_import_request_url;
use chromeos_ash_s22::twenty_eight_day_impl::{FresnelRequest, RequestSender, Services, UrlLoader};
use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::{
    Delegate, PsmClientLibrary, PsmClientManager,
};
use chromeos_ash_s5::report::device_metrics::use_case::use_case::{
    ChromeDeviceMetadataParameters, UseCase, UseCaseParameters,
};
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::MarketSegment;
use chromium_proto::third_party::private_membership::src::private_membership::MembershipResponse;
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfRequest, PrivateMembershipRlweOprfResponse,
    PrivateMembershipRlweQueryRequest, PrivateMembershipRlweQueryResponse, RlweMembershipResponses,
    RlweMembershipResponses_MembershipResponseEntry, RlwePlaintextId, RlweUseCase,
};
use components_feature_engagement_s1::version_info_with_user_agent::BaseVersionInfo;
use components_history_s1::fresnel_pref_names::{
    DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
    DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP,
    DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_variations_s2::channel::Channel;
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::google_api_keys::{ApiKeyCache, OAuth2Client};
use net_base_s2::net_error_list::{ERR_HTTP_RESPONSE_CODE_FAILURE, OK};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use super::*;
use crate::test_support::MemoryPrefStore;

/// `utils::kFakeHighEntropySeed`.
const FAKE_HIGH_ENTROPY_SEED: &str =
    "XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX";

/// `utils::kFakeTimeNowString`, "2023-01-01 00:00:00 GMT": 19358 days after the Unix epoch.
fn fake_time_now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(19_358)
}

/// The PSM client of the tests.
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

/// `StubPsmClientManagerDelegate`: a single membership response, positive when
/// `is_member` is set.
struct StubDelegate {
    client: Option<FakeClient>,
    is_member: bool,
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
        Ok(PrivateMembershipRlweOprfRequest::default())
    }

    fn create_query_request(
        &mut self,
        _oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, FakeError> {
        Ok(PrivateMembershipRlweQueryRequest::default())
    }

    fn process_query_response(
        &mut self,
        _query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, FakeError> {
        // GetMembershipResponses: a single membership response.
        Ok(RlweMembershipResponses {
            membership_responses: vec![RlweMembershipResponses_MembershipResponseEntry {
                membership_response: Some(MembershipResponse {
                    is_member: self.is_member,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        })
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

/// `FakeStatisticsProvider` of the tests: the hardware class is set, and the
/// activate date is set only where a test sets it.
struct FakeStatistics {
    activate_date: Option<String>,
}

impl MachineStatistics for FakeStatistics {
    fn get_machine_statistic(&self, name: &str) -> Option<&str> {
        match name {
            HARDWARE_CLASS_KEY => Some("FAKE HARDWARE CLASS"),
            ACTIVATE_DATE_KEY => self.activate_date.as_deref(),
            _ => None,
        }
    }
}

impl BaseVersionInfo for StubVersion {
    fn version_number(&self) -> String {
        "120.0.0.0".to_owned()
    }

    fn major_version_number(&self) -> String {
        "120".to_owned()
    }
}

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

/// The Chrome version of the tests.
struct StubVersion;

/// The API keys of the tests. The keys of the build are not in this tree.
struct StubApiKeys;

/// `StubVersion`: the version of the tests is only used for the milestone.
impl StubVersion {
    fn new() -> Self {
        Self
    }
}

/// The API keys of the tests. The keys of the build are not in this tree.
fn stub_api_keys() -> StubApiKeys {
    StubApiKeys
}

/// The local state of the tests, with the prefs registered.
fn make_local_state() -> Rc<PrefService> {
    let registry = PrefRegistry::new();
    register_prefs(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(Rc::new(registry))
}

/// The prefs of the observation use case and of the cohort use case that it reads.
fn register_prefs(registry: &PrefRegistry) {
    for name in [
        DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
        DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP,
    ] {
        registry.register_preference(
            name,
            Value::String(Time::UNIX_EPOCH.since_origin().in_micros().to_string()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
    }
    registry.register_preference(
        DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    for name in [
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
    ] {
        registry.register_preference(
            name,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
    }
}

/// The services of the tests, which record the requests in `net`.
struct Parts {
    psm: PsmClientManager<FakeLibrary>,
    net: Rc<RefCell<NetStub>>,
    sender: StubSender,
    primitives: ReferencePrimitives,
    features: FeatureList,
    histograms: Histograms,
    version: StubVersion,
    statistics: FakeStatistics,
    api_keys: StubApiKeys,
}

impl Parts {
    fn new() -> Self {
        let net = Rc::new(RefCell::new(NetStub::default()));
        Self {
            // GetMembershipResponses of the C++ fixture: a single positive membership.
            psm: PsmClientManager::new(Box::new(StubDelegate {
                client: None,
                is_member: true,
            })),
            sender: StubSender(net.clone()),
            net,
            primitives: ReferencePrimitives,
            features: FeatureList::default(),
            histograms: Histograms::default(),
            version: StubVersion::new(),
            statistics: FakeStatistics {
                activate_date: None,
            },
            api_keys: stub_api_keys(),
        }
    }
}

/// `kFakeChromeParameters`: stable, consumer.
fn chrome_parameters() -> ChromeDeviceMetadataParameters {
    ChromeDeviceMetadataParameters {
        chrome_channel: Channel::Stable,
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
) -> ObservationImpl<'a, FakeLibrary> {
    ObservationImpl::new(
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

/// The URL of the import request, as the request sender records it.
fn import_url() -> String {
    String::from_utf8_lossy(get_import_request_url().spec()).into_owned()
}

/// `SimulateImportResponse` and `RunUntilIdle`: the response to the request in
/// progress. A status outside 2xx is a net error, and then the body is not
/// delivered, as `SimpleURLLoader` does.
fn simulate_response(
    obj: &mut ObservationImpl<'_, FakeLibrary>,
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

/// Sets the cohort ping timestamp and the active status, as a successful cohort
/// ping of the device does.
fn set_cohort_ping(local_state: &PrefService, ts: Time, active_status: i32) {
    local_state.set_time(DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP, ts);
    local_state.set_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS, active_status);
}

fn observation_ping(local_state: &PrefService) -> Time {
    local_state.get_time(DEVICE_ACTIVE_CHURN_OBSERVATION_MONTHLY_PING_TIMESTAMP)
}

fn is_period_reported(local_state: &PrefService, period: usize) -> bool {
    let names = [
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
    ];
    local_state.get_boolean(names[period])
}

#[test]
fn query_feature_flag_disabled() {
    let parts = Parts::new();
    assert!(!parts
        .features
        .is_enabled(&DEVICE_ACTIVE_CLIENT_CHURN_OBSERVATION_CHECK_MEMBERSHIP));
}

#[test]
fn validate_brand_new_device_flow() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    assert_eq!(observation_ping(&local_state), Time::UNIX_EPOCH);

    // Observation import will only go through if cohort imported successfully.
    // Setup initial value to be last active in Jan-2023.
    // Value represents device was active each of the 18 months prior.
    // Represents binary: 0100010100 111111111111111111
    let cur_ts = fake_time_now();
    set_cohort_ping(&local_state, cur_ts, 72613887);

    let mut parts = Parts::new();
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    obj.run(Box::new(|| {}));

    // Return well formed response bodies for the pending network requests.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);

    assert_eq!(observation_ping(&local_state), cur_ts);
    assert!(is_period_reported(&local_state, 0));
    assert!(is_period_reported(&local_state, 1));
    assert!(is_period_reported(&local_state, 2));
}

#[test]
fn validate_brand_new_device_flow_with_failed_cohort() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    assert_eq!(observation_ping(&local_state), Time::UNIX_EPOCH);

    // Simulate with default cohort local state values. This indicates cohort ping
    // was not sent successfully prior to reporting observation.
    assert_eq!(
        local_state.get_time(DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP),
        Time::UNIX_EPOCH
    );
    assert_eq!(
        local_state.get_integer(DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS),
        0
    );

    let mut parts = Parts::new();
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    obj.run(Box::new(|| {}));

    // The device does not ping, so no request is sent, and nothing is recorded.
    assert_eq!(net.borrow().requests, 0);
    assert_eq!(observation_ping(&local_state), Time::UNIX_EPOCH);
    assert!(!is_period_reported(&local_state, 0));
    assert!(!is_period_reported(&local_state, 1));
    assert!(!is_period_reported(&local_state, 2));
}

#[test]
fn gracefully_handle_import_response_failure() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    assert_eq!(observation_ping(&local_state), Time::UNIX_EPOCH);

    // Observation import will only go through if cohort imported successfully.
    // Setup initial value to be last active in Jan-2023.
    // Value represents device was active each of the 18 months prior.
    // Represents binary: 0100010100 111111111111111111
    let cur_ts = fake_time_now();
    set_cohort_ping(&local_state, cur_ts, 72613887);

    let mut parts = Parts::new();
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    obj.run(Box::new(|| {}));

    // Set invalid import response body.
    simulate_response(&mut obj, &net, &import_url(), &[], 408);

    // Not updated since the PSM import failed via. timeout.
    assert_eq!(observation_ping(&local_state), Time::UNIX_EPOCH);
    assert!(!is_period_reported(&local_state, 0));
    assert!(!is_period_reported(&local_state, 1));
    assert!(!is_period_reported(&local_state, 2));
}

#[test]
fn validate_random_active_status_history_with_successful_cohort_ping() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    assert_eq!(observation_ping(&local_state), Time::UNIX_EPOCH);

    // Observation import will only go through if cohort imported successfully.
    // Setup initial value to be last active in Jan-2023.
    // Value represents device was active each of the 18 months prior.
    // Represents binary: 0100010100 001010010010010101
    let cur_ts = fake_time_now();
    set_cohort_ping(&local_state, cur_ts, 72393877);

    let mut parts = Parts::new();
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    obj.run(Box::new(|| {}));

    // Return well formed response bodies for the pending network requests.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);

    assert_eq!(observation_ping(&local_state), cur_ts);
    assert!(is_period_reported(&local_state, 0));
    assert!(is_period_reported(&local_state, 1));
    assert!(is_period_reported(&local_state, 2));
}

#[test]
fn validate_new_device_churn_metadata() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    assert_eq!(observation_ping(&local_state), Time::UNIX_EPOCH);

    // Observation import will only go through if cohort imported successfully.
    // Setup initial value to be last active in Jan-2023.
    // Value represents device was active each of the 18 months prior.
    // Represents binary: 0100010100 001010010010010101
    let cur_ts = fake_time_now();
    set_cohort_ping(&local_state, cur_ts, 72393877);

    let mut parts = Parts::new();
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    obj.run(Box::new(|| {}));

    // Return well formed response bodies for the pending network requests.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);

    assert_eq!(observation_ping(&local_state), cur_ts);
    assert!(is_period_reported(&local_state, 0));
    assert!(is_period_reported(&local_state, 1));
    assert!(is_period_reported(&local_state, 2));
}

#[test]
fn generate_import_request_body_successful() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());

    // Observation import will only go through if cohort imported successfully.
    // Represents binary: 0100010100 001010010010010101
    set_cohort_ping(&local_state, fake_time_now(), 72393877);

    let mut parts = Parts::new();
    let mut obj = make_object(&params, &mut parts);
    let import_request = obj
        .generate_import_request_body_for_testing()
        .expect("the import request body is generated");
    assert_eq!(import_request.import_data.len(), 3);
}

#[test]
fn generate_import_request_body() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());

    // Observation import will only go through if cohort imported successfully.
    // Represents binary: 0100010100 001010010010010101
    set_cohort_ping(&local_state, fake_time_now(), 72393877);

    let mut parts = Parts::new();
    let mut obj = make_object(&params, &mut parts);

    // Every period is reported, so no period data is generated.
    for pref in [
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
    ] {
        local_state.set_boolean(pref, true);
    }
    let import_request = obj
        .generate_import_request_body_for_testing()
        .expect("the import request body is generated");
    assert_eq!(import_request.import_data.len(), 0);

    // Generates period 0 observation.
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
        false,
    );
    let import_request = obj
        .generate_import_request_body_for_testing()
        .expect("the import request body is generated");
    assert_eq!(import_request.import_data.len(), 1);

    // Generates period 0 and 1 observations.
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
        false,
    );
    let import_request = obj
        .generate_import_request_body_for_testing()
        .expect("the import request body is generated");
    assert_eq!(import_request.import_data.len(), 2);

    // Generates period 0, 1, and 2 observations.
    local_state.set_boolean(
        DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
        false,
    );
    let import_request = obj
        .generate_import_request_body_for_testing()
        .expect("the import request body is generated");
    assert_eq!(import_request.import_data.len(), 3);
}

#[test]
fn generate_observation_import_data() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());

    // Observation import will only go through if cohort imported successfully.
    // Represents binary: 0100010100 001010010010010101
    set_cohort_ping(&local_state, fake_time_now(), 72393877);

    let mut parts = Parts::new();
    let mut obj = make_object(&params, &mut parts);

    // Generates period 0, 1, and 2 observations.
    let import_request = obj
        .generate_import_request_body_for_testing()
        .expect("the import request body is generated");
    assert_eq!(import_request.import_data.len(), 3);

    // (period, monthly active, yearly active, first active week, last powerwash week)
    let test_cases = [
        (0, false, true, "UNKNOWN", "UNKNOWN"),
        (1, true, false, "UNKNOWN", "UNKNOWN"),
        (2, false, true, "UNKNOWN", "UNKNOWN"),
    ];

    // Validate observation import data.
    for (index, (period, monthly, yearly, first_active_week, last_powerwash_week)) in
        test_cases.into_iter().enumerate()
    {
        let obs_data = &import_request.import_data[index];
        assert!(
            obs_data.churn_observation_metadata.is_some(),
            "period {period}"
        );
        let metadata = obs_data.churn_observation_metadata();
        assert_eq!(metadata.monthly_active_status(), monthly, "period {period}");
        assert_eq!(metadata.yearly_active_status(), yearly, "period {period}");
        assert_eq!(
            metadata.first_active_week(),
            first_active_week,
            "period {period}"
        );
        assert_eq!(
            metadata.last_powerwash_week(),
            last_powerwash_week,
            "period {period}"
        );
    }
}

#[test]
fn observation_import_data_new_device_churn() {
    // Validate metadata when new device churn feature is enabled.
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());

    // Observation import will only go through if cohort imported successfully.
    // Represents binary: 0100010100 001010010010010101
    set_cohort_ping(&local_state, fake_time_now(), 72393877);

    let mut parts = Parts::new();
    parts.features.set_enabled(
        &DEVICE_ACTIVE_CLIENT_CHURN_OBSERVATION_NEW_DEVICE_METADATA,
        true,
    );

    // (activate date in the VPD, first active week of periods 0, 1 and 2)
    let test_cases = [
        ("2023-01", "2023-01", "2023-01", "2023-01"),
        ("2022-36", "2022-36", "2022-36", "2022-36"),
        // ActivateDate is > 4 months old.
        ("2022-35", "", "", ""),
        // ActivateDate is undefined.
        ("", "UNKNOWN", "UNKNOWN", "UNKNOWN"),
        // ActivateDate is incorrectly formatted.
        ("123-456", "UNKNOWN", "UNKNOWN", "UNKNOWN"),
    ];

    // Validate if new device churn metadata is attached in observation ping.
    for (
        activate_date_vpd,
        first_active_week_obs_0,
        first_active_week_obs_1,
        first_active_week_obs_2,
    ) in test_cases
    {
        // The activate date is read by `GenerateImportRequestBody`.
        parts.statistics = FakeStatistics {
            activate_date: Some(activate_date_vpd.to_owned()),
        };
        let mut obj = make_object(&params, &mut parts);

        // Method under test.
        let import_request = obj
            .generate_import_request_body_for_testing()
            .expect("the import request body is generated");
        assert_eq!(import_request.import_data.len(), 3, "{activate_date_vpd}");

        let expected = [
            first_active_week_obs_0,
            first_active_week_obs_1,
            first_active_week_obs_2,
        ];
        for (index, first_active_week) in expected.into_iter().enumerate() {
            let obs_data = &import_request.import_data[index];
            assert!(
                obs_data.churn_observation_metadata.is_some(),
                "{activate_date_vpd}"
            );
            assert_eq!(
                obs_data.churn_observation_metadata().first_active_week(),
                first_active_week,
                "{activate_date_vpd} period {index}"
            );
        }
    }
}
