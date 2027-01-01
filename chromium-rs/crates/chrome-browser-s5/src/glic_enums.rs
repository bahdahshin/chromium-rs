// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/glic_enums.{h,cc}`.
//!
//! The enums keep the values of the C++ code, since they are recorded in
//! histograms. Where the C++ enum has a `kMaxValue` entry, the associated
//! constant `MAX_VALUE` has the same value. An enum without explicit values
//! numbers its variants from 0, as in C++.

use std::fmt;

/// `glic::ZoomSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoomSource {
    Hotkey,
    HotkeyWithShift,
    Scroll,
}

impl ZoomSource {
    pub const MAX_VALUE: Self = Self::Scroll;
}

/// `glic::GlicHotkeyCleared`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicHotkeyCleared {
    DefaultGlobalWithGlobalScope = 0,
    DefaultGlobalWithLocalScope = 1,
    DefaultLocalWithGlobalScope = 2,
    DefaultLocalWithLocalScope = 3,
}

impl GlicHotkeyCleared {
    pub const MAX_VALUE: Self = Self::DefaultLocalWithLocalScope;
}

/// `glic::GlicHotkeyScopeChange`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicHotkeyScopeChange {
    DefaultGlobalToGlobal = 0,
    DefaultGlobalToLocal = 1,
    DefaultLocalToGlobal = 2,
    DefaultLocalToLocal = 3,
    NotMigrated = 4,
}

impl GlicHotkeyScopeChange {
    pub const MAX_VALUE: Self = Self::NotMigrated;
}

/// `glic::HotkeyUsage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyUsage {
    Default = 0,
    Custom = 1,
}

impl HotkeyUsage {
    pub const MAX_VALUE: Self = Self::Custom;
}

/// `glic::GlicGetContextFromTabError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicGetContextFromTabError {
    Unknown = 0,
    /// `kPermissionDeniedWindowNotShowing_DEPRECATED`.
    PermissionDeniedWindowNotShowingDeprecated = 1,
    TabNotFound = 2,
    PermissionDeniedContextPermissionNotEnabled = 3,
    PermissionDenied = 4,
    WebContentsChanged = 5,
    PageContextNotEligible = 6,
}

impl GlicGetContextFromTabError {
    pub const MAX_VALUE: Self = Self::PageContextNotEligible;
}

/// `glic::GlicFilteringResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicFilteringResult {
    AllowedFilteringDisabled = 0,
    BlockedInExclusionList = 1,
    AllowedWildcardInclusion = 2,
    AllowedInInclusionList = 3,
    BlockedNotInInclusionList = 4,
}

impl GlicFilteringResult {
    pub const MAX_VALUE: Self = Self::BlockedNotInInclusionList;
}

/// `glic::CannotActReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CannotActReason {
    None = 0,
    DisabledByPolicy = 1,
    AccountCapabilityIneligible = 2,
    AccountMissingChromeBenefits = 3,
    EnterpriseWithoutManagement = 4,
    ProviderUnsupported = 5,
}

impl CannotActReason {
    pub const MAX_VALUE: Self = Self::ProviderUnsupported;
}

/// `glic::GlicZoomAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicZoomAction {
    ZoomIn = 0,
    ZoomOut = 1,
    Reset = 2,
    ZoomInAtMax = 3,
    ZoomOutAtMin = 4,
}

impl GlicZoomAction {
    pub const MAX_VALUE: Self = Self::ZoomOutAtMin;
}

/// `glic::GlicProcessCounterAbuseVerdictResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicProcessCounterAbuseVerdictResult {
    Success = 0,
    InvalidVerdict = 1,
    NoInterstitialRequested = 2,
    UrlMismatch = 3,
    UnsupportedThreatType = 4,
    InterstitialSkippedAllowlist = 5,
}

impl GlicProcessCounterAbuseVerdictResult {
    pub const MAX_VALUE: Self = Self::InterstitialSkippedAllowlist;
}

/// `glic::EmbedderType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmbedderType {
    Unknown = 0,
    SidePanel = 1,
    Floaty = 2,
    Tab = 3,
}

impl EmbedderType {
    pub const MAX_VALUE: Self = Self::Tab;
}

/// `glic::ClientLoadState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientLoadState {
    Loading = 0,
    Ready = 1,
    Error = 2,
}

/// `operator<<(std::ostream&, ClientLoadState)`: writes the name of the state.
impl fmt::Display for ClientLoadState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Loading => f.write_str("kLoading"),
            Self::Ready => f.write_str("kReady"),
            Self::Error => f.write_str("kError"),
        }
    }
}

/// `glic::GuestState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GuestState {
    Loading = 0,
    Ready = 1,
    Login = 2,
    GuestError = 3,
    SecurityInterstitial = 4,
}

/// `glic::ClientLoadErrorReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientLoadErrorReason {
    Unknown = 0,
    Unavailable = 1,
    IneligibleAccount = 2,
    LocationMismatch = 3,
    DisabledByAdmin = 4,
    Offline = 5,
    SignIn = 6,
    CookieSyncFailed = 7,
    GuestLoadFailed = 8,
    GuestProcessGone = 9,
    ClientError = 10,
    ClientLoadTimeout = 11,
    WarmedTimeout = 12,
    GuestOriginBlocked = 13,
    GuestApiNotAllowed = 14,
    PendingProviderChange = 15,
    GuestHttpClientError = 16,
    GuestHttpServerError = 17,
    GuestProcessCrashed = 18,
    GuestProcessKilled = 19,
    GuestProcessOom = 20,
    GuestProcessLaunchFailed = 21,
    GuestProcessIntegrityFailure = 22,
    ClientLoadTimeoutNavigationInProgress = 23,
    ClientLoadTimeoutNavigationNotCommitted = 24,
    ClientLoadTimeoutBeforeOnload = 25,
    ClientLoadTimeoutAfterOnload = 26,
    ProviderSwitchNotice = 27,
    GuestOriginBlockedGuestOrigin = 28,
    GuestOriginBlockedNonHttp = 29,
    GuestOriginBlockedGoogleDomain = 30,
    GuestErrorPage = 31,
    AssistantChoicePrompt = 32,
}

impl ClientLoadErrorReason {
    pub const MAX_VALUE: Self = Self::AssistantChoicePrompt;
}

/// `glic::BlockedGoogleDomain`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockedGoogleDomain {
    Other = 0,
    Accounts = 1,
    ConsentOrDataSharing = 2,
    AccountOrBilling = 3,
    SupportOrPolicies = 4,
    GeminiEnterpriseHost = 5,
    WorkforceAuthPortal = 6,
    GoogleSearchOrSorry = 7,
    CloudOrWorkspace = 8,
}

impl BlockedGoogleDomain {
    pub const MAX_VALUE: Self = Self::CloudOrWorkspace;
}

/// `glic::InstanceRemovalReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InstanceRemovalReason {
    BlankInstanceClosed = 0,
    Unbound = 1,
    Archived = 2,
    SignedOut = 3,
    Shutdown = 4,
}

/// `glic::GlicHibernationReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlicHibernationReason {
    AwakeLimit = 0,
    ModeratePressure = 1,
    CriticalPressure = 2,
    Inactivity = 3,
    DisconnectedClient = 4,
    LockedFullscreen = 5,
    Embedderless = 6,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_cpp_enums() {
        assert_eq!(0, ZoomSource::Hotkey as i64);
        assert_eq!(2, ZoomSource::Scroll as i64);
        assert_eq!(3, GlicHotkeyCleared::DefaultLocalWithLocalScope as i64);
        assert_eq!(4, GlicHotkeyScopeChange::NotMigrated as i64);
        assert_eq!(
            1,
            GlicGetContextFromTabError::PermissionDeniedWindowNotShowingDeprecated as i64
        );
        assert_eq!(6, GlicGetContextFromTabError::PageContextNotEligible as i64);
        assert_eq!(0, CannotActReason::None as i64);
        assert_eq!(5, CannotActReason::ProviderUnsupported as i64);
        assert_eq!(4, GlicZoomAction::ZoomOutAtMin as i64);
        assert_eq!(
            5,
            GlicProcessCounterAbuseVerdictResult::InterstitialSkippedAllowlist as i64
        );
        assert_eq!(3, EmbedderType::Tab as i64);
        assert_eq!(2, ClientLoadState::Error as i64);
        assert_eq!(4, GuestState::SecurityInterstitial as i64);
        assert_eq!(32, ClientLoadErrorReason::AssistantChoicePrompt as i64);
        assert_eq!(
            30,
            ClientLoadErrorReason::GuestOriginBlockedGoogleDomain as i64
        );
        assert_eq!(8, BlockedGoogleDomain::CloudOrWorkspace as i64);
        assert_eq!(4, InstanceRemovalReason::Shutdown as i64);
        assert_eq!(6, GlicHibernationReason::Embedderless as i64);
    }

    #[test]
    fn max_values_are_the_last_entries() {
        assert_eq!(ZoomSource::Scroll as i64, ZoomSource::MAX_VALUE as i64);
        assert_eq!(HotkeyUsage::Custom as i64, HotkeyUsage::MAX_VALUE as i64);
        assert_eq!(EmbedderType::Tab as i64, EmbedderType::MAX_VALUE as i64);
        assert_eq!(
            ClientLoadErrorReason::AssistantChoicePrompt as i64,
            ClientLoadErrorReason::MAX_VALUE as i64
        );
    }

    #[test]
    fn client_load_state_names() {
        assert_eq!("kLoading", ClientLoadState::Loading.to_string());
        assert_eq!("kReady", ClientLoadState::Ready.to_string());
        assert_eq!("kError", ClientLoadState::Error.to_string());
    }
}
