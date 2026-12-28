// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/actives/one_day_impl.{h,cc}`.
//!
//! [`OneDayImpl`] is the one-day-active use case. Its requests and responses are
//! the same as in the 28-day-active use case, so the request sender, the PSM
//! client manager and the services are the traits and the struct of
//! `chromeos_ash_s22::twenty_eight_day_impl`. The C++ object runs its requests
//! through callbacks. Here the caller starts the use case with [`UseCase::run`],
//! and hands each response to [`OneDayImpl::complete_request`].

use std::rc::{Rc, Weak};

use chromeos_ash_s12::device_metadata_utils::{
    get_chrome_channel, get_chrome_milestone, get_full_hardware_class,
};
use chromeos_ash_s12::time_utils::time_to_yyyymmdd_string;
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
    record_check_membership_cases, record_is_device_ping_required, record_net_error_code,
    CheckMembershipResponseCases, PsmRequest, PsmUseCase,
};
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::chromeos::ash::components::report::proto::fresnel_service::{
    DeviceMetadata, FresnelImportData, FresnelImportDataRequest, FresnelPsmRlweOprfRequest,
    FresnelPsmRlweOprfResponse, FresnelPsmRlweQueryRequest, FresnelPsmRlweQueryResponse,
};
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfResponse, RlwePlaintextId, RlweUseCase,
};
use chromium_proto::wire::Message;
use components_history_s1::fresnel_pref_names::DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP;
use components_prefs_s2::pref_service::PrefService;
use net_base_s2::net_error_list::OK as NET_OK;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s6::resource_request::ResourceRequest;

/// `kPsmUseCase`: the PSM use case of the one-day-active use case.
pub const PSM_USE_CASE: RlweUseCase = RlweUseCase::CROS_FRESNEL_DAILY;

/// `RlweUseCase_Name(kPsmUseCase)`: the name of the use case in the PSM hash.
pub const PSM_USE_CASE_NAME: &str = "CROS_FRESNEL_DAILY";

/// `kHistogramsIsPsm1DAOprfResponseBodySet`: whether the OPRF response body was set.
pub const HISTOGRAM_IS_PSM_1DA_OPRF_RESPONSE_BODY_SET: &str =
    "Ash.Report.IsPsm1DAOprfResponseBodySet";

/// `kHistogramsIsPsm1DAOprfResponseParsedCorrectly`: whether the OPRF response parsed.
pub const HISTOGRAM_IS_PSM_1DA_OPRF_RESPONSE_PARSED_CORRECTLY: &str =
    "Ash.Report.IsPsm1DAOprfResponseParsedCorrectly";

/// `kHistogramsPsmQueryMembershipResult`: whether the query said the device is a member.
pub const HISTOGRAM_PSM_QUERY_MEMBERSHIP_RESULT: &str = "Ash.Report.PsmQueryMembershipResult";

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

/// `OneDayImpl`: the one-day-active use case.
pub struct OneDayImpl<'a, L: PsmClientLibrary> {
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

/// `base::WeakPtr<OneDayImpl>`: it stays alive while the object is alive.
#[derive(Clone, Default)]
pub struct OneDayImplWeakPtr {
    alive: Weak<()>,
}

impl OneDayImplWeakPtr {
    /// Whether the object is still alive, as `base::WeakPtr::get()` is not null.
    pub fn is_alive(&self) -> bool {
        self.alive.strong_count() > 0
    }
}

/// `IsDevicePingRequired`: the ping is required when the last ping is before the
/// active timestamp, and on another day. The first check guards against clock drift.
pub fn is_device_ping_required(last_ping_ts: Time, cur_ping_ts: Time) -> bool {
    let last_ping_day = time_to_yyyymmdd_string(last_ping_ts);
    let cur_ping_day = time_to_yyyymmdd_string(cur_ping_ts);
    last_ping_ts < cur_ping_ts && last_ping_day != cur_ping_day
}

impl<'a, L: PsmClientLibrary> OneDayImpl<'a, L> {
    /// `OneDayImpl(UseCaseParameters*)`. The C++ constructor keeps no state of its own.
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
    pub fn get_weak_ptr(&self) -> OneDayImplWeakPtr {
        OneDayImplWeakPtr {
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
            None => panic!("the one-day-active use case needs the local state"),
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
            panic!("the one-day-active use case has no callback to run");
        };
        callback();
    }

    /// The UMA record of a response code of a request.
    fn record_net_error(&self, request: PsmRequest) {
        record_net_error_code(
            self.services.histograms,
            PsmUseCase::OneDA,
            request,
            self.net_code,
        );
    }

    /// `utils::RecordCheckMembershipCases` for this use case.
    fn record_cases(&self, response_case: CheckMembershipResponseCases) {
        record_check_membership_cases(self.services.histograms, PsmUseCase::OneDA, response_case);
    }

    /// `base::UmaHistogramBoolean`.
    fn record_boolean(&self, name: &str, value: bool) {
        self.services.histograms.record(name, i64::from(value));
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

    /// Hands the response of the request in progress to its callback.
    ///
    /// # Panics
    ///
    /// Panics when no request is in progress.
    pub fn complete_request(&mut self, response_body: Option<Vec<u8>>) {
        let Some((url_loader, pending)) = self.url_loader.take() else {
            panic!("no request of the one-day-active use case is in progress");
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

impl<'a, L: PsmClientLibrary> UseCase<'a, L> for OneDayImpl<'a, L> {
    fn run(&mut self, callback: Box<dyn FnOnce() + 'a>) {
        self.callback = Some(callback);

        if !self.device_ping_required() {
            record_is_device_ping_required(self.services.histograms, PsmUseCase::OneDA, false);
            self.finish();
            return;
        }

        record_is_device_ping_required(self.services.histograms, PsmUseCase::OneDA, true);

        // Perform check membership if the local state pref has default value.
        // This is done to avoid duplicate check in if the device pinged already.
        let last_ping_ts = self.get_last_ping_timestamp();
        if last_ping_ts == Time::UNIX_EPOCH || last_ping_ts == Time::default() {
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

        // Generate PSM Oprf request body.
        let oprf_request = match self.services.psm_client.create_oprf_request() {
            Ok(oprf_request) => oprf_request,
            Err(_) => {
                // LOG(ERROR): failed to create the OPRF request.
                self.record_cases(CheckMembershipResponseCases::CreateOprfRequestFailed);
                self.finish();
                return;
            }
        };

        // Wrap the PSM Oprf request by FresnelPsmRlweOprfRequest, which the
        // Fresnel service expects.
        let fresnel_oprf_request = FresnelPsmRlweOprfRequest {
            rlwe_oprf_request: Some(oprf_request),
            ..Default::default()
        };
        let resource_request =
            generate_resource_request(&get_oprf_request_url(), self.services.api_keys);
        let annotation = self.get_check_membership_traffic_tag();
        self.start_request(
            resource_request,
            annotation,
            fresnel_oprf_request.encode(),
            get_oprf_request_timeout(),
            PendingRequest::Oprf,
        );
    }

    /// `OnCheckMembershipOprfComplete`.
    fn on_check_membership_oprf_complete(&mut self, response_body: Option<Vec<u8>>) {
        self.record_net_error(PsmRequest::Oprf);

        // Convert serialized response body to oprf response protobuf.
        self.record_boolean(
            HISTOGRAM_IS_PSM_1DA_OPRF_RESPONSE_BODY_SET,
            response_body.is_some(),
        );

        // LOG(ERROR): the body was not set or could not be parsed.
        let Some(parsed) = response_body
            .as_deref()
            .and_then(|body| FresnelPsmRlweOprfResponse::decode(body).ok())
        else {
            self.record_boolean(HISTOGRAM_IS_PSM_1DA_OPRF_RESPONSE_PARSED_CORRECTLY, false);
            self.record_cases(CheckMembershipResponseCases::OprfResponseBodyFailed);
            self.finish();
            return;
        };

        self.record_boolean(HISTOGRAM_IS_PSM_1DA_OPRF_RESPONSE_PARSED_CORRECTLY, true);

        // LOG(ERROR): the response is missing the actual OPRF response from the server.
        let Some(oprf_response) = parsed.rlwe_oprf_response else {
            self.record_cases(CheckMembershipResponseCases::NotHasRlweOprfResponse);
            self.finish();
            return;
        };

        self.check_membership_query(&oprf_response);
    }

    /// `CheckMembershipQuery`: builds the query request from the OPRF response and
    /// sends it.
    fn check_membership_query(&mut self, oprf_response: &PrivateMembershipRlweOprfResponse) {
        // LOG(ERROR): failed to create the query request.
        let query_request = match self.services.psm_client.create_query_request(oprf_response) {
            Ok(query_request) => query_request,
            Err(_) => {
                self.record_cases(CheckMembershipResponseCases::CreateQueryRequestFailed);
                self.finish();
                return;
            }
        };

        let fresnel_query_request = FresnelPsmRlweQueryRequest {
            rlwe_query_request: Some(query_request),
            ..Default::default()
        };
        let resource_request =
            generate_resource_request(&get_query_request_url(), self.services.api_keys);
        let annotation = self.get_check_membership_traffic_tag();
        self.start_request(
            resource_request,
            annotation,
            fresnel_query_request.encode(),
            get_query_request_timeout(),
            PendingRequest::Query,
        );
    }

    /// `OnCheckMembershipQueryComplete`.
    fn on_check_membership_query_complete(&mut self, response_body: Option<Vec<u8>>) {
        self.record_net_error(PsmRequest::Query);

        // Convert serialized response body to fresnel query response protobuf.
        // LOG(ERROR): the body was not set or could not be parsed.
        let Some(parsed) = response_body
            .as_deref()
            .and_then(|body| FresnelPsmRlweQueryResponse::decode(body).ok())
        else {
            self.record_cases(CheckMembershipResponseCases::QueryResponseBodyFailed);
            self.finish();
            return;
        };

        // LOG(ERROR): the response is missing the actual query response from the server.
        let Some(query_response) = parsed.rlwe_query_response else {
            self.record_cases(CheckMembershipResponseCases::NotHasRlweQueryResponse);
            self.finish();
            return;
        };

        let Ok(rlwe_membership_responses) = self
            .services
            .psm_client
            .process_query_response(&query_response)
        else {
            // LOG(ERROR): failed to process the query response.
            self.record_cases(CheckMembershipResponseCases::ProcessQueryResponseFailed);
            self.finish();
            return;
        };

        // The check membership of one day queries for a single response.
        let [entry] = rlwe_membership_responses.membership_responses.as_slice() else {
            // LOG(ERROR): the size of the membership responses is not one.
            self.record_cases(CheckMembershipResponseCases::MembershipResponsesSizeIsNotOne);
            self.finish();
            return;
        };

        // When the membership response is not set, the default instance says the
        // device is not a member.
        let is_psm_id_member = entry
            .membership_response
            .as_ref()
            .is_some_and(|membership_response| membership_response.is_member);
        self.record_boolean(HISTOGRAM_PSM_QUERY_MEMBERSHIP_RESULT, is_psm_id_member);

        if is_psm_id_member {
            // LOG(ERROR): the check in ping was already sent earlier today.
            self.set_last_ping_timestamp(self.active_ts());
            self.finish();
            return;
        }

        self.record_cases(CheckMembershipResponseCases::IsNotPsmIdMember);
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
            // Update local state pref to record reporting device active.
            self.set_last_ping_timestamp(self.active_ts());
            self.record_cases(CheckMembershipResponseCases::SuccessfullySetLocalState);
        }
        // LOG(ERROR) when the check in failed.

        // Check-in completed - use case is done running.
        self.finish();
    }

    /// `GetLastPingTimestamp`.
    fn get_last_ping_timestamp(&mut self) -> Time {
        self.local_state()
            .get_time(DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP)
    }

    /// `SetLastPingTimestamp`.
    fn set_last_ping_timestamp(&mut self, ts: Time) {
        self.local_state()
            .set_time(DEVICE_ACTIVE_LAST_KNOWN_1DAY_ACTIVE_PING_TIMESTAMP, ts);
    }

    /// `GetPsmIdentifiersToQuery`: the identifier of the active day.
    fn get_psm_identifiers_to_query(&mut self) -> Vec<RlwePlaintextId> {
        let window_id = time_to_yyyymmdd_string(self.active_ts());
        let psm_id = generate_psm_identifier(
            self.services.primitives,
            self.params.get_high_entropy_seed().as_bytes(),
            PSM_USE_CASE_NAME.as_bytes(),
            window_id.as_bytes(),
        );

        // LOG(ERROR): failed to generate the PSM ID to query.
        match psm_id {
            Some(psm_id) => vec![psm_id],
            None => Vec::new(),
        }
    }

    /// `GenerateImportRequestBody`.
    fn generate_import_request_body(&mut self) -> Option<FresnelImportDataRequest> {
        // Certain metadata is passed by chrome, since it's not available in ash.
        let chrome_params = self.params.get_chrome_device_params();

        let mut import_request = FresnelImportDataRequest {
            use_case: Some(PSM_USE_CASE),
            device_metadata: Some(DeviceMetadata {
                chrome_milestone: Some(get_chrome_milestone(self.services.version)),
                hardware_id: Some(get_full_hardware_class(self.services.statistics)),
                chromeos_channel: Some(get_chrome_channel(chrome_params.chrome_channel)),
                market_segment: Some(chrome_params.market_segment),
                ..Default::default()
            }),
            ..Default::default()
        };

        let window_id = time_to_yyyymmdd_string(self.active_ts());
        let psm_id = generate_psm_identifier(
            self.services.primitives,
            self.params.get_high_entropy_seed().as_bytes(),
            PSM_USE_CASE_NAME.as_bytes(),
            window_id.as_bytes(),
        )?;

        import_request.import_data.push(FresnelImportData {
            window_identifier: Some(window_id),
            plaintext_id: Some(psm_id.sensitive_id),
            is_pt_window_identifier: Some(true),
            ..Default::default()
        });
        Some(import_request)
    }

    fn get_params(&self) -> &UseCaseParameters<'a, L> {
        self.params
    }
}

#[cfg(test)]
mod object_tests;
