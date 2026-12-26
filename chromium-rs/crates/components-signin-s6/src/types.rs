// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/types.h`, with the definitions of
//! `components/feed/core/v2/public/public_types.cc` that it needs.

use std::fmt;
use std::marker::PhantomData;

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
    pub bless_nonce: String,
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
            self.bless_nonce,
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
    pub load_stream_status: String,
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
