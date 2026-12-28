// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of the device metrics use cases: the PSM client, the
//! network requests, the Chrome version, the machine statistics, the API keys and
//! the local state. Not a port of a C++ file.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s12::machine_statistics::{MachineStatistics, HARDWARE_CLASS_KEY};
use chromeos_ash_s22::twenty_eight_day_impl::{FresnelRequest, RequestSender, UrlLoader};
use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::{
    Delegate, PsmClientLibrary, PsmClientManager,
};
use chromeos_ash_s5::report::device_metrics::use_case::use_case::{
    ChromeDeviceMetadataParameters, UseCaseParameters,
};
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
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::PrefRegistry;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::google_api_keys::{ApiKeyCache, OAuth2Client};
use net_base_s2::net_error_list::{ERR_HTTP_RESPONSE_CODE_FAILURE, OK};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// `utils::kFakeHighEntropySeed`.
pub(crate) const FAKE_HIGH_ENTROPY_SEED: &str =
    "XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX";

/// `utils::kFakeTimeNowString`, "2023-01-01 00:00:00 GMT": 19358 days after the Unix epoch.
pub(crate) fn fake_time_now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_days(19_358)
}

/// The PSM client of the tests.
#[derive(Debug)]
pub(crate) struct FakeClient;

/// The error of the stub PSM library. The tests do not fail in the PSM calls.
#[derive(Debug)]
pub(crate) struct FakeError;

/// The PSM client library of the tests.
pub(crate) struct FakeLibrary;

impl PsmClientLibrary for FakeLibrary {
    type Client = FakeClient;
    type Error = FakeError;
}

/// `StubPsmClientManagerDelegate`: a single membership response, positive when
/// `is_member` is set.
pub(crate) struct StubDelegate {
    pub(crate) client: Option<FakeClient>,
    pub(crate) is_member: bool,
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
pub(crate) struct NetStub {
    pub(crate) next_net_error: i32,
    pub(crate) last_url: String,
    pub(crate) requests: usize,
}

/// Records each request that the use case sends.
pub(crate) struct StubSender(pub(crate) Rc<RefCell<NetStub>>);

/// The loader of a request. Its net error is the one of the next response.
pub(crate) struct StubLoader(pub(crate) Rc<RefCell<NetStub>>);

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
pub(crate) struct StubVersion;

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
pub(crate) struct StubStatistics;

impl MachineStatistics for StubStatistics {
    fn get_machine_statistic(&self, name: &str) -> Option<&str> {
        match name {
            HARDWARE_CLASS_KEY => Some("FAKE HARDWARE CLASS"),
            _ => None,
        }
    }
}

/// The API keys of the tests. The keys of the build are not in this tree.
pub(crate) struct StubApiKeys;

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

/// The MemoryPrefStore of the tests: a user pref store that keeps its values in
/// memory. It is always loaded.
#[derive(Default)]
pub(crate) struct MemoryPrefStore {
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

/// `kFakeChromeParameters`: stable, consumer.
pub(crate) fn chrome_parameters() -> ChromeDeviceMetadataParameters {
    ChromeDeviceMetadataParameters {
        chrome_channel: Channel::Stable,
        market_segment: MarketSegment::MARKET_SEGMENT_CONSUMER,
        last_powerwash_week: String::new(),
    }
}

/// The parameters of the use case, with the local state.
pub(crate) fn make_params(
    local_state: &PrefService,
    active_ts: Time,
) -> UseCaseParameters<'_, FakeLibrary> {
    UseCaseParameters::new(
        active_ts,
        chrome_parameters(),
        None,
        FAKE_HIGH_ENTROPY_SEED,
        Some(local_state),
        None,
    )
}

/// The local state of the tests: the prefs that `register` registers, in an
/// in-memory user store.
pub(crate) fn make_local_state(register: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
    let registry = PrefRegistry::new();
    register(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(Rc::new(registry))
}

/// The PSM client manager of the tests, with a single membership response.
pub(crate) fn make_psm(is_member: bool) -> PsmClientManager<FakeLibrary> {
    PsmClientManager::new(Box::new(StubDelegate {
        client: None,
        is_member,
    }))
}

/// `SimulateResponseForPendingRequest`: the net error of the next response for the
/// request of `expected_url`. A status outside 2xx is a net error, and then the
/// body is not delivered, as `SimpleURLLoader` does. Returns the body to deliver.
pub(crate) fn respond(
    net: &Rc<RefCell<NetStub>>,
    expected_url: &str,
    body: &[u8],
    status: u16,
) -> Option<Vec<u8>> {
    assert_eq!(net.borrow().last_url, expected_url);
    let succeeded = (200..300).contains(&status);
    net.borrow_mut().next_net_error = if succeeded {
        OK
    } else {
        ERR_HTTP_RESPONSE_CODE_FAILURE
    };
    succeeded.then(|| body.to_vec())
}

/// The encoded OPRF response of a well formed PSM response, with an empty response.
pub(crate) fn fresnel_oprf_response() -> Vec<u8> {
    FresnelPsmRlweOprfResponse {
        rlwe_oprf_response: Some(PrivateMembershipRlweOprfResponse::default()),
        ..Default::default()
    }
    .encode()
}

/// The encoded query response of a well formed PSM response, with an empty response.
pub(crate) fn fresnel_query_response() -> Vec<u8> {
    FresnelPsmRlweQueryResponse {
        rlwe_query_response: Some(PrivateMembershipRlweQueryResponse::default()),
        ..Default::default()
    }
    .encode()
}
