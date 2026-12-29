// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/churn/cohort_impl.{h,cc}`.
//!
//! [`CohortImpl`] is the monthly churn cohort use case. The requests and their
//! responses are the same as in the 28-day-active use case, so the request
//! sender, the PSM client manager and the services are the traits and the
//! struct of `chromeos_ash_s22::twenty_eight_day_impl`. The C++ object runs its
//! requests through callbacks. Here the caller starts the use case with
//! [`UseCase::run`], and hands each response to [`CohortImpl::complete_request`].

use std::rc::{Rc, Weak};

use ash_constants_s1::ash_features::DEVICE_ACTIVE_CLIENT_CHURN_COHORT_CHECK_MEMBERSHIP;
use chromeos_ash_s12::device_metadata_utils::{
    get_chrome_channel, get_chrome_milestone, get_full_hardware_class,
};
use chromeos_ash_s12::time_utils::{get_first_active_week, time_to_yyyymm_string};
use chromeos_ash_s21::network_utils::{
    generate_resource_request, get_import_request_timeout, get_import_request_url,
    get_max_fresnel_response_size_bytes, get_oprf_request_timeout, get_oprf_request_url,
    get_query_request_timeout, get_query_request_url,
};
use chromeos_ash_s22::twenty_eight_day_impl::{FresnelRequest, Services, UrlLoader};
use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::PsmClientLibrary;
use chromeos_ash_s5::report::device_metrics::use_case::use_case::{UseCase, UseCaseParameters};
use chromeos_ash_s5::report::utils::psm_utils::generate_psm_identifier;
use chromeos_ash_s5::report::utils::uma_utils::{
    record_is_device_ping_required, record_net_error_code, PsmRequest, PsmUseCase,
};
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::{
    DeviceMetadata, FresnelImportData, FresnelImportDataRequest, FresnelPsmRlweOprfRequest,
    FresnelPsmRlweOprfResponse, FresnelPsmRlweQueryRequest, FresnelPsmRlweQueryResponse,
};
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfResponse, PrivateMembershipRlweQueryResponse, RlwePlaintextId,
    RlweUseCase,
};
use chromium_proto::wire::Message;
use components_history_s1::fresnel_pref_names::{
    DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
    DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
};
use components_prefs_s2::pref_service::PrefService;
use net_base_s2::net_error_list::OK as NET_OK;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s6::resource_request::ResourceRequest;

use crate::active_status::ActiveStatus;

/// `kPsmUseCase`: the PSM use case of the monthly churn cohort use case.
pub const PSM_USE_CASE: RlweUseCase = RlweUseCase::CROS_FRESNEL_CHURN_MONTHLY_COHORT;

/// `RlweUseCase_Name(kPsmUseCase)`: the name of the use case in the PSM hash.
pub const PSM_USE_CASE_NAME: &str = "CROS_FRESNEL_CHURN_MONTHLY_COHORT";

/// The number of periods that the local state shifts when the active status
/// moves forward. The C++ loop runs at most this many times.
const SHIFT_PERIOD_COUNT: usize = 3;

/// The pending request of the use case, with the phase that it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingRequest {
    /// `OnCheckMembershipOprfComplete`.
    Oprf,
    /// `OnCheckMembershipQueryComplete`.
    Query,
    /// `OnCheckInComplete`.
    CheckIn,
}

/// `CohortImpl`: the monthly churn cohort use case.
pub struct CohortImpl<'a, L: PsmClientLibrary> {
    params: &'a UseCaseParameters<'a, L>,
    services: Services<'a, L>,
    // `callback_`: run once the use case is done.
    callback: Option<Box<dyn FnOnce() + 'a>>,
    // `url_loader_`: the request in progress, with the phase that it belongs to.
    url_loader: Option<(Box<dyn UrlLoader>, PendingRequest)>,
    // The `NetError()` of the response that is being handled. The C++ reads it
    // from the `url_loader` inside each callback.
    net_code: i32,
    // `weak_factory_`: the weak pointers of the object point at this token.
    alive: Rc<()>,
}

/// `base::WeakPtr<CohortImpl>`: it stays alive while the object is alive.
#[derive(Clone, Default)]
pub struct CohortImplWeakPtr {
    alive: Weak<()>,
}

impl CohortImplWeakPtr {
    /// Whether the object is still alive, as `base::WeakPtr::get()` is not null.
    pub fn is_alive(&self) -> bool {
        self.alive.strong_count() > 0
    }
}

/// `IsDevicePingRequired` compares the months of the last ping and of the active
/// timestamp. `false` when the last ping is not before the active timestamp, which
/// guards against clock drift.
pub fn is_device_ping_required(last_ping_ts: Time, cur_ping_ts: Time) -> bool {
    if last_ping_ts >= cur_ping_ts {
        return false;
    }
    time_to_yyyymm_string(last_ping_ts) != time_to_yyyymm_string(cur_ping_ts)
}

/// The response of an OPRF request. `None` when the body is missing, does not
/// parse, or has no OPRF response.
fn parse_oprf_response(response_body: Option<&[u8]>) -> Option<PrivateMembershipRlweOprfResponse> {
    let parsed = FresnelPsmRlweOprfResponse::decode(response_body?).ok()?;
    parsed.rlwe_oprf_response
}

/// The response of a query request. `None` when the body is missing, does not
/// parse, or has no query response.
fn parse_query_response(
    response_body: Option<&[u8]>,
) -> Option<PrivateMembershipRlweQueryResponse> {
    let parsed = FresnelPsmRlweQueryResponse::decode(response_body?).ok()?;
    parsed.rlwe_query_response
}

impl<'a, L: PsmClientLibrary> CohortImpl<'a, L> {
    /// `CohortImpl(UseCaseParameters*)`. The C++ constructor only keeps the local
    /// state for its `ActiveStatus`, so this does not read it.
    pub fn new(params: &'a UseCaseParameters<'a, L>, services: Services<'a, L>) -> Self {
        Self {
            params,
            services,
            callback: None,
            url_loader: None,
            net_code: NET_OK,
            alive: Rc::new(()),
        }
    }

    /// `GetWeakPtr`: a weak pointer that tells whether this object is still alive.
    pub fn get_weak_ptr(&self) -> CohortImplWeakPtr {
        CohortImplWeakPtr {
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
            None => panic!("the churn cohort use case needs the local state"),
        }
    }

    /// `GetParams()->GetActiveTs()`.
    fn active_ts(&self) -> Time {
        self.params.get_active_ts()
    }

    /// `active_status_`: the active status over the local state. It keeps no state
    /// of its own, so it is made when it is needed.
    fn active_status(&self) -> ActiveStatus<'a> {
        ActiveStatus::new(
            self.local_state(),
            self.services.statistics,
            self.services.histograms,
        )
    }

    /// `std::move(callback_).Run()`. The callback is taken out before it runs.
    ///
    /// # Panics
    ///
    /// Panics when no callback is set.
    fn finish(&mut self) {
        let Some(callback) = self.callback.take() else {
            panic!("the churn cohort use case has no callback to run");
        };
        callback();
    }

    /// The UMA record of a response code of a request.
    fn record_net_error(&self, request: PsmRequest) {
        record_net_error_code(
            self.services.histograms,
            PsmUseCase::Cohort,
            request,
            self.net_code,
        );
    }

    /// `IsDevicePingRequired`, from the last ping timestamp and the active timestamp.
    fn device_ping_required(&mut self) -> bool {
        let last_ping_ts = self.get_last_ping_timestamp();
        is_device_ping_required(last_ping_ts, self.active_ts())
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

    /// `UpdateLocalStateOnCheckInSuccess`.
    fn update_local_state_on_check_in_success(&mut self) {
        let active_status = self.active_status();
        // The C++ returns here when the new value is not valid. No ping is recorded.
        let Some(new_active_val) = active_status.calculate_new_value(self.active_ts()) else {
            // LOG(ERROR): failed to update the active status value after the check in.
            return;
        };

        let local_state = self.local_state();

        // Read the current relative observation period reported status.
        let mut is_active_current_period_minus_0 =
            local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0);
        let mut is_active_current_period_minus_1 =
            local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1);
        let mut is_active_current_period_minus_2 =
            local_state.get_boolean(DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2);

        let mut active_val = active_status.get_value();

        // Shift observation periods relative to the last reported cohort month.
        // The shift happens after a successful churn cohort ping in a new month.
        for _ in 0..SHIFT_PERIOD_COUNT {
            if active_val == new_active_val {
                break;
            }

            is_active_current_period_minus_2 = is_active_current_period_minus_1;
            is_active_current_period_minus_1 = is_active_current_period_minus_0;
            is_active_current_period_minus_0 = false;

            active_val = active_val.wrapping_add(1);
        }

        // Update the local state keys after determining all new values.
        local_state.set_boolean(
            DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_0,
            is_active_current_period_minus_0,
        );
        local_state.set_boolean(
            DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_1,
            is_active_current_period_minus_1,
        );
        local_state.set_boolean(
            DEVICE_ACTIVE_LAST_KNOWN_IS_ACTIVE_CURRENT_PERIOD_MINUS_2,
            is_active_current_period_minus_2,
        );
        active_status.set_value(new_active_val);
        self.set_last_ping_timestamp(self.active_ts());
    }

    /// `CheckMembershipQuery` in the C++ order: the query request is built from the
    /// OPRF response, then sent.
    fn send_query_request(&mut self, query_request: FresnelPsmRlweQueryRequest) {
        let body = query_request.encode();
        let resource_request =
            generate_resource_request(&get_query_request_url(), self.services.api_keys);
        let annotation = self.get_check_membership_traffic_tag();
        self.start_request(
            resource_request,
            annotation,
            body,
            get_query_request_timeout(),
            PendingRequest::Query,
        );
    }

    /// Hands the response of the request in progress to its callback.
    ///
    /// # Panics
    ///
    /// Panics when no request is in progress.
    pub fn complete_request(&mut self, response_body: Option<Vec<u8>>) {
        let Some((url_loader, pending)) = self.url_loader.take() else {
            panic!("no request of the churn cohort use case is in progress");
        };
        self.net_code = url_loader.net_error();
        drop(url_loader);

        match pending {
            PendingRequest::Oprf => self.on_check_membership_oprf_complete(response_body),
            PendingRequest::Query => self.on_check_membership_query_complete(response_body),
            PendingRequest::CheckIn => self.on_check_in_complete(response_body),
        }
    }
}

impl<'a, L: PsmClientLibrary> UseCase<'a, L> for CohortImpl<'a, L> {
    fn run(&mut self, callback: Box<dyn FnOnce() + 'a>) {
        self.callback = Some(callback);

        if !self.device_ping_required() {
            record_is_device_ping_required(self.services.histograms, PsmUseCase::Cohort, false);
            self.finish();
            return;
        }

        record_is_device_ping_required(self.services.histograms, PsmUseCase::Cohort, true);

        // Perform check membership if the local state pref has default value.
        // This is done to avoid duplicate check in if the device pinged already.
        let last_ping_ts = self.get_last_ping_timestamp();
        if self
            .services
            .features
            .is_enabled(&DEVICE_ACTIVE_CLIENT_CHURN_COHORT_CHECK_MEMBERSHIP)
            && (last_ping_ts == Time::UNIX_EPOCH || last_ping_ts == Time::default())
        {
            self.check_membership_oprf();
        } else {
            self.check_in();
        }
    }

    /// `CheckMembershipOprf`.
    fn check_membership_oprf(&mut self) {
        let query_ids = self.get_psm_identifiers_to_query();
        self.services
            .psm_client
            .set_psm_rlwe_client(PSM_USE_CASE, &query_ids);

        // LOG(ERROR): the PSM RLWE client could not be initialized.
        if self.services.psm_client.get_psm_rlwe_client().is_none() {
            self.finish();
            return;
        }

        // Generate PSM Oprf request body. LOG(ERROR) when it fails.
        let Ok(oprf_request) = self.services.psm_client.create_oprf_request() else {
            self.finish();
            return;
        };

        // Wrap the PSM Oprf request by FresnelPsmRlweOprfRequest, which the
        // Fresnel service expects.
        let fresnel_oprf_request = FresnelPsmRlweOprfRequest {
            rlwe_oprf_request: Some(oprf_request),
            ..Default::default()
        };
        let body = fresnel_oprf_request.encode();

        let resource_request =
            generate_resource_request(&get_oprf_request_url(), self.services.api_keys);
        let annotation = self.get_check_membership_traffic_tag();
        self.start_request(
            resource_request,
            annotation,
            body,
            get_oprf_request_timeout(),
            PendingRequest::Oprf,
        );
    }

    /// `OnCheckMembershipOprfComplete`.
    fn on_check_membership_oprf_complete(&mut self, response_body: Option<Vec<u8>>) {
        self.record_net_error(PsmRequest::Oprf);

        // LOG(ERROR): the body was not set or could not be parsed.
        let Some(oprf_response) = parse_oprf_response(response_body.as_deref()) else {
            self.finish();
            return;
        };

        self.check_membership_query(&oprf_response);
    }

    /// `CheckMembershipQuery`. The C++ override sends the query request, which
    /// the next response completes.
    fn check_membership_query(&mut self, oprf_response: &PrivateMembershipRlweOprfResponse) {
        // Generate PSM Query request body. The C++ does not log here.
        let Ok(query_request) = self.services.psm_client.create_query_request(oprf_response) else {
            self.finish();
            return;
        };

        let fresnel_query_request = FresnelPsmRlweQueryRequest {
            rlwe_query_request: Some(query_request),
            ..Default::default()
        };
        self.send_query_request(fresnel_query_request);
    }

    /// `OnCheckMembershipQueryComplete`.
    fn on_check_membership_query_complete(&mut self, response_body: Option<Vec<u8>>) {
        self.record_net_error(PsmRequest::Query);

        // LOG(ERROR): the body was not set or could not be parsed.
        let Some(query_response) = parse_query_response(response_body.as_deref()) else {
            self.finish();
            return;
        };

        let Ok(rlwe_membership_responses) = self
            .services
            .psm_client
            .process_query_response(&query_response)
        else {
            // LOG(ERROR): failed to process the query response.
            self.finish();
            return;
        };

        // The C++ requires at least one membership response.
        let Some(entry) = rlwe_membership_responses.membership_responses.first() else {
            // LOG(ERROR): the cohort check membership should query for memberships.
            self.finish();
            return;
        };

        // The C++ reads the first entry's membership response. When it is not set,
        // the default instance says the device is not a member.
        let is_psm_id_member = entry
            .membership_response
            .as_ref()
            .is_some_and(|membership_response| membership_response.is_member);

        if is_psm_id_member {
            // LOG(ERROR): the check in ping was already sent this month.
            self.set_last_ping_timestamp(self.active_ts());
            self.finish();
            return;
        }

        self.check_in();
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
            PendingRequest::CheckIn,
        );
    }

    /// `OnCheckInComplete`. The response body is not read.
    fn on_check_in_complete(&mut self, _response_body: Option<Vec<u8>>) {
        self.record_net_error(PsmRequest::Import);

        if self.net_code == NET_OK {
            self.update_local_state_on_check_in_success();
        }
        // LOG(ERROR) when the check in failed.

        // Check-in completed - use case is done running.
        self.finish();
    }

    /// `GetLastPingTimestamp`.
    fn get_last_ping_timestamp(&mut self) -> Time {
        self.local_state()
            .get_time(DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP)
    }

    /// `SetLastPingTimestamp`.
    fn set_last_ping_timestamp(&mut self, ts: Time) {
        self.local_state()
            .set_time(DEVICE_ACTIVE_CHURN_COHORT_MONTHLY_PING_TIMESTAMP, ts);
    }

    /// `GetPsmIdentifiersToQuery`: the C++ has no identifiers yet, so the list is empty.
    fn get_psm_identifiers_to_query(&mut self) -> Vec<RlwePlaintextId> {
        Vec::new()
    }

    /// `GenerateImportRequestBody`.
    fn generate_import_request_body(&mut self) -> Option<FresnelImportDataRequest> {
        let chrome_params = self.params.get_chrome_device_params();
        let active_ts = self.active_ts();
        let statistics = self.services.statistics;
        let histograms = self.services.histograms;

        let mut import_request = FresnelImportDataRequest {
            use_case: Some(PSM_USE_CASE),
            ..Default::default()
        };

        // Certain metadata is passed by chrome, since it's not available in ash.
        import_request.device_metadata = Some(DeviceMetadata {
            chrome_milestone: Some(get_chrome_milestone(self.services.version)),
            hardware_id: Some(get_full_hardware_class(statistics)),
            chromeos_channel: Some(get_chrome_channel(chrome_params.chrome_channel)),
            market_segment: Some(chrome_params.market_segment),
            ..Default::default()
        });

        let window_id = time_to_yyyymm_string(active_ts);
        let psm_id = generate_psm_identifier(
            self.services.primitives,
            self.params.get_high_entropy_seed().as_bytes(),
            PSM_USE_CASE_NAME.as_bytes(),
            window_id.as_bytes(),
        );
        let Some(psm_id) = psm_id.filter(|_| !window_id.is_empty()) else {
            // LOG(ERROR): the window ID or the PSM ID is empty.
            return None;
        };

        let mut import_data = FresnelImportData {
            window_identifier: Some(window_id),
            plaintext_id: Some(psm_id.sensitive_id),
            is_pt_window_identifier: Some(true),
            ..Default::default()
        };

        let active_status = self.active_status();
        let Some(new_cohort_metadata) = active_status.calculate_cohort_metadata(active_ts) else {
            // LOG(ERROR): failed to calculate the new cohort metadata.
            return None;
        };

        // The C++ reads the first active week here, and sets it in the cohort
        // metadata when it is within five weeks of the active time. The next
        // statement then replaces the whole metadata, so that value is not sent.
        // The port keeps the call, which records whether the activate date is set.
        let _first_active_week = get_first_active_week(statistics, histograms);

        import_data.churn_cohort_metadata = Some(new_cohort_metadata);
        import_request.import_data = vec![import_data];
        Some(import_request)
    }

    fn get_params(&self) -> &UseCaseParameters<'a, L> {
        self.params
    }
}

#[cfg(test)]
mod object_tests;
