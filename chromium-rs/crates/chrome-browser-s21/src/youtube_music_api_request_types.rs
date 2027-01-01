// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/youtube_music/youtube_music_api_request_types.{h,cc}`.
//!
//! The request payloads are built as JSON dictionaries in the same key order
//! and with the same value strings as the C++. [`SignedRequest`] is the C++
//! abstract class, with the three methods that its subclass must give as
//! [`UrlFetchRequestHooks`] argument of [`SignedRequest::new`].

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    parse_json, HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use url_s2::gurl::GURL;

/// `PlaybackQueuePrepareRequestPayload`: the body of the request that prepares
/// the playback queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackQueuePrepareRequestPayload {
    /// `playable_id`. Must not be empty when the payload is written.
    pub playable_id: String,
    /// `explicit_filter`.
    pub explicit_filter: Option<ExplicitFilter>,
    /// `shuffle_mode`.
    pub shuffle_mode: Option<ShuffleMode>,
}

/// `PlaybackQueuePrepareRequestPayload::ExplicitFilter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplicitFilter {
    /// `kNone`.
    None,
    /// `kBestEffort`.
    BestEffort,
}

/// `PlaybackQueuePrepareRequestPayload::ShuffleMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShuffleMode {
    /// `kUnspecified`.
    Unspecified,
    /// `kOff`.
    Off,
    /// `kOn`.
    On,
}

impl PlaybackQueuePrepareRequestPayload {
    /// The constructor.
    pub fn new(
        playable_id: String,
        explicit_filter: Option<ExplicitFilter>,
        shuffle_mode: Option<ShuffleMode>,
    ) -> Self {
        Self {
            playable_id,
            explicit_filter,
            shuffle_mode,
        }
    }

    /// `ToJson`.
    ///
    /// # Panics
    ///
    /// Panics if `playable_id` is empty.
    pub fn to_json(&self) -> String {
        let mut root = Dict::new();
        assert!(!self.playable_id.is_empty());
        root.insert(
            "playableId".to_string(),
            Value::String(self.playable_id.clone()),
        );
        if let Some(explicit_filter) = self.explicit_filter {
            root.insert(
                "explicitFilter".to_string(),
                Value::String(get_explicit_filter_value(explicit_filter).to_string()),
            );
        }
        if let Some(shuffle_mode) = self.shuffle_mode {
            root.insert(
                "shuffleMode".to_string(),
                Value::String(get_shuffle_mode_value(shuffle_mode).to_string()),
            );
        }
        Value::Dict(root).to_json()
    }
}

/// `PlaybackQueueNextRequestPayload`: all fields are optional, so it is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaybackQueueNextRequestPayload;

impl PlaybackQueueNextRequestPayload {
    /// `ToJson`: always the empty dictionary.
    pub fn to_json(&self) -> String {
        Value::Dict(Dict::new()).to_json()
    }
}

/// `ReportPlaybackRequestPayload`: the body of the request that reports the
/// playback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportPlaybackRequestPayload {
    /// `params`.
    pub params: ReportPlaybackParams,
}

/// `ReportPlaybackRequestPayload::Params`. The C++ constructor only sets the
/// fields, so this struct is built with a struct literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportPlaybackParams {
    /// `initial_report`.
    pub initial_report: bool,
    /// `playback_reporting_token`.
    pub playback_reporting_token: String,
    /// `client_current_time`.
    pub client_current_time: Time,
    /// `playback_start_offset`.
    pub playback_start_offset: TimeDelta,
    /// `media_time_current`.
    pub media_time_current: TimeDelta,
    /// `connection_type`.
    pub connection_type: ConnectionType,
    /// `playback_state`.
    pub playback_state: PlaybackState,
    /// `watch_time_segments`.
    pub watch_time_segments: Vec<WatchTimeSegment>,
}

/// `ReportPlaybackRequestPayload::PlaybackState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    /// `kUnspecified`.
    Unspecified,
    /// `kPlaying`.
    Playing,
    /// `kPaused`.
    Paused,
    /// `kCompleted`.
    Completed,
}

/// `ReportPlaybackRequestPayload::ConnectionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionType {
    /// `kUnspecified`.
    Unspecified,
    /// `kActiveUncategorized`.
    ActiveUncategorized,
    /// `kNone`.
    None,
    /// `kWifi`.
    Wifi,
    /// `kCellular2g`.
    Cellular2g,
    /// `kCellular3g`.
    Cellular3g,
    /// `kCellular4g`.
    Cellular4g,
    /// `kCellularUnknown`.
    CellularUnknown,
    /// `kDisco`.
    Disco,
    /// `kWifiMetered`.
    WifiMetered,
    /// `kCellular5gSa`.
    Cellular5gSa,
    /// `kCellular5gNsa`.
    Cellular5gNsa,
    /// `kWired`.
    Wired,
    /// `kInvalid`.
    Invalid,
}

/// `ReportPlaybackRequestPayload::WatchTimeSegment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchTimeSegment {
    /// `media_time_start`.
    pub media_time_start: TimeDelta,
    /// `media_time_end`. Must be after `media_time_start`.
    pub media_time_end: TimeDelta,
    /// `client_start_time`.
    pub client_start_time: Time,
}

impl ReportPlaybackRequestPayload {
    /// The constructor.
    ///
    /// # Panics
    ///
    /// Panics if a watch time segment does not end after it starts.
    pub fn new(params: ReportPlaybackParams) -> Self {
        for segment in &params.watch_time_segments {
            assert!(segment.media_time_start < segment.media_time_end);
        }
        Self { params }
    }

    /// `ToJson`.
    ///
    /// # Panics
    ///
    /// Panics if `playback_reporting_token` is empty.
    pub fn to_json(&self) -> String {
        let params = &self.params;
        assert!(!params.playback_reporting_token.is_empty());

        let mut root = Dict::new();
        root.insert(
            "playbackReportingToken".to_string(),
            Value::String(params.playback_reporting_token.clone()),
        );
        root.insert(
            "clientCurrentTime".to_string(),
            Value::String(format_time_as_iso8601(params.client_current_time)),
        );
        root.insert(
            "playbackStartOffset".to_string(),
            Value::String(get_time_delta_string(params.playback_start_offset)),
        );
        root.insert(
            "mediaTimeCurrent".to_string(),
            Value::String(get_time_delta_string(params.media_time_current)),
        );
        root.insert(
            "playbackState".to_string(),
            Value::String(get_playback_state_value(params.playback_state).to_string()),
        );

        if params.initial_report {
            let mut start_data = Dict::new();
            start_data.insert(
                "connectionType".to_string(),
                Value::String(get_connection_type_value(params.connection_type).to_string()),
            );
            root.insert("playbackStartData".to_string(), Value::Dict(start_data));
        }

        if !params.watch_time_segments.is_empty() {
            let mut segment_list: List = Vec::new();
            for segment in &params.watch_time_segments {
                let mut dict = Dict::new();
                dict.insert(
                    "mediaTimeStart".to_string(),
                    Value::String(get_time_delta_string(segment.media_time_start)),
                );
                dict.insert(
                    "mediaTimeEnd".to_string(),
                    Value::String(get_time_delta_string(segment.media_time_end)),
                );
                dict.insert(
                    "clientStartTime".to_string(),
                    Value::String(format_time_as_iso8601(segment.client_start_time)),
                );
                dict.insert(
                    "connectionType".to_string(),
                    Value::String(get_connection_type_value(params.connection_type).to_string()),
                );
                segment_list.push(Value::Dict(dict));
            }
            root.insert("watchTimeSegments".to_string(), Value::List(segment_list));
        }

        Value::Dict(root).to_json()
    }
}

/// `SignedRequest::Hooks`: the subclass part of [`SignedRequest`], which the
/// C++ leaves abstract. `E` gives the URL, the error mapping and the prepare
/// step, and this type adds the POST method and the signing headers.
struct SignedRequestHooks<E: UrlFetchRequestHooks> {
    endpoint: E,
    headers: RefCell<Vec<String>>,
}

impl<E: UrlFetchRequestHooks> UrlFetchRequestHooks for SignedRequestHooks<E> {
    fn prepare(
        &self,
        base: &UrlFetchRequestBase,
        callback: google_apis_common_s1::base_requests::PrepareCallback,
    ) {
        self.endpoint.prepare(base, callback);
    }

    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        response_head: Option<&URLResponseHead>,
        response_file: PathBuf,
        response_body: Vec<u8>,
    ) {
        self.endpoint
            .process_url_fetch_results(base, response_head, response_file, response_body);
    }

    fn run_callback_on_premature_failure(&self, base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.endpoint.run_callback_on_premature_failure(base, code);
    }

    fn get_url(&self) -> GURL {
        self.endpoint.get_url()
    }

    fn map_reason_to_error(&self, code: ApiErrorCode, reason: &str) -> ApiErrorCode {
        self.endpoint.map_reason_to_error(code, reason)
    }

    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        self.endpoint.is_successful_error_code(error)
    }

    /// Signed requests must have a body, so they are always POSTs.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// # Panics
    ///
    /// Panics if no signing headers were set.
    fn get_extra_request_headers(&self) -> Vec<String> {
        let headers = self.headers.borrow();
        assert!(!headers.is_empty());
        headers.clone()
    }
}

/// `SignedRequest`: a request whose payload is signed with a client
/// certificate. The signing headers are computed asynchronously, so they are
/// set before the request begins.
pub struct SignedRequest<E: UrlFetchRequestHooks + 'static> {
    hooks: Rc<SignedRequestHooks<E>>,
    base: UrlFetchRequestBase,
}

impl<E: UrlFetchRequestHooks + 'static> SignedRequest<E> {
    /// The constructor. `endpoint` is the subclass of the C++ class.
    pub fn new(sender: Rc<dyn RequestSender>, endpoint: E) -> Self {
        let hooks = Rc::new(SignedRequestHooks {
            endpoint,
            headers: RefCell::new(Vec::new()),
        });
        let base = UrlFetchRequestBase::new(
            sender,
            Rc::clone(&hooks) as Rc<dyn UrlFetchRequestHooks>,
            None,
            None,
        );
        Self { hooks, base }
    }

    /// The `UrlFetchRequestBase` part of the request.
    pub fn base(&self) -> &UrlFetchRequestBase {
        &self.base
    }

    /// `SetSigningHeaders`: the headers are `Name: value` lines.
    pub fn set_signing_headers(&self, headers: Vec<String>) {
        *self.hooks.headers.borrow_mut() = headers;
    }
}

/// `ApiError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    /// `error_code`.
    pub error_code: ApiErrorCode,
    /// A localized error string, if the response includes one.
    pub error_message: String,
}

/// `ParseErrorJson`: the localized error message of the error JSON, or an empty
/// string if there is none. The body is bytes, as the network gives it.
pub fn parse_error_json(response_body: &[u8]) -> String {
    const ERROR_KEY: &str = "error";
    const DETAILS_KEY: &str = "details";
    const TYPE_KEY: &str = "@type";
    const LOCALIZED_MESSAGE: &str = "type.googleapis.com/google.rpc.LocalizedMessage";
    const MESSAGE_KEY: &str = "message";

    let Some(value) = parse_json(response_body) else {
        return String::new();
    };
    let Some(root) = value.as_dict() else {
        return String::new();
    };
    let Some(error) = root.get(ERROR_KEY).and_then(Value::as_dict) else {
        return String::new();
    };
    let Some(details) = error.get(DETAILS_KEY).and_then(Value::as_list) else {
        return String::new();
    };

    for detail in details {
        let Some(detail_dict) = detail.as_dict() else {
            continue;
        };
        let type_ = detail_dict.get(TYPE_KEY).and_then(Value::as_str);
        if type_ != Some(LOCALIZED_MESSAGE) {
            continue;
        }
        // This is the localized message detail.
        return detail_dict
            .get(MESSAGE_KEY)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
    }

    // No detail with the right type was found.
    String::new()
}

fn get_explicit_filter_value(explicit_filter: ExplicitFilter) -> &'static str {
    match explicit_filter {
        ExplicitFilter::None => "none",
        ExplicitFilter::BestEffort => "besteffort",
    }
}

fn get_shuffle_mode_value(shuffle_mode: ShuffleMode) -> &'static str {
    match shuffle_mode {
        ShuffleMode::Unspecified => "SHUFFLE_MODE_UNSPECIFIED",
        ShuffleMode::Off => "OFF",
        ShuffleMode::On => "ON",
    }
}

fn get_connection_type_value(connection_type: ConnectionType) -> &'static str {
    match connection_type {
        ConnectionType::Unspecified => "CONNECTION_TYPE_UNSPECIFIED",
        ConnectionType::ActiveUncategorized => "CONNECTION_TYPE_ACTIVE_UNCATEGORIZED",
        ConnectionType::None => "CONNECTION_TYPE_NONE",
        ConnectionType::Wifi => "CONNECTION_TYPE_WIFI",
        ConnectionType::Cellular2g => "CONNECTION_TYPE_CELLULAR_2G",
        ConnectionType::Cellular3g => "CONNECTION_TYPE_CELLULAR_3G",
        ConnectionType::Cellular4g => "CONNECTION_TYPE_CELLULAR_4G",
        ConnectionType::CellularUnknown => "CONNECTION_TYPE_CELLULAR_UNKNOWN",
        ConnectionType::Disco => "CONNECTION_TYPE_DISCO",
        ConnectionType::WifiMetered => "CONNECTION_TYPE_WIFI_METERED",
        ConnectionType::Cellular5gSa => "CONNECTION_TYPE_CELLULAR_5G_SA",
        ConnectionType::Cellular5gNsa => "CONNECTION_TYPE_CELLULAR_5G_NSA",
        ConnectionType::Wired => "CONNECTION_TYPE_WIRED",
        ConnectionType::Invalid => "CONNECTION_TYPE_INVALID",
    }
}

fn get_playback_state_value(playback_state: PlaybackState) -> &'static str {
    match playback_state {
        PlaybackState::Unspecified => "PLAYBACK_STATE_UNSPECIFIED",
        PlaybackState::Playing => "PLAYBACK_STATE_PLAYING",
        PlaybackState::Paused => "PLAYBACK_STATE_PAUSED",
        PlaybackState::Completed => "PLAYBACK_STATE_COMPLETED",
    }
}

/// `GetTimeDeltaString`: the whole seconds, truncated, and an `s`.
fn get_time_delta_string(time_delta: TimeDelta) -> String {
    format!("{}s", time_delta.in_secs())
}

/// `base::TimeFormatAsIso8601(Time)` in GMT with milliseconds, which is
/// `YYYY-MM-DDTHH:MM:SS.sssZ`. Written here because `base/i18n` is not ported.
fn format_time_as_iso8601(time: Time) -> String {
    let micros_since_unix = time
        .since_origin()
        .in_micros()
        .saturating_sub(Time::UNIX_EPOCH.since_origin().in_micros());
    let millis = micros_since_unix.div_euclid(1_000);
    let days = millis.div_euclid(86_400_000);
    let ms_of_day = millis.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let hour = ms_of_day / 3_600_000;
    let minute = ms_of_day / 60_000 % 60;
    let second = ms_of_day / 1_000 % 60;
    let millisecond = ms_of_day % 1_000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millisecond:03}Z")
}

/// Converts days since 1970-01-01 to a proleptic Gregorian (year, month, day).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
