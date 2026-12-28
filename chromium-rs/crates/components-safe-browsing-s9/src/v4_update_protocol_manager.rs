// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v4_update_protocol_manager.{h,cc}`.
//!
//! The manager asks the Safe Browsing server for list updates, every 30
//! minutes or so, and passes the parsed responses to its update callback.
//!
//! Three things of the C++ are traits or deadlines here:
//!
//! - The network request. `SimpleURLLoader` and its download are the
//!   [`UpdateRequestFactory`] and [`UpdateRequest`] traits. The host gives the
//!   response body to [`V4UpdateProtocolManager::on_url_loader_complete`].
//! - The timers. `update_timer_` and `timeout_timer_` are deadlines on the tick
//!   clock. The host runs them with [`V4UpdateProtocolManager::run_update_timer_if_due`]
//!   and [`V4UpdateProtocolManager::run_timeout_if_due`].
//! - The update callback. It receives the parsed response and returns nothing.
//!   It cannot call back into the manager, because the manager is borrowed
//!   while the callback runs. The host schedules the next update with
//!   [`V4UpdateProtocolManager::schedule_next_update`] after the callback.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::strings::base64url_encode;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::Random;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    ChromeClientInfo, ChromeClientInfo_SafeBrowsingReportingPopulation, CompressionType,
    FetchThreatListUpdatesRequest, FetchThreatListUpdatesRequest_ListUpdateRequest,
    FetchThreatListUpdatesRequest_ListUpdateRequest_Constraints, FetchThreatListUpdatesResponse,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s2::utils::record_http_response_or_error_code;
use components_safe_browsing_s3::safe_browsing_prefs::ExtendedReportingLevel;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    ParsedServerResponse, SbProtocolManagerUtil, StoreStateMap, V4OperationResult,
};
use components_variations_s4::sb_update_protocol_manager::{
    OneShotTimer, SBUpdateProtocolManager, SimpleURLLoader, UpdateProtocolHooks,
    TIMER_START_INTERVAL_SEC_MIN, TIMER_UPDATE_WAIT_SEC_MAX,
};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use url_s2::gurl::GURL;

/// `net::OK`.
const NET_OK: i32 = 0;
/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;
/// `net::LOAD_DISABLE_CACHE`, as the flag that the request sets.
const LOAD_DISABLE_CACHE: bool = true;
/// The method of the update request, in the URL.
const UPDATE_METHOD: &[u8] = b"threatListUpdates:fetch";

/// `ParseResultType`: the parsing failures, for histograms. The values are
/// fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum ParseResultType {
    /// Error parsing the protocol buffer from a string.
    ParseFromString = 0,
    /// No platform_type set in the response.
    NoPlatformType = 1,
    /// No threat_entry_type set in the response.
    NoThreatEntryType = 2,
    /// No threat_type set in the response.
    NoThreatType = 3,
    /// No state set in the response for one or more lists.
    NoState = 4,
}

/// `V4UpdateCallback`: called with the parsed response when an update
/// completes. See the module documentation for what the callback may do.
pub type V4UpdateCallback = Box<dyn FnMut(ParsedServerResponse)>;

/// `ExtendedReportingLevelCallback`.
pub type ExtendedReportingLevelCallback = Box<dyn Fn() -> ExtendedReportingLevel>;

/// The request that an update sends: the URL, the headers, and the flags of
/// the C++ `network::ResourceRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateRequestSpec {
    pub url: GURL,
    pub headers: HttpRequestHeaders,
    /// `load_flags = net::LOAD_DISABLE_CACHE`.
    pub disable_cache: bool,
    /// `credentials_mode = kOmit`.
    pub omit_credentials: bool,
}

/// The calls that the update makes on its pending request: the result of the
/// `SimpleURLLoader`.
pub trait UpdateRequest {
    /// `NetError()`: 0 for success.
    fn net_error(&self) -> i32;
    /// The response code of the response, or 0 when there is no response.
    fn response_code(&self) -> i32;
}

/// Starts update requests, as `SimpleURLLoader::Create` and its download do.
/// The host gives the response body back with
/// [`V4UpdateProtocolManager::on_url_loader_complete`].
pub trait UpdateRequestFactory {
    fn start(&mut self, spec: UpdateRequestSpec) -> Box<dyn UpdateRequest>;
}

/// `base::OneShotTimer`, as a deadline that the manager shares with the
/// base class. The base class reads only whether the timer runs.
struct DeadlineTimer(Rc<Cell<Option<TimeTicks>>>);

impl OneShotTimer for DeadlineTimer {
    fn is_running(&self) -> bool {
        self.0.get().is_some()
    }
}

/// `SimpleURLLoader` in the base class: the marker of a pending request. The
/// request itself is kept by the manager.
struct PendingMarker;

impl SimpleURLLoader for PendingMarker {}

/// A request that is in flight, with its start time.
struct PendingUpdate {
    request: Box<dyn UpdateRequest>,
    /// `request_start_time`.
    request_start_time: TimeTicks,
}

/// `update_error_count_` and `update_back_off_mult_`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct UpdateErrors {
    /// The number of HTTP response errors since the last successful HTTP
    /// response, used for request backoff timing.
    count: usize,
    /// Multiplier for the backoff error after the second.
    back_off_mult: usize,
}

impl Default for UpdateErrors {
    fn default() -> Self {
        Self {
            count: 0,
            back_off_mult: 1,
        }
    }
}

/// The virtual methods of the base class, as the manager implements them. It
/// borrows the parts of the manager that they use, so that the base class can
/// be called at the same time.
struct V4Hooks<'a> {
    store_state_map: &'a mut Option<Box<StoreStateMap>>,
    errors: &'a mut UpdateErrors,
    random: &'a dyn Random,
    histograms: &'a Histograms,
}

impl UpdateProtocolHooks for V4Hooks<'_> {
    fn schedule_next_update(&mut self, store_state_map: Box<StoreStateMap>) {
        *self.store_state_map = Some(store_state_map);
    }

    fn reset_update_errors(&mut self) {
        *self.errors = UpdateErrors::default();
    }

    fn get_next_back_off_interval(&mut self) -> TimeDelta {
        SbProtocolManagerUtil::get_next_back_off_interval(
            &mut self.errors.count,
            &mut self.errors.back_off_mult,
            self.random,
        )
    }

    fn record_protocol_specific_next_update_interval(&mut self, interval: TimeDelta) {
        self.histograms.record(
            "SafeBrowsing.V4Update.NextUpdateInterval",
            interval.in_millis(),
        );
    }
}

/// `RecordParseUpdateResult`.
fn record_parse_update_result(histograms: &Histograms, result_type: ParseResultType) {
    histograms.record("SafeBrowsing.V4Update.Parse.Result", result_type as i64);
}

/// `RecordUpdateResult`: records the result in the V4 and the SB histograms.
fn record_update_result(histograms: &Histograms, result: V4OperationResult) {
    histograms.record("SafeBrowsing.V4Update.Result", result as i64);
    histograms.record("SafeBrowsing.SBUpdate.Result", result as i64);
}

/// `GetReportingLevelProtoValue`.
pub fn get_reporting_level_proto_value(
    reporting_level: ExtendedReportingLevel,
) -> ChromeClientInfo_SafeBrowsingReportingPopulation {
    match reporting_level {
        ExtendedReportingLevel::SberLevelOff => {
            ChromeClientInfo_SafeBrowsingReportingPopulation::OPT_OUT
        }
        ExtendedReportingLevel::SberLevelLegacy => {
            ChromeClientInfo_SafeBrowsingReportingPopulation::EXTENDED
        }
        ExtendedReportingLevel::SberLevelScout => {
            ChromeClientInfo_SafeBrowsingReportingPopulation::SCOUT
        }
        ExtendedReportingLevel::SberLevelEnhancedProtection => {
            ChromeClientInfo_SafeBrowsingReportingPopulation::ENHANCED_PROTECTION
        }
    }
}

/// The dependencies of the manager that come from the process.
pub struct V4UpdateDeps {
    /// The factory of the network requests of the base class.
    pub url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    /// The random numbers of the backoff and of the first interval.
    pub random: Rc<dyn Random>,
    /// The clock of `base::Time::Now()` and `base::TimeTicks::Now()`.
    pub clock: Rc<dyn Clock>,
    /// Starts the update requests.
    pub request_factory: Box<dyn UpdateRequestFactory>,
    /// The histogram samples that the manager records.
    pub histograms: Histograms,
}

/// `V4UpdateProtocolManager`: the list updates of the V4 protocol.
pub struct V4UpdateProtocolManager {
    /// The base class, `SBUpdateProtocolManager`.
    base: SBUpdateProtocolManager,
    /// `store_state_map_`: the last known state of the lists. Updated after
    /// every successful update of the database.
    store_state_map: Option<Box<StoreStateMap>>,
    /// `update_callback_`: called when an update completes.
    update_callback: V4UpdateCallback,
    /// The deadline of `update_timer_`, shared with the base class.
    update_deadline: Rc<Cell<Option<TimeTicks>>>,
    /// The deadline of `timeout_timer_`, when a request is in flight.
    timeout_deadline: Option<TimeTicks>,
    /// `request_`: the request in flight.
    pending: Option<PendingUpdate>,
    /// `extended_reporting_level_callback_`.
    extended_reporting_level_callback: Option<ExtendedReportingLevelCallback>,
    /// `update_error_count_` and `update_back_off_mult_`.
    errors: UpdateErrors,
    random: Rc<dyn Random>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    request_factory: Box<dyn UpdateRequestFactory>,
}

impl V4UpdateProtocolManager {
    /// `V4UpdateProtocolManager(url_loader_factory, config, update_callback,
    /// extended_reporting_level_callback)`. `command_line` is the process
    /// command line, which the base class reads for the first interval.
    pub fn new(
        config: SbProtocolConfig,
        update_callback: V4UpdateCallback,
        extended_reporting_level_callback: Option<ExtendedReportingLevelCallback>,
        command_line: Option<&CommandLine>,
        deps: V4UpdateDeps,
    ) -> Self {
        let update_deadline = Rc::new(Cell::new(None));
        let base = SBUpdateProtocolManager::new(
            deps.url_loader_factory,
            config,
            &*deps.random,
            command_line,
            deps.clock.clone(),
            Box::new(DeadlineTimer(update_deadline.clone())),
        );
        Self {
            base,
            store_state_map: None,
            update_callback,
            update_deadline,
            timeout_deadline: None,
            pending: None,
            extended_reporting_level_callback,
            errors: UpdateErrors::default(),
            random: deps.random,
            clock: deps.clock,
            histograms: deps.histograms,
            request_factory: deps.request_factory,
        }
    }

    /// `ScheduleNextUpdate`: schedules the next update without backoff.
    pub fn schedule_next_update(&mut self, store_state_map: Box<StoreStateMap>) {
        self.store_state_map = Some(store_state_map);
        self.schedule_next_update_with_backoff(false);
    }

    /// `ScheduleNextUpdateWithBackoff`.
    fn schedule_next_update_with_backoff(&mut self, back_off: bool) {
        if self.base.config.disable_auto_update {
            debug_assert!(!self.base.is_update_scheduled());
            return;
        }

        // Reschedule with the new update.
        let interval = {
            let mut hooks = V4Hooks {
                store_state_map: &mut self.store_state_map,
                errors: &mut self.errors,
                random: &*self.random,
                histograms: &self.histograms,
            };
            self.base.get_next_update_interval(&mut hooks, back_off)
        };
        self.schedule_next_update_after_interval(interval);
    }

    /// `ScheduleNextUpdateAfterInterval`.
    ///
    /// # Panics
    ///
    /// Debug builds panic on a negative interval, as the C++ `DCHECK` does.
    fn schedule_next_update_after_interval(&mut self, interval: TimeDelta) {
        debug_assert!(interval >= TimeDelta::default());
        self.base.next_update_time = Some(self.clock.now() + interval);
        // Unschedule any current timer, and start the new one.
        self.update_deadline
            .set(Some(self.clock.now_ticks() + interval));
    }

    /// `GetBase64SerializedUpdateRequestProto`: the request protocol buffer,
    /// serialized and base64url encoded with its padding.
    fn get_base64_serialized_update_request_proto(&self) -> String {
        // The client info and the client states are not added to the request
        // protocol buffer's client states: the states are in the list requests.
        // The client info is passed as parameters in the URL.
        let mut request = FetchThreatListUpdatesRequest::default();
        let empty = StoreStateMap::default();
        let store_state_map: &StoreStateMap = self.store_state_map.as_deref().unwrap_or(&empty);
        for (list_to_update, state) in store_state_map.iter() {
            let mut list_update_request = FetchThreatListUpdatesRequest_ListUpdateRequest {
                platform_type: Some(list_to_update.platform_type()),
                threat_entry_type: Some(list_to_update.threat_entry_type()),
                threat_type: Some(list_to_update.threat_type()),
                ..Default::default()
            };
            if !state.is_empty() {
                list_update_request.state = Some(state.clone());
            }
            list_update_request.constraints = Some(
                FetchThreatListUpdatesRequest_ListUpdateRequest_Constraints {
                    supported_compressions: vec![CompressionType::RAW, CompressionType::RICE],
                    ..Default::default()
                },
            );
            request.list_update_requests.push(list_update_request);
        }

        if let Some(callback) = &self.extended_reporting_level_callback {
            let chrome_client_info: &mut ChromeClientInfo = request
                .chrome_client_info
                .get_or_insert_with(Default::default);
            chrome_client_info.reporting_population =
                Some(get_reporting_level_proto_value(callback()));
        }

        let client = request.client.get_or_insert_with(Default::default);
        SbProtocolManagerUtil::set_client_info_from_config(client, &self.base.config);

        // Serialize and base64 encode.
        let serialized = request.encode();
        base64url_encode(&serialized, true)
    }

    /// `ParseUpdateResponse`: parses the response, and appends its list
    /// updates to `parsed_server_response`. Returns false when the response
    /// does not parse. The entries without a platform type, threat entry type,
    /// threat type or new state are skipped, and recorded.
    fn parse_update_response(
        &mut self,
        data: &[u8],
        parsed_server_response: &mut ParsedServerResponse,
    ) -> bool {
        let response = match FetchThreatListUpdatesResponse::decode(data) {
            Ok(response) => response,
            Err(_) => {
                record_parse_update_result(&self.histograms, ParseResultType::ParseFromString);
                return false;
            }
        };

        if response.has_minimum_wait_duration() {
            // Seconds resolution is good enough, so the nanos field is ignored.
            let minimum_wait_duration_seconds =
                response.minimum_wait_duration().seconds.unwrap_or(0);
            // Do not let the next update interval be too low.
            let minimum_wait_duration_seconds =
                minimum_wait_duration_seconds.max(i64::from(TIMER_START_INTERVAL_SEC_MIN));
            self.base.next_update_interval = TimeDelta::from_secs(minimum_wait_duration_seconds);
        }

        for list_update_response in response.list_update_responses {
            if list_update_response.platform_type.is_none() {
                record_parse_update_result(&self.histograms, ParseResultType::NoPlatformType);
            } else if list_update_response.threat_entry_type.is_none() {
                record_parse_update_result(&self.histograms, ParseResultType::NoThreatEntryType);
            } else if list_update_response.threat_type.is_none() {
                record_parse_update_result(&self.histograms, ParseResultType::NoThreatType);
            } else if list_update_response.new_client_state.is_none() {
                record_parse_update_result(&self.histograms, ParseResultType::NoState);
            } else {
                parsed_server_response.push(list_update_response);
            }
        }
        true
    }

    /// `IssueUpdateRequest`: sends the update request, and starts its timeout.
    /// When a request is already in flight, it records that and returns.
    pub fn issue_update_request(&mut self) {
        // If an update request is already pending, record and return silently.
        if self.pending.is_some() {
            record_update_result(&self.histograms, V4OperationResult::AlreadyPendingError);
            return;
        }

        let req_base64 = self.get_base64_serialized_update_request_proto();
        let mut headers = HttpRequestHeaders::default();
        let url = SbProtocolManagerUtil::get_request_url_and_headers(
            req_base64.as_bytes(),
            UPDATE_METHOD,
            &self.base.config,
            &mut headers,
        );
        let spec = UpdateRequestSpec {
            url,
            headers,
            disable_cache: LOAD_DISABLE_CACHE,
            omit_credentials: true,
        };

        let request_start_time = self.clock.now_ticks();
        let request = self.request_factory.start(spec);
        self.pending = Some(PendingUpdate {
            request,
            request_start_time,
        });
        self.base.request = Some(Box::new(PendingMarker));

        // Begin the update request timeout.
        self.timeout_deadline =
            Some(request_start_time + TimeDelta::from_secs(TIMER_UPDATE_WAIT_SEC_MAX));
    }

    /// `HandleTimeout`: the update request took too long. It is canceled, and
    /// the next update is scheduled with backoff.
    pub fn handle_timeout(&mut self) {
        self.timeout_deadline = None;
        let Some(request_start_time) = self.pending.as_ref().map(|p| p.request_start_time) else {
            return;
        };
        self.base.record_network_time_histograms(
            "SafeBrowsing.V4Update.Network.Time",
            request_start_time,
        );
        self.histograms
            .record("SafeBrowsing.V4Update.Network.TimedOut", 1);
        self.histograms
            .record("SafeBrowsing.SBUpdate.Network.TimedOut", 1);
        self.pending = None;
        self.base.request = None;
        self.schedule_next_update_with_backoff(true);
    }

    /// `OnURLLoaderComplete`: the request completed with `response_body`, or
    /// without a body when the download failed. The network error and the
    /// response code come from the request.
    pub fn on_url_loader_complete(&mut self, response_body: Option<Vec<u8>>) {
        let Some(pending) = self.pending.as_ref() else {
            debug_assert!(false, "a response without a pending request");
            return;
        };
        let response_code = pending.request.response_code();
        let net_error = pending.request.net_error();
        let request_start_time = pending.request_start_time;
        let data = response_body.unwrap_or_default();
        self.on_url_loader_complete_internal(request_start_time, net_error, response_code, &data);
    }

    /// `OnURLLoaderCompleteInternal`.
    fn on_url_loader_complete_internal(
        &mut self,
        request_start_time: TimeTicks,
        net_error: i32,
        response_code: i32,
        data: &[u8],
    ) {
        self.timeout_deadline = None;
        self.base.last_response_code = response_code;
        record_http_response_or_error_code(
            &self.histograms,
            "SafeBrowsing.V4Update.Network.Result",
            net_error,
            self.base.last_response_code,
        );
        record_http_response_or_error_code(
            &self.histograms,
            "SafeBrowsing.SBUpdate.Network.Result",
            net_error,
            self.base.last_response_code,
        );

        self.base.last_response_time = self.clock.now();
        self.base.record_network_time_histograms(
            "SafeBrowsing.V4Update.Network.Time",
            request_start_time,
        );
        self.histograms
            .record("SafeBrowsing.V4Update.Network.TimedOut", 0);
        self.histograms
            .record("SafeBrowsing.SBUpdate.Network.TimedOut", 0);

        let mut parsed_server_response = ParsedServerResponse::new();
        if net_error == NET_OK && self.base.last_response_code == HTTP_OK {
            record_update_result(&self.histograms, V4OperationResult::Status200);
            self.errors = UpdateErrors::default();
            if !self.parse_update_response(data, &mut parsed_server_response) {
                parsed_server_response.clear();
                record_update_result(&self.histograms, V4OperationResult::ParseError);
            }
            self.pending = None;
            self.base.request = None;
            let size_kb = (data.len() / 1024) as i64;
            self.histograms
                .record("SafeBrowsing.V4Update.ResponseSizeKB", size_kb);
            self.histograms
                .record("SafeBrowsing.SBUpdate.ResponseSizeKB", size_kb);

            // The caller updates its state now, based on the parsed response.
            // The host schedules the next update after this returns.
            (self.update_callback)(parsed_server_response);
        } else {
            if net_error != NET_OK {
                record_update_result(&self.histograms, V4OperationResult::NetworkError);
            } else {
                record_update_result(&self.histograms, V4OperationResult::HttpError);
            }
            // The request is dropped, and the next update waits with backoff.
            self.pending = None;
            self.base.request = None;
            self.schedule_next_update_with_backoff(true);
        }
    }

    /// The deadline of the update timer on the tick clock, when it runs.
    pub fn update_timer_deadline(&self) -> Option<TimeTicks> {
        self.update_deadline.get()
    }

    /// The deadline of the timeout of the request in flight, when there is one.
    pub fn timeout_deadline(&self) -> Option<TimeTicks> {
        self.timeout_deadline
    }

    /// Runs the update timer when its deadline has passed: it issues the update
    /// request. Returns whether the timer ran.
    pub fn run_update_timer_if_due(&mut self) -> bool {
        match self.update_deadline.get() {
            Some(deadline) if deadline <= self.clock.now_ticks() => {
                self.update_deadline.set(None);
                self.issue_update_request();
                true
            }
            _ => false,
        }
    }

    /// Runs the timeout of the request in flight when its deadline has passed.
    /// Returns whether it ran.
    pub fn run_timeout_if_due(&mut self) -> bool {
        match self.timeout_deadline {
            Some(deadline) if deadline <= self.clock.now_ticks() => {
                self.handle_timeout();
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "v4_update_protocol_manager_tests.rs"]
mod tests;
