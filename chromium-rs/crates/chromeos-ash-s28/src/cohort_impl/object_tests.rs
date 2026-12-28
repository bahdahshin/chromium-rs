// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the churn cohort use case object, ported from `cohort_impl_unittest.cc`.
//! The C++ fixture runs the object with a `network::TestURLLoaderFactory`. Here the
//! requests are recorded by a stub sender, which the test answers with
//! [`CohortImpl::complete_request`].

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s12::machine_statistics::{MachineStatistics, HARDWARE_CLASS_KEY};
use chromeos_ash_s21::network_utils::get_import_request_url;
use chromeos_ash_s22::twenty_eight_day_impl::{FresnelRequest, RequestSender, Services, UrlLoader};
use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::{
    Delegate, PsmClientLibrary, PsmClientManager,
};
use chromeos_ash_s5::report::device_metrics::use_case::use_case::{
    ChromeDeviceMetadataParameters, UseCaseParameters,
};
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};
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
    DEVICE_ACTIVE_LAST_KNOWN_CHURN_ACTIVE_STATUS,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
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
use components_variations_s2::channel::Channel;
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

/// `StubPsmClientManagerDelegate`: a positive membership response, as the fixture
/// sets it.
struct StubDelegate {
    client: Option<FakeClient>,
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
        // GetMembershipResponses: a single positive membership response.
        Ok(RlweMembershipResponses {
            membership_responses: vec![RlweMembershipResponses_MembershipResponseEntry {
                membership_response: Some(MembershipResponse {
                    is_member: true,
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

/// `FakeStatisticsProvider` of the fixture: the hardware class is set, and the
/// activate date is not, so the first active week is unknown.
struct StubStatistics;

impl MachineStatistics for StubStatistics {
    fn get_machine_statistic(&self, name: &str) -> Option<&str> {
        match name {
            HARDWARE_CLASS_KEY => Some("FAKE HARDWARE CLASS"),
            _ => None,
        }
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

/// `ReportController::RegisterPrefs`, for the prefs of this use case. The time
/// pref is registered with the Unix epoch, and it is stored as microseconds since the
/// Windows epoch in a string.
fn register_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
        Value::String(Time::UNIX_EPOCH.since_origin().in_micros().to_string()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Time,
    );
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
    fn new() -> Self {
        let net = Rc::new(RefCell::new(NetStub::default()));
        Self {
            psm: PsmClientManager::new(Box::new(StubDelegate { client: None })),
            sender: StubSender(net.clone()),
            net,
            primitives: ReferencePrimitives,
            features: FeatureList::default(),
            histograms: Histograms::default(),
            version: StubVersion,
            statistics: StubStatistics,
            api_keys: StubApiKeys,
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
) -> CohortImpl<'a, FakeLibrary> {
    CohortImpl::new(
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

/// `SimulateImportResponse` and `RunUntilIdle`: the response to the request in
/// progress. A status outside 2xx is a net error, and then the body is not
/// delivered, as `SimpleURLLoader` does.
fn simulate_response(
    obj: &mut CohortImpl<'_, FakeLibrary>,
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

fn import_url() -> String {
    String::from_utf8_lossy(get_import_request_url().spec()).into_owned()
}

/// `CohortImplDirectCheckInTest::QueryFeatureFlagDisabled`.
#[test]
fn query_feature_flag_is_disabled() {
    let parts = Parts::new();
    assert!(!parts.features.is_enabled(
        &ash_constants_s1::ash_features::DEVICE_ACTIVE_CLIENT_CHURN_COHORT_CHECK_MEMBERSHIP
    ));
}

/// `CohortImplDirectCheckInTest::ValidateBrandNewDeviceFlow`.
#[test]
fn validate_brand_new_device_flow() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new();
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));

    // Validate the import request body is generated as expected.
    // Active status 72351745 represents 0100010100 000000000000000001.
    let data = obj
        .generate_import_request_body()
        .expect("the import request body");
    assert_eq!(data.import_data.len(), 1);
    let import_data = &data.import_data[0];
    assert_eq!(import_data.window_identifier(), "202301");
    assert!(!import_data
        .churn_cohort_metadata()
        .is_first_active_in_cohort());
    assert_eq!(
        import_data.churn_cohort_metadata().active_status_value(),
        72_351_745
    );

    // Return a well formed response for the pending network request.
    simulate_response(&mut obj, &net, &import_url(), &[], 200);
    assert_eq!(obj.get_last_ping_timestamp(), fake_time_now());
}

/// `CohortImplDirectCheckInTest::GracefullyHandleImportResponseFailure`.
#[test]
fn gracefully_handle_import_response_failure() {
    let local_state = make_local_state();
    let params = make_params(&local_state, fake_time_now());
    let mut parts = Parts::new();
    let net = parts.net.clone();
    let mut obj = make_object(&params, &mut parts);
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);

    obj.run(Box::new(|| {}));

    // Set an invalid import response.
    simulate_response(&mut obj, &net, &import_url(), &[], 408);

    // Not updated since the import failed.
    assert_eq!(obj.get_last_ping_timestamp(), Time::UNIX_EPOCH);
}

/// The MemoryPrefStore of the tests: a user pref store that keeps its values in
/// memory. It is always loaded.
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
