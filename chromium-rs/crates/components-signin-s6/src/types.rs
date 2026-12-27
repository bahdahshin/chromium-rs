// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/types.h`, with the definitions of
//! `components/feed/core/v2/public/public_types.cc` that it needs (the
//! `AccountInfo` functions and the display of `NetworkResponseInfo`), and the
//! debug stream serialization of `components/feed/core/v2/types.cc`.

use std::fmt;
use std::marker::PhantomData;

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::{Time, TimeDelta, TimeTicks};
use components_signin_s5::account_info::CoreAccountInfo;
use components_update_client_s1::version::Version;
use components_variations_s2::channel::Channel;
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_s2::gurl::GURL;

/// `feed::AccountInfo`: the gaia id and the email of the account that a
/// request is made for. Both are empty when the user is signed out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountInfo {
    pub gaia: GaiaId,
    pub email: String,
}

impl AccountInfo {
    /// `AccountInfo(const GaiaId& gaia, const std::string& email)`.
    pub fn new(gaia: GaiaId, email: String) -> Self {
        Self { gaia, email }
    }

    /// `AccountInfo::IsEmpty`. The gaia id and the email are empty together.
    pub fn is_empty(&self) -> bool {
        debug_assert_eq!(self.gaia.empty(), self.email.is_empty());
        self.gaia.empty()
    }
}

impl From<CoreAccountInfo> for AccountInfo {
    /// `AccountInfo(CoreAccountInfo account_info)`.
    fn from(account_info: CoreAccountInfo) -> Self {
        Self {
            gaia: account_info.gaia,
            email: account_info.email,
        }
    }
}

impl fmt::Display for AccountInfo {
    /// `operator<<(std::ostream&, const AccountInfo&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("signed-out");
        }
        write!(f, "{}:{}", self.gaia, self.email)
    }
}

/// `feed::AccountTokenFetchStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountTokenFetchStatus {
    #[default]
    Unspecified = 0,
    Success = 1,
    UnexpectedAccount = 2,
    TimedOut = 3,
}

/// `feed::ChromeInfo`. The C++ `channel{}` is value-initialized, which is
/// `Channel::Unknown` here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromeInfo {
    pub channel: Channel,
    pub version: Version,
    pub user_feedback_allowed_pref_key: String,
}

impl Default for ChromeInfo {
    fn default() -> Self {
        Self {
            channel: Channel::Unknown,
            version: Version::default(),
            user_feedback_allowed_pref_key: String::new(),
        }
    }
}

/// `feed::DisplayMetrics`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DisplayMetrics {
    pub density: f32,
    pub width_pixels: u32,
    pub height_pixels: u32,
}

/// `base::IdTypeU32<Tag>`: a 32-bit id where 0 is the invalid id. The tag
/// keeps ids of different kinds apart, as the template does in C++.
pub struct IdTypeU32<Tag> {
    value: u32,
    _tag: PhantomData<fn() -> Tag>,
}

impl<Tag> IdTypeU32<Tag> {
    /// `IdTypeU32(uint32_t)`.
    pub const fn new(value: u32) -> Self {
        Self {
            value,
            _tag: PhantomData,
        }
    }

    /// `FromUnsafeValue(uint32_t)`.
    pub const fn from_unsafe_value(value: u32) -> Self {
        Self::new(value)
    }

    /// `GetUnsafeValue()`.
    pub const fn get_unsafe_value(self) -> u32 {
        self.value
    }

    /// `is_null()`: true for the invalid id, 0.
    pub const fn is_null(self) -> bool {
        self.value == 0
    }
}

impl<Tag> Default for IdTypeU32<Tag> {
    /// The default id is the invalid id, 0.
    fn default() -> Self {
        Self::new(0)
    }
}

impl<Tag> Clone for IdTypeU32<Tag> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> Copy for IdTypeU32<Tag> {}

impl<Tag> PartialEq for IdTypeU32<Tag> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<Tag> Eq for IdTypeU32<Tag> {}

impl<Tag> PartialOrd for IdTypeU32<Tag> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<Tag> Ord for IdTypeU32<Tag> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<Tag> std::hash::Hash for IdTypeU32<Tag> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<Tag> fmt::Debug for IdTypeU32<Tag> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value)
    }
}

/// Tag of [`EphemeralChangeId`].
#[derive(Debug)]
pub enum EphemeralChangeIdClass {}
/// Tag of [`SurfaceId`].
#[derive(Debug)]
pub enum SurfaceIdClass {}
/// Tag of [`ImageFetchId`].
#[derive(Debug)]
pub enum ImageFetchIdClass {}
/// Tag of [`NetworkRequestId`].
#[derive(Debug)]
pub enum NetworkRequestIdClass {}

/// `feed::EphemeralChangeId`.
pub type EphemeralChangeId = IdTypeU32<EphemeralChangeIdClass>;
/// `feed::SurfaceId`.
pub type SurfaceId = IdTypeU32<SurfaceIdClass>;
/// `feed::ImageFetchId`.
pub type ImageFetchId = IdTypeU32<ImageFetchIdClass>;
/// `feed::NetworkRequestId`.
pub type NetworkRequestId = IdTypeU32<NetworkRequestIdClass>;

/// `feed::NetworkResponseInfo`. The C++ default constructor and the copy
/// operations are the implicit ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetworkResponseInfo {
    pub status_code: i32,
    pub fetch_duration: TimeDelta,
    pub fetch_time: Time,
    pub bless_nonce: Vec<u8>,
    pub base_request_url: GURL,
    pub response_body_bytes: usize,
    pub encoded_size_bytes: usize,
    pub account_info: AccountInfo,
    pub account_token_fetch_status: AccountTokenFetchStatus,
    pub fetch_time_ticks: TimeTicks,
    pub loader_start_time_ticks: TimeTicks,
    pub response_header_names_and_values: Vec<Vec<u8>>,
}

impl fmt::Display for NetworkResponseInfo {
    /// `operator<<(std::ostream&, const NetworkResponseInfo&)`. The times are
    /// printed with their Debug format, not with the `base::Time` format.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "NetworkResponseInfo{{ status_code={} fetch_duration={:?} fetch_time={:?} bless_nonce={} base_request_url={} response_body_bytes={} account_info={}}}",
            self.status_code,
            self.fetch_duration,
            self.fetch_time,
            // Bytes that are not UTF-8 are shown as U+FFFD. The C++ stream writes them as they are.
            String::from_utf8_lossy(&self.bless_nonce),
            self.base_request_url,
            self.response_body_bytes,
            self.account_info,
        )
    }
}

/// `feed::NetworkResponse`. The body is binary data, so it is kept as bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkResponse {
    pub response_bytes: Vec<u8>,
    pub status_code: i32,
    pub response_header_names_and_values: Vec<Vec<u8>>,
}

impl NetworkResponse {
    /// `NetworkResponse(const std::string& response_bytes, int status_code)`.
    pub fn new(response_bytes: Vec<u8>, status_code: i32) -> Self {
        Self {
            response_bytes,
            status_code,
            response_header_names_and_values: Vec::new(),
        }
    }
}

/// `feed::DebugStreamData::kVersion`. Increment it when a field changes.
pub const DEBUG_STREAM_DATA_VERSION: i32 = 1;

/// `feed::DebugStreamData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugStreamData {
    pub fetch_info: Option<NetworkResponseInfo>,
    pub upload_info: Option<NetworkResponseInfo>,
    pub load_stream_status: Vec<u8>,
}

/// `feed::StreamKind`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StreamKind {
    #[default]
    Unknown = 0,
    ForYou = 1,
}

impl StreamKind {
    /// `StreamKind::kMaxValue`, an alias of the last kind.
    pub const MAX_VALUE: StreamKind = StreamKind::ForYou;
}

/// `feed::OpenActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenActionType {
    #[default]
    Default = 0,
    NewTab = 1,
    NewTabInGroup = 2,
}

/// `feed::TabGroupEnabledState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabGroupEnabledState {
    #[default]
    None = 0,
    Replaced = 1,
    Both = 2,
}

/// `PickleNetworkResponseInfo`.
fn pickle_network_response_info(value: &NetworkResponseInfo, pickle: &mut Pickle) {
    pickle.write_int(value.status_code);
    // `InMilliseconds()` gives an `int64_t`, which is written as `uint64_t`.
    pickle.write_u64(value.fetch_duration.in_millis() as u64);
    let since_epoch = TimeDelta::from_micros(
        value
            .fetch_time
            .since_origin()
            .in_micros()
            .saturating_sub(Time::UNIX_EPOCH.since_origin().in_micros()),
    );
    pickle.write_u64(since_epoch.in_millis() as u64);
    pickle.write_string(&value.bless_nonce);
    pickle.write_string(value.base_request_url.spec());
}

/// The clamped conversion of `base::ClampedNumeric<int64_t>(uint64_t)`.
fn clamp_to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// `UnpickleNetworkResponseInfo`. Returns `None` where the C++ returns false.
/// The bless nonce is kept as bytes, as the C++ `std::string` holds it.
fn unpickle_network_response_info(
    iterator: &mut PickleIterator<'_>,
) -> Option<NetworkResponseInfo> {
    let status_code = iterator.read_int()?;
    let fetch_duration_ms = iterator.read_u64()?;
    let fetch_time_ms = iterator.read_u64()?;
    let bless_nonce = iterator.read_string()?.to_vec();
    let base_request_url = iterator.read_string()?;
    let mut value = NetworkResponseInfo {
        status_code,
        bless_nonce,
        ..NetworkResponseInfo::default()
    };
    // `base::Milliseconds(uint64_t)` clamps a value above `INT64_MAX` to the
    // maximum, so a damaged value does not wrap to a negative delta.
    value.fetch_duration = TimeDelta::from_millis(clamp_to_i64(fetch_duration_ms));
    // `Time + TimeDelta` saturates in C++.
    value.fetch_time = Time::from_origin(TimeDelta::from_micros(
        Time::UNIX_EPOCH
            .since_origin()
            .in_micros()
            .saturating_add(TimeDelta::from_millis(clamp_to_i64(fetch_time_ms)).in_micros()),
    ));
    value.base_request_url = GURL::from_bytes(&url_parse_s1::Url::default(), base_request_url);
    Some(value)
}

/// `PickleOptionalNetworkResponseInfo`.
fn pickle_optional_network_response_info(value: &Option<NetworkResponseInfo>, pickle: &mut Pickle) {
    match value {
        Some(info) => {
            pickle.write_bool(true);
            pickle_network_response_info(info, pickle);
        }
        None => pickle.write_bool(false),
    }
}

/// `UnpickleOptionalNetworkResponseInfo`.
fn unpickle_optional_network_response_info(
    iterator: &mut PickleIterator<'_>,
) -> Option<Option<NetworkResponseInfo>> {
    if iterator.read_bool()? {
        Some(Some(unpickle_network_response_info(iterator)?))
    } else {
        Some(None)
    }
}

/// `PickleDebugStreamData`.
fn pickle_debug_stream_data(value: &DebugStreamData, pickle: &mut Pickle) {
    pickle.write_int(DEBUG_STREAM_DATA_VERSION);
    pickle_optional_network_response_info(&value.fetch_info, pickle);
    pickle_optional_network_response_info(&value.upload_info, pickle);
    pickle.write_string(&value.load_stream_status);
}

/// `UnpickleDebugStreamData`. The C++ reads the version first, and accepts the
/// data only when it is the current version.
fn unpickle_debug_stream_data(iterator: &mut PickleIterator<'_>) -> Option<DebugStreamData> {
    let version = iterator.read_int()?;
    if version != DEBUG_STREAM_DATA_VERSION {
        return None;
    }
    let fetch_info = unpickle_optional_network_response_info(iterator)?;
    let upload_info = unpickle_optional_network_response_info(iterator)?;
    let load_stream_status = iterator.read_string()?.to_vec();
    Some(DebugStreamData {
        fetch_info,
        upload_info,
        load_stream_status,
    })
}

/// `SerializeDebugStreamData`: the pickle, base64-encoded.
pub fn serialize_debug_stream_data(data: &DebugStreamData) -> String {
    let mut pickle = Pickle::new();
    pickle_debug_stream_data(data, &mut pickle);
    base64_encode(&pickle.as_bytes())
}

/// `DeserializeDebugStreamData`. Returns `None` when the text is not base64,
/// or when the pickle is not a current `DebugStreamData`.
pub fn deserialize_debug_stream_data(base64_encoded: &str) -> Option<DebugStreamData> {
    let binary_data = base64_decode(base64_encoded)?;
    let mut iterator = PickleIterator::with_data(&binary_data);
    unpickle_debug_stream_data(&mut iterator)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info_with_fetch(duration_ms: u64) -> NetworkResponseInfo {
        NetworkResponseInfo {
            status_code: 200,
            fetch_duration: TimeDelta::from_millis(duration_ms as i64),
            bless_nonce: b"nonce".to_vec(),
            response_body_bytes: 7,
            ..NetworkResponseInfo::default()
        }
    }

    #[test]
    fn debug_stream_data_round_trips() {
        let data = DebugStreamData {
            fetch_info: Some(info_with_fetch(1500)),
            upload_info: None,
            load_stream_status: b"loaded".to_vec(),
        };
        let text = serialize_debug_stream_data(&data);
        let decoded = deserialize_debug_stream_data(&text);
        assert_eq!(
            decoded.as_ref().map(|d| d.load_stream_status.as_slice()),
            Some(&b"loaded"[..])
        );
        let decoded = decoded.unwrap_or_default();
        assert_eq!(
            decoded.fetch_info.map(|i| i.fetch_duration),
            Some(TimeDelta::from_millis(1500))
        );
        assert_eq!(decoded.upload_info, None);
    }

    #[test]
    fn debug_stream_data_keeps_bytes_that_are_not_utf8() {
        // The C++ strings hold any bytes, so the bytes come back unchanged.
        let data = DebugStreamData {
            fetch_info: Some(NetworkResponseInfo {
                bless_nonce: vec![0xff, 0x00, 0xfe],
                ..NetworkResponseInfo::default()
            }),
            upload_info: None,
            load_stream_status: vec![0x80, 0xc0],
        };
        let text = serialize_debug_stream_data(&data);
        let decoded = deserialize_debug_stream_data(&text).unwrap_or_default();
        assert_eq!(decoded.load_stream_status, vec![0x80, 0xc0]);
        assert_eq!(
            decoded.fetch_info.map(|info| info.bless_nonce),
            Some(vec![0xff, 0x00, 0xfe])
        );
    }

    #[test]
    fn deserialize_rejects_other_version() {
        let mut pickle = Pickle::new();
        pickle.write_int(DEBUG_STREAM_DATA_VERSION + 1);
        pickle.write_bool(false);
        pickle.write_bool(false);
        pickle.write_string(b"");
        let text = base64_encode(&pickle.as_bytes());
        assert_eq!(deserialize_debug_stream_data(&text), None);
    }

    #[test]
    fn deserialize_clamps_damaged_duration() {
        // A duration above INT64_MAX is clamped to the maximum, as
        // base::Milliseconds(uint64_t) does, and is not wrapped to a negative value.
        let mut pickle = Pickle::new();
        pickle.write_int(DEBUG_STREAM_DATA_VERSION);
        pickle.write_bool(true);
        pickle.write_int(200);
        pickle.write_u64(u64::MAX);
        pickle.write_u64(0);
        pickle.write_string(b"");
        pickle.write_string(b"");
        pickle.write_bool(false);
        pickle.write_string(b"");
        let text = base64_encode(&pickle.as_bytes());
        let decoded = deserialize_debug_stream_data(&text).and_then(|d| d.fetch_info);
        let duration = decoded.map(|i| i.fetch_duration);
        assert_eq!(duration.map(|d| d.is_infinite()), Some(true));
    }

    #[test]
    fn deserialize_rejects_bad_base64() {
        assert_eq!(deserialize_debug_stream_data("not base64!"), None);
    }
}
