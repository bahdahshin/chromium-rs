// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/v5_update_protocol_manager.{h,cc}`.
//!
//! The manager asks the Safe Browsing server for list updates with the V5
//! `BatchGetHashLists` API, and passes the parsed lists to its update callback.
//! It keeps the schedule of the updates in the base class,
//! [`SBUpdateProtocolManager`], and the backoff of the failed requests here.
//!
//! The C++ class has three parts that are traits or deadlines here:
//!
//! - The network request. `SimpleURLLoader` is the [`UpdateRequestFactory`]
//!   and [`UpdateRequest`] traits. The host gives the response body to
//!   [`V5UpdateProtocolManager::on_url_loader_complete`].
//! - The timers. The update timer and the request timeout are deadlines on the
//!   tick clock. The host runs them with
//!   [`V5UpdateProtocolManager::run_update_timer_if_due`] and
//!   [`V5UpdateProtocolManager::run_timeout_if_due`].
//! - The update callback. It receives the parsed lists. It cannot call back
//!   into the manager, because the manager is borrowed while it runs. The host
//!   calls [`V5UpdateProtocolManager::schedule_next_update`] after it.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::command_line::CommandLine;
use chromium_base::escape::escape_query_param_value;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::base64url_encode;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_base::token::Random;
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    BatchGetHashListsRequest, BatchGetHashListsResponse, HashList,
    HashList_CompressedAdditionsOneof,
};
use chromium_proto::wire::Message;
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s1::v5_hash_list_rice_decoder::validate_hash_list;
use components_safe_browsing_s1::v5_rice::V5InputValidationResult;
use components_safe_browsing_s2::utils::record_http_response_or_error_code;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    get_sb_v5_url_prefix, get_v5_list_name, get_v5_list_prefix_size, ListIdentifier, PrefixSize,
    SbProtocolManagerUtil, StoreStateMap, V4OperationResult,
};
use components_safe_browsing_s6::histograms::histograms;
use components_variations_s4::sb_update_protocol_manager::{
    OneShotTimer, SBUpdateProtocolManager, SimpleURLLoader, UpdateProtocolHooks,
    TIMER_UPDATE_WAIT_SEC_MAX,
};
use crypto_s1::hash::SHA256_SIZE;
use net_base_s2::net_error_list::ERR_TIMED_OUT;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `net::OK`.
const NET_OK: i32 = 0;
/// `net::HTTP_OK`.
const HTTP_OK: i32 = 200;

/// `kMaxUpdateWaitDuration`: the longest wait that the server may ask for.
const MAX_UPDATE_WAIT_DURATION: TimeDelta = TimeDelta::from_days(7);

/// `kV5UpdateBackoffPolicy`. With an initial delay of 30 minutes, a multiply
/// factor of 2 and a jitter of 0.5, the first failure waits 15 to 30 minutes,
/// the second 30 minutes to an hour, and so on up to the 24 hour cap.
static V5_UPDATE_BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 30 * 60 * 1000,
    multiply_factor: 2.0,
    jitter_factor: 0.5,
    maximum_backoff_ms: 24 * 60 * 60 * 1000,
    entry_lifetime_ms: -1,
    always_use_initial_delay: false,
};

/// `RecordSBUpdateResult`: records the result in `SafeBrowsing.SBUpdate.Result`.
fn record_sb_update_result(histograms: &Histograms, result: V4OperationResult) {
    histograms.record("SafeBrowsing.SBUpdate.Result", result as i64);
}

/// `V5UpdateCallback`: called every time a scheduled update completes, with the
/// hash lists received from the server for each list.
pub type V5UpdateCallback = Box<dyn FnMut(HashMap<ListIdentifier, HashList>)>;

/// The request that an update sends: the URL, the headers, and the flags of
/// the C++ `network::ResourceRequest`. The method is always GET.
#[derive(Clone, Debug)]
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
/// [`V5UpdateProtocolManager::on_url_loader_complete`].
pub trait UpdateRequestFactory {
    fn start(&mut self, spec: UpdateRequestSpec) -> Box<dyn UpdateRequest>;
}

/// `V5ParseResult`: the results of parsing a response, for histograms. The
/// values are persisted to logs. Do not renumber them, and never reuse a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V5ParseResult {
    /// Success.
    Success = 0,
    /// Failed to parse response from string.
    ParseFromStringError = 1,
    /// The number of expected lists requested does not match the number of
    /// lists in the response.
    MismatchedSizeError = 2,
    /// The name of the list in the response does not match the expected list
    /// name.
    MismatchedNameError = 3,
    /// The hash prefix length in the response does not match the expected
    /// prefix length.
    MismatchedPrefixLengthError = 4,
    /// The provided wait duration for some list is negative.
    NegativeDurationError = 5,
    /// The Rice-encoded parameters in the response are invalid.
    InvalidRiceFieldError = 6,
    /// The checksum in the response is missing when there are changes.
    ChecksumMissingError = 7,
    /// The checksum in the response has an invalid size.
    ChecksumSizeError = 8,
}

/// `V5OperationResult`: the results of an update, for histograms. The values
/// are persisted to logs. Do not renumber them, and never reuse a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V5OperationResult {
    /// 200 response code means that the server recognized the request.
    Success = 0,
    /// Subset of successful responses where the response body wasn't parsable.
    ParseError = 1,
    /// Operation request failed (network error).
    NetworkError = 2,
    /// Operation request returned HTTP result code other than 200.
    HttpError = 3,
}

/// `V5UpdateProtocolManager::ListIdentifierAndVersion`: a list of the request
/// and the hash list version that the client has for it.
#[derive(Clone, Debug)]
pub struct ListIdentifierAndVersion {
    /// Identifies a specific Safe Browsing list.
    pub list_identifier: ListIdentifier,
    /// The hash list version of the client. It may hold any bytes.
    pub list_version: Vec<u8>,
}

impl ListIdentifierAndVersion {
    /// `ListIdentifierAndVersion(list_identifier, list_version)`.
    pub fn new(list_identifier: ListIdentifier, list_version: Vec<u8>) -> Self {
        Self {
            list_identifier,
            list_version,
        }
    }
}

/// `V5UpdateProtocolManager::ParsedResponse`: the parsed response from the
/// server, including the minimum wait across all lists in the response.
#[derive(Debug, Default)]
struct ParsedResponse {
    /// The list updates.
    hash_list_map: HashMap<ListIdentifier, HashList>,
    /// How long to wait before the next update attempt.
    minimum_wait_duration: TimeDelta,
}

/// `base::OneShotTimer`, as a deadline that the manager shares with the base
/// class. The base class reads only whether the timer runs.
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

/// A request that is in flight.
struct PendingUpdate {
    request: Box<dyn UpdateRequest>,
    /// `request_start_time`.
    request_start_time: TimeTicks,
    /// The lists that the request asks for, in the order of the request.
    mapping: Vec<ListIdentifierAndVersion>,
}

/// The virtual methods of the base class, as the manager implements them. It
/// borrows the parts of the manager that they use, so that the base class can
/// be called at the same time.
struct V5Hooks<'a> {
    backoff: &'a mut BackoffEntry<'static>,
    histograms: &'a Histograms,
}

impl UpdateProtocolHooks for V5Hooks<'_> {
    /// The base class does not call this. The manager's own
    /// `schedule_next_update` is the override that the C++ class has, and it
    /// does the scheduling.
    fn schedule_next_update(&mut self, _store_state_map: Box<StoreStateMap>) {}

    fn reset_update_errors(&mut self) {
        self.backoff.reset();
    }

    fn get_next_back_off_interval(&mut self) -> TimeDelta {
        self.backoff.inform_of_request(false);
        self.backoff.get_time_until_release()
    }

    fn record_protocol_specific_next_update_interval(&mut self, interval: TimeDelta) {
        self.histograms.record(
            "SafeBrowsing.V5Update.NextUpdateInterval",
            interval.in_millis(),
        );
    }
}

/// The dependencies of the manager that come from the process.
pub struct V5UpdateDeps {
    /// The factory of the network requests of the base class.
    pub url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    /// The random numbers of the first interval.
    pub random: Rc<dyn Random>,
    /// The clock of `base::Time::Now()` and `base::TimeTicks::Now()`.
    pub clock: Rc<dyn Clock>,
    /// Starts the update requests.
    pub request_factory: Box<dyn UpdateRequestFactory>,
    /// The feature flags of the process. The list names depend on
    /// `LOCAL_LISTS_USE_S_BV5`.
    pub features: Rc<FeatureList>,
    /// The value of `google_apis::GetAPIKey()`. An empty key is not sent.
    pub api_key: String,
}

/// `V5UpdateProtocolManager`: the list updates of the V5 protocol.
pub struct V5UpdateProtocolManager {
    /// The base class, `SBUpdateProtocolManager`.
    base: SBUpdateProtocolManager,
    /// The feature flags of the process.
    features: Rc<FeatureList>,
    /// The API key that the request URL carries.
    api_key: String,
    /// `update_callback_`: called when an update completes.
    update_callback: V5UpdateCallback,
    /// The deadline of `update_timer_`, shared with the base class.
    update_deadline: Rc<Cell<Option<TimeTicks>>>,
    /// The lists of the scheduled update, which the update timer passes on.
    scheduled: Option<Vec<ListIdentifierAndVersion>>,
    /// The deadline of the timeout of the request in flight, when there is one.
    timeout_deadline: Option<TimeTicks>,
    /// `request_`: the request in flight.
    pending: Option<PendingUpdate>,
    /// `backoff_entry_`: enforces the exponential backoff on update requests.
    backoff_entry: BackoffEntry<'static>,
    /// The clock of the timers and of the requests.
    clock: Rc<dyn Clock>,
    /// Starts the update requests.
    request_factory: Box<dyn UpdateRequestFactory>,
    /// The histograms that the manager records.
    histograms: Histograms,
}

impl V5UpdateProtocolManager {
    /// `V5UpdateProtocolManager(url_loader_factory, config, update_callback)`.
    /// It does not schedule updates: the owner does that when it is ready to
    /// process them. `command_line` is the process command line, which the base
    /// class reads for the first interval, and `None` when it is not
    /// initialized.
    pub fn new(
        config: SbProtocolConfig,
        update_callback: V5UpdateCallback,
        command_line: Option<&CommandLine>,
        deps: V5UpdateDeps,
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
            features: deps.features,
            api_key: deps.api_key,
            update_callback,
            update_deadline,
            scheduled: None,
            timeout_deadline: None,
            pending: None,
            backoff_entry: BackoffEntry::with_shared_clock(
                &V5_UPDATE_BACKOFF_POLICY,
                deps.clock.clone(),
            ),
            clock: deps.clock,
            request_factory: deps.request_factory,
            histograms: histograms(),
        }
    }

    /// `IsUpdateScheduled()`: whether another update is scheduled.
    pub fn is_update_scheduled(&self) -> bool {
        self.base.is_update_scheduled()
    }

    /// `ScheduleNextUpdate(store_state_map)`: schedules the next update without
    /// backoff. `store_state_map` holds the version of each list.
    ///
    /// # Panics
    ///
    /// Panics if `store_state_map` is empty, as the C++ `CHECK` does.
    pub fn schedule_next_update(&mut self, store_state_map: StoreStateMap) {
        assert!(!store_state_map.is_empty());
        let mapping = store_state_map
            .into_iter()
            .map(|(list_identifier, list_version)| {
                ListIdentifierAndVersion::new(list_identifier, list_version)
            })
            .collect();
        self.schedule_next_update_internal(false, mapping);
    }

    /// `ScheduleNextUpdateInternal(back_off, mapping)`.
    ///
    /// # Panics
    ///
    /// Panics if updates are disabled and one is scheduled, as the C++ `CHECK`
    /// does.
    fn schedule_next_update_internal(
        &mut self,
        back_off: bool,
        mapping: Vec<ListIdentifierAndVersion>,
    ) {
        if self.base.config.disable_auto_update {
            assert!(!self.base.is_update_scheduled());
            return;
        }

        // Schedule the new update.
        let interval = self.get_next_update_interval(back_off);
        self.schedule_next_update_after_interval(interval, mapping);
    }

    /// `GetNextUpdateInterval(back_off)` of the base class, with the hooks of
    /// this manager.
    fn get_next_update_interval(&mut self, back_off: bool) -> TimeDelta {
        let mut hooks = V5Hooks {
            backoff: &mut self.backoff_entry,
            histograms: &self.histograms,
        };
        self.base.get_next_update_interval(&mut hooks, back_off)
    }

    /// `ScheduleNextUpdateAfterInterval(interval, mapping)`.
    ///
    /// # Panics
    ///
    /// Panics if `interval` is negative, as the C++ `CHECK` does.
    fn schedule_next_update_after_interval(
        &mut self,
        interval: TimeDelta,
        mapping: Vec<ListIdentifierAndVersion>,
    ) {
        assert!(interval >= TimeDelta::default());
        self.base.next_update_time = Some(self.clock.now() + interval);
        // Unschedule any current timer, and start the new one.
        self.update_deadline
            .set(Some(self.clock.now_ticks() + interval));
        self.scheduled = Some(mapping);
    }

    /// `GetBase64SerializedUpdateRequestProto(mapping)`: the list names and
    /// versions in a `BatchGetHashListsRequest`, serialized and base64url
    /// encoded with padding. A version that is empty is not sent.
    fn get_base64_serialized_update_request_proto(
        features: &FeatureList,
        mapping: &[ListIdentifierAndVersion],
    ) -> String {
        let mut request = BatchGetHashListsRequest::default();
        for entry in mapping {
            request
                .names
                .push(get_v5_list_name(features, &entry.list_identifier));
            if !entry.list_version.is_empty() {
                request.version.push(entry.list_version.clone());
            }
        }

        // Serialize and base64 encode.
        let serialized = request.encode();
        base64url_encode(&serialized, true)
    }

    /// `IssueUpdateRequest(mapping)`: generates the URL for the update request,
    /// and issues it for the requested lists.
    ///
    /// # Panics
    ///
    /// Panics if a request is already pending, as the C++ `CHECK` does.
    fn issue_update_request(&mut self, mapping: Vec<ListIdentifierAndVersion>) {
        // There must not already be an update request pending.
        assert!(self.pending.is_none());

        let request_base64 =
            Self::get_base64_serialized_update_request_proto(&self.features, &mapping);
        let mut spec_url = format!(
            "{}/hashLists:batchGet?$req={}&$ct=application/x-protobuf",
            get_sb_v5_url_prefix(),
            request_base64
        );
        if !self.api_key.is_empty() {
            spec_url.push_str("&key=");
            spec_url.push_str(&escape_query_param_value(self.api_key.as_bytes(), true));
        }
        let url = GURL::from_bytes(&Url::default(), spec_url.as_bytes());

        let mut headers = HttpRequestHeaders::default();
        SbProtocolManagerUtil::set_v5_user_agent_header(&mut headers, &self.base.config);
        let spec = UpdateRequestSpec {
            url,
            headers,
            disable_cache: true,
            omit_credentials: true,
        };

        let request_start_time = self.clock.now_ticks();
        let request = self.request_factory.start(spec);
        self.pending = Some(PendingUpdate {
            request,
            request_start_time,
            mapping,
        });
        self.base.request = Some(Box::new(PendingMarker));

        // The request times out after the longest update wait.
        self.timeout_deadline =
            Some(request_start_time + TimeDelta::from_secs(TIMER_UPDATE_WAIT_SEC_MAX));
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
                let Some(mapping) = self.scheduled.take() else {
                    return false;
                };
                self.issue_update_request(mapping);
                true
            }
            _ => false,
        }
    }

    /// Runs the timeout of the request in flight when its deadline has passed.
    /// The request completes with `ERR_TIMED_OUT`, as the C++ loader does.
    /// Returns whether it ran.
    pub fn run_timeout_if_due(&mut self) -> bool {
        match self.timeout_deadline {
            Some(deadline) if deadline <= self.clock.now_ticks() => {
                self.complete_request(ERR_TIMED_OUT, 0, None);
                true
            }
            _ => false,
        }
    }

    /// `OnURLLoaderComplete`: the request completed with `response_body`, or
    /// without a body when the download failed. The network error and the
    /// response code come from the request.
    pub fn on_url_loader_complete(&mut self, response_body: Option<Vec<u8>>) {
        let Some(pending) = self.pending.as_ref() else {
            debug_assert!(false, "a response without a pending request");
            return;
        };
        let net_error = pending.request.net_error();
        let response_code = pending.request.response_code();
        self.complete_request(net_error, response_code, response_body);
    }

    /// Ends the request in flight with the given result. The parsed lists go to
    /// the update callback. Otherwise the next update is scheduled with backoff.
    fn complete_request(
        &mut self,
        net_error: i32,
        response_code: i32,
        response_body: Option<Vec<u8>>,
    ) {
        let Some(PendingUpdate {
            request,
            request_start_time,
            mapping,
        }) = self.pending.take()
        else {
            return;
        };
        self.timeout_deadline = None;
        self.base.request = None;

        let result = self.on_url_loader_complete_internal(
            request_start_time,
            net_error,
            response_code,
            response_body.as_deref(),
            &mapping,
        );
        drop(request);

        match result {
            Ok(parsed) => {
                self.histograms.record(
                    "SafeBrowsing.V5Update.Result",
                    V5OperationResult::Success as i64,
                );
                // Set the next update interval based on the minimum wait duration
                // across lists.
                self.base.next_update_interval = parsed.minimum_wait_duration;
                // The caller updates its state now, based on the parsed response.
                // The host schedules the next update after this returns.
                (self.update_callback)(parsed.hash_list_map);
            }
            Err(error) => {
                self.histograms
                    .record("SafeBrowsing.V5Update.Result", error as i64);
                self.schedule_next_update_internal(true, mapping);
            }
        }
    }

    /// `OnURLLoaderCompleteInternal`: records the network result, and returns
    /// the parsed response or the error.
    fn on_url_loader_complete_internal(
        &mut self,
        request_start_time: TimeTicks,
        net_error: i32,
        response_code: i32,
        response_body: Option<&[u8]>,
        mapping: &[ListIdentifierAndVersion],
    ) -> Result<ParsedResponse, V5OperationResult> {
        let timed_out = net_error == ERR_TIMED_OUT;
        record_http_response_or_error_code(
            &self.histograms,
            "SafeBrowsing.V5Update.Network.Result",
            net_error,
            response_code,
        );
        if !timed_out {
            // v4 did not set a timeout within the network request directly, so we
            // omit it here for a fair comparison between v4 and v5.
            record_http_response_or_error_code(
                &self.histograms,
                "SafeBrowsing.SBUpdate.Network.Result",
                net_error,
                response_code,
            );
        }
        self.base.record_network_time_histograms(
            "SafeBrowsing.V5Update.Network.Time",
            request_start_time,
        );
        self.histograms.record(
            "SafeBrowsing.V5Update.Network.TimedOut",
            i64::from(timed_out),
        );
        self.histograms.record(
            "SafeBrowsing.SBUpdate.Network.TimedOut",
            i64::from(timed_out),
        );

        // Used for the debugging page of Safe Browsing.
        self.base.last_response_code = response_code;
        self.base.last_response_time = self.clock.now();

        // Return early if hit a net error or an http error.
        if net_error != NET_OK {
            record_sb_update_result(&self.histograms, V4OperationResult::NetworkError);
            return Err(V5OperationResult::NetworkError);
        }
        if response_code != HTTP_OK {
            record_sb_update_result(&self.histograms, V4OperationResult::HttpError);
            return Err(V5OperationResult::HttpError);
        }

        record_sb_update_result(&self.histograms, V4OperationResult::Status200);
        self.reset_update_errors();
        let parsed_response = self.parse_update_response(response_body, mapping);
        self.histograms.record(
            "SafeBrowsing.V5Update.Parse.Result",
            match &parsed_response {
                Ok(_) => V5ParseResult::Success as i64,
                Err(error) => *error as i64,
            },
        );
        let size_kb = response_body.map_or(0, <[u8]>::len) / 1024;
        self.histograms
            .record("SafeBrowsing.V5Update.ResponseSizeKB", size_kb as i64);
        self.histograms
            .record("SafeBrowsing.SBUpdate.ResponseSizeKB", size_kb as i64);
        match parsed_response {
            Ok(parsed) => Ok(parsed),
            Err(_) => {
                record_sb_update_result(&self.histograms, V4OperationResult::ParseError);
                Err(V5OperationResult::ParseError)
            }
        }
    }

    /// `ResetUpdateErrors()`: clears the backoff after a response.
    fn reset_update_errors(&mut self) {
        self.backoff_entry.reset();
    }

    /// `ParseUpdateResponse`: parses the response as a
    /// `BatchGetHashListsResponse`, and checks it against the requested lists.
    /// Returns the lists by `ListIdentifier`, and the minimum wait across them,
    /// capped at 7 days.
    ///
    /// Returns `Err(MismatchedSizeError)` when no list was requested, since
    /// there is then no minimum wait to return.
    fn parse_update_response(
        &self,
        response_body: Option<&[u8]>,
        mapping: &[ListIdentifierAndVersion],
    ) -> Result<ParsedResponse, V5ParseResult> {
        let data = match response_body {
            Some(data) if !data.is_empty() => data,
            _ => return Err(V5ParseResult::ParseFromStringError),
        };
        let server_response = BatchGetHashListsResponse::decode(data)
            .map_err(|_| V5ParseResult::ParseFromStringError)?;

        if mapping.len() != server_response.hash_lists.len() {
            return Err(V5ParseResult::MismatchedSizeError);
        }
        let mut parsed_response = HashMap::new();
        let mut overall_minimum_wait_duration: Option<TimeDelta> = None;
        // The v5 API sends back the lists in the same order as requested.
        for (hash_list, entry) in server_response.hash_lists.into_iter().zip(mapping) {
            let list_identifier = entry.list_identifier;

            if hash_list.name.is_empty()
                || hash_list.name != get_v5_list_name(&self.features, &list_identifier)
            {
                return Err(V5ParseResult::MismatchedNameError);
            }

            let expected_hash_prefix_length: PrefixSize =
                get_v5_list_prefix_size(&self.features, &list_identifier);
            let actual_hash_prefix_length: Option<PrefixSize> =
                match &hash_list.compressed_additions {
                    Some(HashList_CompressedAdditionsOneof::AdditionsFourBytes(_)) => Some(4),
                    Some(HashList_CompressedAdditionsOneof::AdditionsEightBytes(_)) => Some(8),
                    Some(HashList_CompressedAdditionsOneof::AdditionsSixteenBytes(_)) => Some(16),
                    Some(HashList_CompressedAdditionsOneof::AdditionsThirtyTwoBytes(_)) => Some(32),
                    None => None,
                };
            if actual_hash_prefix_length.is_some_and(|actual| actual != expected_hash_prefix_length)
            {
                return Err(V5ParseResult::MismatchedPrefixLengthError);
            }

            let validation_result = validate_hash_list(&hash_list);
            self.histograms.record(
                "SafeBrowsing.V5Update.RiceInputValidationResult",
                validation_result as i64,
            );
            if validation_result != V5InputValidationResult::Success {
                return Err(V5ParseResult::InvalidRiceFieldError);
            }

            let has_additions = hash_list.compressed_additions.is_some();
            let has_removals = hash_list.compressed_removals.is_some();
            let has_changes = has_additions || has_removals;

            let expected_checksum = &hash_list.sha256_checksum;
            if has_changes && expected_checksum.is_empty() {
                return Err(V5ParseResult::ChecksumMissingError);
            }
            if !expected_checksum.is_empty() && expected_checksum.len() != SHA256_SIZE {
                return Err(V5ParseResult::ChecksumSizeError);
            }

            // Save off the smallest `minimum_wait_duration` across lists, capped at
            // `MAX_UPDATE_WAIT_DURATION`, and use that to determine when next to
            // trigger an update request.
            let list_minimum_wait_duration = match hash_list.minimum_wait_duration.as_ref() {
                Some(duration) => {
                    // Per `Duration`, non-zero `seconds` and `nanos` must have the
                    // same sign, so either field being negative indicates a
                    // negative or malformed duration.
                    if duration.seconds < 0 || duration.nanos < 0 {
                        return Err(V5ParseResult::NegativeDurationError);
                    }
                    let nanos_as_micros = i64::from(duration.nanos) / 1000;
                    let wait = TimeDelta::from_secs(duration.seconds)
                        + TimeDelta::from_micros(nanos_as_micros);
                    if wait > MAX_UPDATE_WAIT_DURATION {
                        MAX_UPDATE_WAIT_DURATION
                    } else {
                        wait
                    }
                }
                // If minimum_wait_duration is unset, clients are expected to fetch
                // immediately. The server's response is respected, and the case is
                // recorded below.
                None => TimeDelta::default(),
            };
            overall_minimum_wait_duration = Some(match overall_minimum_wait_duration {
                Some(current) if current <= list_minimum_wait_duration => current,
                _ => list_minimum_wait_duration,
            });

            parsed_response.insert(list_identifier, hash_list);
        }

        let Some(overall_minimum_wait_duration) = overall_minimum_wait_duration else {
            return Err(V5ParseResult::MismatchedSizeError);
        };
        self.histograms.record(
            "SafeBrowsing.V5Update.UnexpectedMinimumWaitDuration",
            i64::from(overall_minimum_wait_duration == TimeDelta::default()),
        );
        Ok(ParsedResponse {
            hash_list_map: parsed_response,
            minimum_wait_duration: overall_minimum_wait_duration,
        })
    }
}

#[cfg(test)]
#[path = "v5_update_protocol_manager_tests.rs"]
mod tests;
