// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/sb_protocol_manager_util.{h,cc}`.
//!
//! Stateless methods and helper types for the Safe Browsing protocols (v4 and
//! v5), for Linux and ChromeOS.
//!
//! C++ reads the feature flags, the URL prefixes for tests and the API key from
//! globals. Here the feature flags are read from the [`FeatureList`] that the
//! caller passes, the registry data comes from a [`SuffixSet`], the hash comes
//! from a [`Primitives`] implementation, and the API key comes from an
//! [`ApiKeyCache`]. The URL prefixes for tests are per thread.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;

use chromium_base::escape::{
    escape_query_param_value, unescape_binary_url_component, unescape_rule,
};
use chromium_base::feature::FeatureList;
use chromium_base::hash::hash_ints64;
use chromium_base::time::TimeDelta;
use chromium_base::token::Random;
use chromium_proto::components::safe_browsing::core::browser::db::safebrowsing::{
    ClientInfo, FetchThreatListUpdatesRequest_ListUpdateRequest,
    FetchThreatListUpdatesResponse_ListUpdateResponse as ListUpdateResponseProto, PlatformType,
    ThreatEntryType, ThreatType,
};
use components_safe_browsing_s1::sb_protocol_config::SbProtocolConfig;
use components_safe_browsing_s2::features::LOCAL_LISTS_USE_S_BV5;
use components_safe_browsing_s3::safe_browsing_prefs::ExtendedReportingLevel;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use google_apis_gaia_s1::google_api_keys::{get_api_key, ApiKeyCache};
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_host, PrivateRegistryFilter, SuffixSet,
};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use url_4::component::Component;
use url_parse_s1::url_parse::parse_standard_url;
use url_parse_s1::Url;
use url_s1::parsed::Parsed;
use url_s2::gurl::GURL;
use url_s2::url_util::replace_components;

/// `PrefixSize`: the size of a hash prefix, in bytes. It is between 4 and 32.
pub type PrefixSize = usize;

/// The minimum expected size, in bytes, of a hash prefix.
pub const MIN_HASH_PREFIX_LENGTH: PrefixSize = 4;

/// The maximum expected size, in bytes, of a hash prefix. This is the length
/// of a SHA256 hash.
pub const MAX_HASH_PREFIX_LENGTH: PrefixSize = 32;

/// `HashPrefixStr`: a hash prefix sent by the Safe Browsing service. It is
/// binary, so it is a byte vector.
pub type HashPrefixStr = Vec<u8>;

/// `FullHashStr`: a full SHA256 hash.
pub type FullHashStr = HashPrefixStr;

/// `ListUpdateRequest`.
pub type ListUpdateRequest = FetchThreatListUpdatesRequest_ListUpdateRequest;

/// `ListUpdateResponse`.
pub type ListUpdateResponse = ListUpdateResponseProto;

/// The URL prefix of v4 requests and of the default v4 host, for tests.
const SB_V4_URL_PREFIX: &str = "https://safebrowsing.googleapis.com/v4";

/// The URL prefix of v5 requests and of the default v5 host.
const SB_V5_URL_PREFIX: &str = "https://safebrowsing.googleapis.com/v5";

/// The default URL prefix where the browser reports Safe Browsing hits and
/// malware details.
const SB_REPORTS_URL_PREFIX: &str = "https://safebrowsing.google.com/safebrowsing";

/// `kStoreSuffix`: the extension of a store file.
const STORE_SUFFIX: &str = "store";

thread_local! {
    // `g_sbv4_url_prefix_for_testing` and `g_sbv5_url_prefix_for_testing`.
    // They are per thread, so tests on several threads do not share them.
    static SB_V4_URL_PREFIX_FOR_TESTING: RefCell<Option<String>> = const { RefCell::new(None) };
    static SB_V5_URL_PREFIX_FOR_TESTING: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `SetSbV4UrlPrefixForTesting`. `None` restores the default prefix.
pub fn set_sb_v4_url_prefix_for_testing(url_prefix: Option<&str>) {
    SB_V4_URL_PREFIX_FOR_TESTING.with(|p| *p.borrow_mut() = url_prefix.map(str::to_string));
}

/// `SetSbV5UrlPrefixForTesting`. `None` restores the default prefix.
pub fn set_sb_v5_url_prefix_for_testing(url_prefix: Option<&str>) {
    SB_V5_URL_PREFIX_FOR_TESTING.with(|p| *p.borrow_mut() = url_prefix.map(str::to_string));
}

/// `GetSbV5UrlPrefix()`: the URL prefix for V5 GetHash and update requests.
pub fn get_sb_v5_url_prefix() -> String {
    SB_V5_URL_PREFIX_FOR_TESTING
        .with(|p| p.borrow().clone())
        .unwrap_or_else(|| SB_V5_URL_PREFIX.to_string())
}

fn get_sb_v4_url_prefix() -> String {
    SB_V4_URL_PREFIX_FOR_TESTING
        .with(|p| p.borrow().clone())
        .unwrap_or_else(|| SB_V4_URL_PREFIX.to_string())
}

/// `CheckBrowseUrlType`: the type of check that `CheckBrowseUrl` performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CheckBrowseUrlType {
    /// The hash-prefix database check.
    HashDatabase = 0,
    /// The hash-prefix real-time check. Only the remote database used on
    /// Android supports it.
    HashRealTime = 1,
}

/// `SBThreatType`: the threat that Safe Browsing protects against, as returned
/// to the clients of Safe Browsing. The values are persisted to logs, so they
/// are never renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SbThreatType {
    /// Lists that can be checked synchronously, or allowlists.
    Unused = 0,
    /// No threat at all.
    Safe = 1,
    /// The URL is being used for phishing.
    UrlPhishing = 2,
    /// The URL hosts malware.
    UrlMalware = 3,
    /// The URL hosts unwanted programs.
    UrlUnwanted = 4,
    /// The download URL is malware.
    UrlBinaryMalware = 5,
    /// URL detected by the client-side phishing model or the on-device model.
    UrlClientSidePhishing = 6,
    /// The Chrome extension or app (given by its ID) is malware.
    Extension = 7,
    /// DEPRECATED. URL detected by the client-side malware IP list.
    DeprecatedUrlClientSideMalware = 8,
    /// URL abuses a permission API.
    ApiAbuse = 10,
    /// Activation patterns for the Subresource Filter.
    SubresourceFilter = 11,
    /// CSD Phishing allowlist. The URL matched the allowlist.
    CsdAllowlist = 12,
    /// DEPRECATED. URL detected by password protection service.
    DeprecatedUrlPasswordProtectionPhishing = 13,
    /// Saved password reuse detected on a low reputation page.
    SavedPasswordReuse = 14,
    /// Chrome signed in and syncing gaia password reuse on a low reputation
    /// page.
    SignedInSyncPasswordReuse = 15,
    /// Chrome signed in non syncing gaia password reuse on a low reputation
    /// page.
    SignedInNonSyncPasswordReuse = 16,
    /// DEPRECATED. A Google ad that caused a blocked autoredirect was collected.
    DeprecatedBlockedAdRedirect = 17,
    /// A sample of an ad was collected.
    AdSample = 18,
    /// DEPRECATED. A report of Google ad that caused a blocked popup.
    DeprecatedBlockedAdPopup = 19,
    /// The site is suspicious enough to log a report to Safe Browsing.
    SuspiciousSite = 20,
    /// Enterprise password reuse detected on a low reputation page.
    EnterprisePasswordReuse = 21,
    /// Potential billing detected.
    Billing = 22,
    /// Off-market APK file downloaded, which could be potentially dangerous.
    ApkDownload = 23,
    /// Match found in the local high-confidence allowlist.
    HighConfidenceAllowlist = 24,
    /// Managed policy indicated to warn a navigation.
    ManagedPolicyWarn = 26,
    /// Managed policy indicated to block a navigation.
    ManagedPolicyBlock = 27,
    /// CSD Download allowlist.
    CsdDownloadAllowlist = 28,
    /// Sites that are classified as suspicious and should display a
    /// nonblocking warning.
    WarnableSuspiciousSite = 29,
}

/// `kMinValue` of [`SbThreatType`].
pub const SB_THREAT_TYPE_MIN_VALUE: SbThreatType = SbThreatType::Unused;

/// `kMaxValue` of [`SbThreatType`].
pub const SB_THREAT_TYPE_MAX_VALUE: SbThreatType = SbThreatType::WarnableSuspiciousSite;

/// `base::EnumSet<SBThreatType>`: a set of the types, as a bit set. Each type
/// is one bit, so the set holds up to 64 types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SbThreatTypeSet {
    bits: u64,
}

impl SbThreatTypeSet {
    /// An empty set.
    pub const fn new() -> Self {
        Self { bits: 0 }
    }

    /// The set of the given types.
    pub fn from_types(types: &[SbThreatType]) -> Self {
        let mut set = Self::new();
        for &t in types {
            set.insert(t);
        }
        set
    }

    /// Adds `t` to the set.
    pub fn insert(&mut self, t: SbThreatType) {
        self.bits |= 1u64 << (t as u32);
    }

    /// Whether `t` is in the set.
    pub fn contains(&self, t: SbThreatType) -> bool {
        self.bits & (1u64 << (t as u32)) != 0
    }

    /// `HasAll(other)`: whether every element of `other` is in this set.
    pub fn has_all(&self, other: &SbThreatTypeSet) -> bool {
        other.bits & !self.bits == 0
    }
}

/// `CreateSBThreatTypeSet`: shorthand for a set of [`SbThreatType`]s.
pub fn create_sb_threat_type_set(types: &[SbThreatType]) -> SbThreatTypeSet {
    SbThreatTypeSet::from_types(types)
}

/// `SBThreatTypeSetIsValidForCheckBrowseUrl`: whether every type of `set` is
/// valid for `CheckBrowseUrl()`.
pub fn sb_threat_type_set_is_valid_for_check_browse_url(set: &SbThreatTypeSet) -> bool {
    let valid = create_sb_threat_type_set(&[
        SbThreatType::UrlPhishing,
        SbThreatType::UrlMalware,
        SbThreatType::UrlUnwanted,
        SbThreatType::SuspiciousSite,
        SbThreatType::Billing,
    ]);
    valid.has_all(set)
}

/// `ListIdentifier`: the information that identifies each list the client
/// maintains and downloads. For v4 this is a platform, an entry type and a
/// threat type. For v5 it is an [`SbThreatType`].
///
/// Equality and ordering check that both sides use the same API version, as the
/// C++ `CHECK`s do, so a mismatch panics.
#[derive(Clone, Copy, Debug)]
pub struct ListIdentifier {
    // For v4.
    platform_type: PlatformType,
    threat_entry_type: ThreatEntryType,
    threat_type: ThreatType,
    // For v5.
    sb_threat_type: SbThreatType,
    uses_v5_api: bool,
}

impl ListIdentifier {
    /// The v4 identifier. `features` is the feature list of the process, which
    /// must not enable `LOCAL_LISTS_USE_S_BV5`.
    ///
    /// # Panics
    ///
    /// Panics if v5 lists are enabled, or if a value is not a valid proto enum.
    pub fn new_v4(
        features: &FeatureList,
        platform_type: PlatformType,
        threat_entry_type: ThreatEntryType,
        threat_type: ThreatType,
    ) -> Self {
        assert!(!features.is_enabled(&LOCAL_LISTS_USE_S_BV5));
        assert!(!platform_type.name().is_empty());
        assert!(!threat_entry_type.name().is_empty());
        assert!(!threat_type.name().is_empty());
        Self {
            platform_type,
            threat_entry_type,
            threat_type,
            sb_threat_type: SbThreatType::Unused,
            uses_v5_api: false,
        }
    }

    /// The v4 identifier of a list response.
    ///
    /// # Panics
    ///
    /// Panics under the same conditions as [`ListIdentifier::new_v4`].
    pub fn from_list_update_response(
        features: &FeatureList,
        response: &ListUpdateResponse,
    ) -> Self {
        Self::new_v4(
            features,
            response.platform_type(),
            response.threat_entry_type(),
            response.threat_type(),
        )
    }

    /// The v5 identifier.
    ///
    /// # Panics
    ///
    /// Panics if v5 lists are not enabled.
    pub fn new_v5(features: &FeatureList, sb_threat_type: SbThreatType) -> Self {
        assert!(features.is_enabled(&LOCAL_LISTS_USE_S_BV5));
        Self {
            platform_type: PlatformType::default(),
            threat_entry_type: ThreatEntryType::default(),
            threat_type: ThreatType::default(),
            sb_threat_type,
            uses_v5_api: true,
        }
    }

    /// `hash()`: the hash of the identifier.
    pub fn hash_value(&self) -> u64 {
        if self.uses_v5_api {
            return hash_ints64(0, self.sb_threat_type as u64);
        }
        let first = self.platform_type.0 as u32 as u64;
        let second = self.threat_entry_type.0 as u32 as u64;
        let third = self.threat_type.0 as u32 as u64;
        let interim = hash_ints64(first, second);
        hash_ints64(interim, third)
    }

    /// `platform_type()`, for v4.
    ///
    /// # Panics
    ///
    /// Panics if this is a v5 identifier.
    pub fn platform_type(&self) -> PlatformType {
        assert!(!self.uses_v5_api);
        self.platform_type
    }

    /// `threat_entry_type()`, for v4.
    ///
    /// # Panics
    ///
    /// Panics if this is a v5 identifier.
    pub fn threat_entry_type(&self) -> ThreatEntryType {
        assert!(!self.uses_v5_api);
        self.threat_entry_type
    }

    /// `threat_type()`, for v4.
    ///
    /// # Panics
    ///
    /// Panics if this is a v5 identifier.
    pub fn threat_type(&self) -> ThreatType {
        assert!(!self.uses_v5_api);
        self.threat_type
    }

    /// `sb_threat_type()`, for v5.
    ///
    /// # Panics
    ///
    /// Panics if this is a v4 identifier.
    pub fn sb_threat_type(&self) -> SbThreatType {
        assert!(self.uses_v5_api);
        self.sb_threat_type
    }

    /// Whether this identifier is for the v5 API.
    pub fn uses_v5_api(&self) -> bool {
        self.uses_v5_api
    }
}

impl PartialEq for ListIdentifier {
    fn eq(&self, other: &Self) -> bool {
        assert_eq!(self.uses_v5_api, other.uses_v5_api);
        if self.uses_v5_api {
            return self.sb_threat_type == other.sb_threat_type;
        }
        self.platform_type == other.platform_type
            && self.threat_entry_type == other.threat_entry_type
            && self.threat_type == other.threat_type
    }
}

impl Eq for ListIdentifier {}

impl PartialOrd for ListIdentifier {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ListIdentifier {
    /// `operator<`, for v5 identifiers.
    ///
    /// # Panics
    ///
    /// Panics if either identifier is not for the v5 API.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        assert!(self.uses_v5_api());
        assert!(other.uses_v5_api());
        self.sb_threat_type.cmp(&other.sb_threat_type)
    }
}

impl Hash for ListIdentifier {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash_value());
    }
}

/// `operator<<(std::ostream&, const ListIdentifier&)`, with the same text. The
/// hash is [`ListIdentifier::hash_value`], which is not the C++ `hash()` value,
/// so only the hash number differs from the C++ text. Enum values are printed as
/// numbers, as the C++ stream does for these unscoped enums.
impl std::fmt::Display for ListIdentifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.uses_v5_api {
            return write!(
                f,
                "{{hash: {}; sb_threat_type: {}}}",
                self.hash_value(),
                self.sb_threat_type as i32
            );
        }
        write!(
            f,
            "{{hash: {}; platform_type: {}; threat_entry_type: {}; threat_type: {}}}",
            self.hash_value(),
            self.platform_type.0,
            self.threat_entry_type.0,
            self.threat_type.0
        )
    }
}

/// `ListInfo`: the metadata of a list, with its identifier.
#[derive(Clone, Debug)]
pub struct ListInfo {
    fetch_updates: bool,
    filename: String,
    v4_filename: String,
    list_id: ListIdentifier,
    sb_threat_type: SbThreatType,
    v5_prefix_size: Option<PrefixSize>,
}

impl ListInfo {
    /// `ListInfo(fetch_updates, name, list_id, sb_threat_type)`.
    ///
    /// # Panics
    ///
    /// Panics if `fetch_updates` is set and `name` is empty, or if the threat
    /// type is `Safe`.
    pub fn new(
        features: &FeatureList,
        fetch_updates: bool,
        name: &str,
        list_id: ListIdentifier,
        sb_threat_type: SbThreatType,
    ) -> Self {
        assert!(!fetch_updates || !name.is_empty());
        assert_ne!(sb_threat_type, SbThreatType::Safe);
        let mut filename = String::new();
        let mut v4_filename = String::new();
        if !name.is_empty() {
            filename = if features.is_enabled(&LOCAL_LISTS_USE_S_BV5) {
                format!("{name}_v5.store")
            } else {
                format!("{name}.store")
            };
            v4_filename = format!("{name}.store");
        }
        let v5_prefix_size = if fetch_updates {
            Some(get_v5_prefix_size_for_threat_type(sb_threat_type))
        } else {
            None
        };
        Self {
            fetch_updates,
            filename,
            v4_filename,
            list_id,
            sb_threat_type,
            v5_prefix_size,
        }
    }

    /// The identifier of the list.
    pub fn list_id(&self) -> &ListIdentifier {
        &self.list_id
    }

    /// The ASCII name of the file on disk, in the user-data directory.
    pub fn filename(&self) -> &str {
        &self.filename
    }

    /// The ASCII name of the V4 file on disk.
    pub fn v4_filename(&self) -> &str {
        &self.v4_filename
    }

    /// The threat type of this list.
    pub fn sb_threat_type(&self) -> SbThreatType {
        self.sb_threat_type
    }

    /// Whether updates of this list are fetched and stored.
    pub fn fetch_updates(&self) -> bool {
        self.fetch_updates
    }

    /// The expected prefix size of the V5 store. `None` when updates are not
    /// fetched.
    pub fn v5_prefix_size(&self) -> Option<PrefixSize> {
        self.v5_prefix_size
    }
}

/// `ListInfos`.
pub type ListInfos = Vec<ListInfo>;

/// `GetCurrentPlatformType()`: the platform of this build. This is the Linux
/// and ChromeOS branch.
pub fn get_current_platform_type() -> PlatformType {
    PlatformType::LINUX_PLATFORM
}

/// `GetChromeExtMalwareId()`.
pub fn get_chrome_ext_malware_id(features: &FeatureList) -> ListIdentifier {
    if features.is_enabled(&LOCAL_LISTS_USE_S_BV5) {
        ListIdentifier::new_v5(features, SbThreatType::Extension)
    } else {
        ListIdentifier::new_v4(
            features,
            PlatformType::CHROME_PLATFORM,
            ThreatEntryType::CHROME_EXTENSION,
            ThreatType::MALWARE_THREAT,
        )
    }
}

/// `GetChromeUrlApiId()`.
pub fn get_chrome_url_api_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(features, SbThreatType::ApiAbuse, ThreatType::API_ABUSE)
}

/// `GetUrlBillingId()`.
pub fn get_url_billing_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(features, SbThreatType::Billing, ThreatType::BILLING)
}

/// `GetUrlCsdDownloadAllowlistId()`.
pub fn get_url_csd_download_allowlist_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::CsdDownloadAllowlist,
        ThreatType::CSD_DOWNLOAD_ALLOWLIST,
    )
}

/// `GetUrlCsdAllowlistId()`.
pub fn get_url_csd_allowlist_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::CsdAllowlist,
        ThreatType::CSD_ALLOWLIST,
    )
}

/// `GetUrlHighConfidenceAllowlistId()`.
pub fn get_url_high_confidence_allowlist_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::HighConfidenceAllowlist,
        ThreatType::HIGH_CONFIDENCE_ALLOWLIST,
    )
}

/// `GetUrlMalwareId()`.
pub fn get_url_malware_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::UrlMalware,
        ThreatType::MALWARE_THREAT,
    )
}

/// `GetUrlMalBinId()`.
pub fn get_url_mal_bin_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::UrlBinaryMalware,
        ThreatType::MALICIOUS_BINARY,
    )
}

/// `GetUrlSocEngId()`.
pub fn get_url_soc_eng_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::UrlPhishing,
        ThreatType::SOCIAL_ENGINEERING,
    )
}

/// `GetUrlSubresourceFilterId()`.
pub fn get_url_subresource_filter_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::SubresourceFilter,
        ThreatType::SUBRESOURCE_FILTER,
    )
}

/// `GetUrlSuspiciousSiteId()`.
pub fn get_url_suspicious_site_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::SuspiciousSite,
        ThreatType::SUSPICIOUS,
    )
}

/// `GetUrlUwsId()`.
pub fn get_url_uws_id(features: &FeatureList) -> ListIdentifier {
    v4_or_v5(
        features,
        SbThreatType::UrlUnwanted,
        ThreatType::UNWANTED_SOFTWARE,
    )
}

/// The v5 identifier when v5 lists are enabled, else the v4 identifier of the
/// URL list of this platform.
fn v4_or_v5(features: &FeatureList, v5: SbThreatType, threat: ThreatType) -> ListIdentifier {
    if features.is_enabled(&LOCAL_LISTS_USE_S_BV5) {
        ListIdentifier::new_v5(features, v5)
    } else {
        ListIdentifier::new_v4(
            features,
            get_current_platform_type(),
            ThreatEntryType::URL,
            threat,
        )
    }
}

/// `GetUmaSuffixForStore`: the basename of the store file, without the
/// `.store` extension, with a dot in front.
///
/// Names that are not UTF-8 are converted with `to_string_lossy`.
///
/// # Panics
///
/// Panics if the file name does not end with `.store`.
pub fn get_uma_suffix_for_store(file_path: &Path) -> String {
    assert_eq!(
        file_path.extension().and_then(|e| e.to_str()),
        Some(STORE_SUFFIX)
    );
    let stem = file_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!(".{stem}")
}

/// `GetV5ListPrefixSize`: the prefix size of a v5 list.
///
/// # Panics
///
/// Panics if v5 lists are not enabled.
pub fn get_v5_list_prefix_size(
    features: &FeatureList,
    list_identifier: &ListIdentifier,
) -> PrefixSize {
    assert!(features.is_enabled(&LOCAL_LISTS_USE_S_BV5));
    get_v5_prefix_size_for_threat_type(list_identifier.sb_threat_type())
}

/// `GetV5PrefixSizeForThreatType`: the prefix size of a v5 list, by threat
/// type.
///
/// # Panics
///
/// Panics for a threat type that has no v5 list, as `NOTREACHED()` does.
pub fn get_v5_prefix_size_for_threat_type(sb_threat_type: SbThreatType) -> PrefixSize {
    match sb_threat_type {
        SbThreatType::Extension => 16,
        SbThreatType::Billing => 4,
        SbThreatType::CsdDownloadAllowlist => 32,
        SbThreatType::CsdAllowlist => 32,
        SbThreatType::HighConfidenceAllowlist => 32,
        SbThreatType::UrlMalware => 4,
        SbThreatType::UrlBinaryMalware => 4,
        SbThreatType::UrlPhishing => 4,
        SbThreatType::SubresourceFilter => 4,
        SbThreatType::SuspiciousSite => 4,
        SbThreatType::UrlUnwanted => 4,
        other => panic!(
            "GetV5PrefixSizeForThreatType not supported for SBThreatType: {}",
            other as i32
        ),
    }
}

/// `GetV5ListName`: the name of a v5 list. This is the Linux and ChromeOS
/// branch.
///
/// # Panics
///
/// Panics if v5 lists are not enabled, or if the list has no v5 name.
pub fn get_v5_list_name(features: &FeatureList, list_identifier: &ListIdentifier) -> String {
    assert!(features.is_enabled(&LOCAL_LISTS_USE_S_BV5));
    let name = match list_identifier.sb_threat_type() {
        SbThreatType::Extension => "mcrx-16b",
        SbThreatType::Billing => "bi-4b",
        SbThreatType::CsdDownloadAllowlist => "csdda-32b",
        SbThreatType::CsdAllowlist => "csda-32b",
        SbThreatType::HighConfidenceAllowlist => "gc-32b",
        SbThreatType::UrlMalware => "mw-4b",
        SbThreatType::UrlBinaryMalware => "mwb-4b",
        SbThreatType::UrlPhishing => "se-4b",
        SbThreatType::SubresourceFilter => "srf-4b",
        SbThreatType::SuspiciousSite => "sus-4b",
        SbThreatType::UrlUnwanted => "uws-4b",
        other => panic!(
            "GetV5ListName not supported for SBThreatType: {}",
            other as i32
        ),
    };
    name.to_string()
}

/// `GetSBThreatTypeForList`: the threat type of a list. v4 lists map to their
/// threat types, and an unknown list maps to `Unused`.
///
/// Delete this with the v4 deprecation (crbug.com/372395685).
pub fn get_sb_threat_type_for_list(
    features: &FeatureList,
    list_id: &ListIdentifier,
) -> SbThreatType {
    if list_id.uses_v5_api() {
        return list_id.sb_threat_type();
    }
    let pairs = [
        (get_url_soc_eng_id(features), SbThreatType::UrlPhishing),
        (get_url_malware_id(features), SbThreatType::UrlMalware),
        (get_url_uws_id(features), SbThreatType::UrlUnwanted),
        (get_url_mal_bin_id(features), SbThreatType::UrlBinaryMalware),
        (get_chrome_ext_malware_id(features), SbThreatType::Extension),
        (get_url_billing_id(features), SbThreatType::Billing),
        (
            get_url_csd_download_allowlist_id(features),
            SbThreatType::CsdDownloadAllowlist,
        ),
        (
            get_url_csd_allowlist_id(features),
            SbThreatType::CsdAllowlist,
        ),
        (
            get_url_subresource_filter_id(features),
            SbThreatType::SubresourceFilter,
        ),
        (
            get_url_suspicious_site_id(features),
            SbThreatType::SuspiciousSite,
        ),
        (get_chrome_url_api_id(features), SbThreatType::ApiAbuse),
        (
            get_url_high_confidence_allowlist_id(features),
            SbThreatType::HighConfidenceAllowlist,
        ),
    ];
    for (id, threat) in pairs {
        if *list_id == id {
            return threat;
        }
    }
    SbThreatType::Unused
}

/// `StoreStateMap`: the client state of each list, which is binary.
pub type StoreStateMap = HashMap<ListIdentifier, Vec<u8>>;

/// `ParsedServerResponse`: the list responses of a server reply.
pub type ParsedServerResponse = Vec<ListUpdateResponse>;

/// `StoreAndHashPrefix`: a hash prefix and the list it matched in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreAndHashPrefix {
    /// The list that the prefix is in.
    pub list_id: ListIdentifier,
    /// The hash prefix.
    pub hash_prefix: HashPrefixStr,
}

impl StoreAndHashPrefix {
    /// `StoreAndHashPrefix(list_id, hash_prefix)`.
    pub fn new(list_id: ListIdentifier, hash_prefix: &[u8]) -> Self {
        Self {
            list_id,
            hash_prefix: hash_prefix.to_vec(),
        }
    }

    /// `hash()`.
    pub fn hash_value(&self) -> u64 {
        let first = self.list_id.hash_value();
        let second = hash_bytes(&self.hash_prefix);
        hash_ints64(first, second)
    }
}

/// The hash of a byte string, as `std::hash<std::string>` gives it for the
/// purpose of [`StoreAndHashPrefix::hash_value`].
fn hash_bytes(bytes: &[u8]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// `StoreAndHashPrefixes`: the hash prefixes and their stores.
pub type StoreAndHashPrefixes = Vec<StoreAndHashPrefix>;

/// `FullHashToStoreAndHashPrefixesMap`: for each full hash of a URL, the
/// matching hash prefixes and their stores.
pub type FullHashToStoreAndHashPrefixesMap = HashMap<FullHashStr, StoreAndHashPrefixes>;

/// `V4OperationResult`: the failures, for histograms. Their values are fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum V4OperationResult {
    /// 200 response code: the server recognized the request.
    Status200 = 0,
    /// A successful response whose body could not be parsed.
    ParseError = 1,
    /// The operation request failed (network error).
    NetworkError = 2,
    /// The operation request returned an HTTP result code other than 200.
    HttpError = 3,
    /// The operation was attempted during error backoff, so no request was sent.
    BackoffError = 4,
    /// The operation was attempted before the minimum wait duration elapsed.
    MinWaitDurationError = 5,
    /// An identical operation is already pending.
    AlreadyPendingError = 6,
    /// A network error that can be retried without backoff.
    RetriableNetworkError = 7,
    /// An HTTP error code that can be retried without backoff.
    RetriableHttpError = 8,
}

/// `OPERATION_RESULT_MAX` of [`V4OperationResult`]. Histograms need the
/// number of values.
pub const V4_OPERATION_RESULT_MAX: i32 = 9;

/// `ExtendedReportingLevel` as the number that the URL parameter uses.
fn extended_reporting_level_value(level: ExtendedReportingLevel) -> i32 {
    level as i32
}

/// `Unescape`: unescapes `url` until no escaped byte is left, for at most 1024
/// rounds.
fn unescape(url: &[u8]) -> Vec<u8> {
    const MAX_LOOP_ITERATIONS: i32 = 1024;
    let mut unescaped = url.to_vec();
    let mut loop_var = 0;
    loop {
        let old_size = unescaped.len();
        unescaped = unescape_binary_url_component(&unescaped, unescape_rule::NORMAL);
        if old_size == unescaped.len() {
            break;
        }
        loop_var += 1;
        if loop_var > MAX_LOOP_ITERATIONS {
            break;
        }
    }
    unescaped
}

/// `Escape`: percent-escapes every byte that is at most a space, above `~`, or
/// `#` or `%`, with uppercase hex digits.
fn escape(url: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut escaped = Vec::with_capacity(url.len() * 2);
    for &c in url {
        if c <= b' ' || c > b'~' || c == b'#' || c == b'%' {
            escaped.push(b'%');
            escaped.push(HEX[usize::from(c >> 4)]);
            escaped.push(HEX[usize::from(c & 0xf)]);
        } else {
            escaped.push(c);
        }
    }
    escaped
}

/// The substring of `text` at `comp`, or empty when the component is empty.
fn component_text<'a>(text: &'a [u8], comp: &Component) -> &'a [u8] {
    if !comp.is_nonempty() {
        return &[];
    }
    let begin = usize::try_from(comp.begin).unwrap_or(0);
    let len = usize::try_from(comp.len).unwrap_or(0);
    text.get(begin..begin.saturating_add(len)).unwrap_or(&[])
}

/// `RemoveConsecutiveChars`: replaces each run of `c` with one `c`.
fn remove_consecutive_chars(text: &[u8], c: u8) -> Vec<u8> {
    let mut output = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let byte = text[i];
        output.push(byte);
        i += 1;
        if byte == c {
            while i < text.len() && text[i] == c {
                i += 1;
            }
        }
    }
    output
}

/// `GenerateHostVariantsToCheckV5`: the eTLD+1 and up to four hosts below it.
fn generate_host_variants_to_check_v5(
    host: &[u8],
    hosts: &mut Vec<Vec<u8>>,
    registry: &dyn SuffixSet,
) {
    const MAX_HOSTS_TO_CHECK: usize = 4;
    let host_text = String::from_utf8_lossy(host).into_owned();
    // The registry returns a host of the same text, so `escape(unescape(..))`
    // of it is the Safe Browsing escaping of the eTLD+1.
    let domain = get_domain_and_registry_for_host(
        &NoIdna,
        registry,
        &host_text,
        PrivateRegistryFilter::ExcludePrivateRegistries,
    );
    let etld_plus_one = escape(&unescape(domain.as_bytes()));
    if etld_plus_one.is_empty() {
        // The eTLD+1 is empty for single-label hosts and for hosts that are
        // registries themselves. Only the exact host is checked then.
        hosts.push(host.to_vec());
        return;
    }
    assert!(host.ends_with(&etld_plus_one));
    // Example: for a.b.c.d.e.f.co.uk, this adds f.co.uk.
    hosts.push(etld_plus_one.clone());
    // Subcomponents before the eTLD+1 give more hosts, up to the maximum.
    if host.len() > etld_plus_one.len() {
        let mut dot_pos = host.len() - etld_plus_one.len() - 1;
        assert_eq!(host[dot_pos], b'.');
        while hosts.len() < MAX_HOSTS_TO_CHECK {
            match rfind_dot_at_or_before(host, dot_pos.wrapping_sub(1)) {
                Some(pos) => {
                    dot_pos = pos;
                    hosts.push(host[dot_pos + 1..].to_vec());
                }
                None => break,
            }
        }
        // Example: this adds a.b.c.d.e.f.co.uk.
        hosts.push(host.to_vec());
    }
}

/// The last `.` at or before `pos`. A `pos` past the end searches the whole
/// text, as `std::string::rfind` does with a large position.
fn rfind_dot_at_or_before(text: &[u8], pos: usize) -> Option<usize> {
    let end = if pos >= text.len() {
        text.len()
    } else {
        pos + 1
    };
    text[..end].iter().rposition(|&b| b == b'.')
}

/// `GenerateHostVariantsToCheckV4`: the host and up to three hosts below its
/// top-level domain.
fn generate_host_variants_to_check_v4(host: &[u8], hosts: &mut Vec<Vec<u8>>) {
    const MAX_HOSTS_TO_CHECK: usize = 4;
    let mut skipped_last_component = false;
    for (k, &byte) in host.iter().enumerate().rev() {
        if hosts.len() >= MAX_HOSTS_TO_CHECK {
            break;
        }
        if byte == b'.' {
            if skipped_last_component {
                hosts.push(host[k + 1..].to_vec());
            } else {
                skipped_last_component = true;
            }
        }
    }
    hosts.push(host.to_vec());
}

/// `NoIdna`: the IDNA converter of an ASCII host. ICU is not ported, so a host
/// with non-ASCII labels is not converted.
struct NoIdna;

impl third_party_api::icu::Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// `SBProtocolManagerUtil`: the static methods of the Safe Browsing protocol.
pub struct SbProtocolManagerUtil;

impl SbProtocolManagerUtil {
    /// `GetReportUrl`: the URL to send threat reports and other Safe Browsing
    /// hits to.
    pub fn get_report_url(
        config: &SbProtocolConfig,
        method: &str,
        api_key_cache: &dyn ApiKeyCache,
        reporting_level: Option<ExtendedReportingLevel>,
        is_enhanced_protection: bool,
    ) -> String {
        let mut url = format!(
            "{}/{}?client={}&appver={}&pver=4.0",
            SB_REPORTS_URL_PREFIX, method, config.client_name, config.version
        );
        let api_key = get_api_key(api_key_cache);
        if !api_key.is_empty() {
            url.push_str(&format!(
                "&key={}",
                escape_query_param_value(api_key.as_bytes(), true)
            ));
        }
        if let Some(level) = reporting_level {
            url.push_str(&format!("&ext={}", extended_reporting_level_value(level)));
        }
        if is_enhanced_protection {
            url.push_str(&format!("&enh={}", i32::from(is_enhanced_protection)));
        }
        url
    }

    /// `CanonicalizeUrl`: canonicalizes `url` as the Safe Browsing
    /// specification says. The output parameters are left unchanged when `url`
    /// cannot be canonicalized, for example a non-standard URL, a `file:` URL,
    /// or a URL without a valid host.
    ///
    /// For v4, see <https://developers.google.com/safe-browsing/v4/urls-hashing>.
    /// For v5, see
    /// <https://developers.google.com/safe-browsing/reference/URLs.and.Hashing>.
    ///
    /// # Panics
    ///
    /// Panics if `url` is not valid.
    pub fn canonicalize_url(
        url: &GURL,
        canonicalized_hostname: Option<&mut Vec<u8>>,
        canonicalized_path: Option<&mut Vec<u8>>,
        canonicalized_query: Option<&mut Vec<u8>>,
    ) {
        assert!(url.is_valid());
        let deps = Url::default();
        // Only standard URLs with a host are canonicalized, not `file:` URLs.
        if !url.has_host() || !url.is_standard() || url.scheme_is_file() {
            return;
        }
        // The steps of the parser do the others: tabs, line feeds, hostname
        // IP addresses, lowercase, and `/../` and `/./`.
        // 1. Remove the fragment, the username and the password. The userinfo
        // is removed before unescaping, so an escaped `/` in it cannot change
        // the host.
        let mut f_replacements = url_s1::url_canon::Replacements::<u8>::default();
        f_replacements.clear_ref();
        f_replacements.clear_username();
        f_replacements.clear_password();
        let without_ref = url.replace_components(&deps, &f_replacements);
        // 2. Unescape until no escaped characters are left.
        let unescaped = unescape(without_ref.spec());
        let parsed: Parsed = parse_standard_url(&unescaped);
        // 3. Remove leading and trailing dots from the hostname.
        let host = component_text(&unescaped, &parsed.host);
        let host_without_end_dots = trim_dots(host);
        if host_without_end_dots.is_empty() {
            // A hostname of dots only has no valid host after trimming. An empty
            // host would make ReplaceComponents drop "//", so it is not
            // canonicalized.
            return;
        }
        // 4. Replace runs of consecutive dots in the hostname with one dot.
        let host_without_consecutive_dots = remove_consecutive_chars(host_without_end_dots, b'.');
        // 5. Replace runs of consecutive slashes in the path with one slash.
        let path = component_text(&unescaped, &parsed.path);
        let path_without_consecutive_slash = remove_consecutive_chars(path, b'/');
        let mut hp_replacements = url_s1::url_canon::Replacements::<u8>::default();
        hp_replacements.set_host_str(&host_without_consecutive_dots);
        hp_replacements.set_path_str(&path_without_consecutive_slash);
        let mut url_unescaped_with_can_hostpath = Vec::new();
        let mut temp_parsed = Parsed::default();
        {
            let mut output = url_s2::url_canon_stdstring::StdStringCanonOutput::new(
                &mut url_unescaped_with_can_hostpath,
            );
            replace_components(
                &deps,
                &unescaped,
                &parsed,
                &hp_replacements,
                None,
                &mut output,
                &mut temp_parsed,
            );
            output.complete();
        }
        // 6. Revert the escaping that ReplaceComponents did.
        let url_unescaped_with_can_hostpath = unescape(&url_unescaped_with_can_hostpath);
        // 7. Percent-escape every byte that is at most 32, at least 127, `#`, or
        // `%`. Escapes are uppercase hex digits.
        let escaped_canon_url = escape(&url_unescaped_with_can_hostpath);
        let final_parsed = parse_standard_url(&escaped_canon_url);
        if let Some(out) = canonicalized_hostname {
            let host = component_text(&escaped_canon_url, &final_parsed.host);
            if final_parsed.host.is_nonempty() {
                *out = host.to_vec();
            }
        }
        if let Some(out) = canonicalized_path {
            if final_parsed.path.is_nonempty() {
                *out = component_text(&escaped_canon_url, &final_parsed.path).to_vec();
            }
        }
        if let Some(out) = canonicalized_query {
            if final_parsed.query.is_nonempty() {
                *out = component_text(&escaped_canon_url, &final_parsed.query).to_vec();
            }
        }
    }

    /// `GenerateHostVariantsToCheck`: the hosts to check for a canonical host,
    /// in the order of the C++ code. `hosts` is cleared first.
    ///
    /// For v4, the hosts are the host and up to three hosts below its top-level
    /// domain. For v5, they are below the eTLD+1 from `registry`, and the eTLD+1
    /// itself comes first. `host` must be canonical.
    pub fn generate_host_variants_to_check(
        features: &FeatureList,
        host: &[u8],
        hosts: &mut Vec<Vec<u8>>,
        registry: &dyn SuffixSet,
    ) {
        hosts.clear();
        if host.is_empty() {
            return;
        }
        if features.is_enabled(&LOCAL_LISTS_USE_S_BV5) {
            generate_host_variants_to_check_v5(host, hosts, registry);
        } else {
            generate_host_variants_to_check_v4(host, hosts);
        }
    }

    /// `GeneratePathVariantsToCheck`: the paths to check for a canonical path
    /// and query. `paths` is cleared first.
    pub fn generate_path_variants_to_check(path: &[u8], query: &[u8], paths: &mut Vec<Vec<u8>>) {
        paths.clear();
        if path.is_empty() {
            return;
        }
        const MAX_PATHS_TO_CHECK: usize = 4;
        // The exact path with and without the query, and up to four paths that
        // start at the root and add path components.
        for (i, &byte) in path.iter().enumerate() {
            if paths.len() >= MAX_PATHS_TO_CHECK {
                break;
            }
            if byte == b'/' {
                paths.push(path[..=i].to_vec());
            }
        }
        if paths.last().is_some_and(|last| last.as_slice() != path) {
            paths.push(path.to_vec());
        }
        if !query.is_empty() {
            let mut with_query = path.to_vec();
            with_query.push(b'?');
            with_query.extend_from_slice(query);
            paths.push(with_query);
        }
    }

    /// `GenerateHostsToCheck`: the hosts to check for `url`. `hosts` is cleared
    /// first, and is empty when the URL cannot be canonicalized.
    pub fn generate_hosts_to_check(
        features: &FeatureList,
        url: &GURL,
        hosts: &mut Vec<Vec<u8>>,
        registry: &dyn SuffixSet,
    ) {
        let mut canon_host = Vec::new();
        Self::canonicalize_url(url, Some(&mut canon_host), None, None);
        Self::generate_host_variants_to_check(features, &canon_host, hosts, registry);
    }

    /// `GeneratePathsToCheck`: the paths to check for `url`. `paths` is cleared
    /// first. Only the tests call it, as in C++ (`FRIEND_TEST`).
    #[cfg(test)]
    fn generate_paths_to_check(url: &GURL, paths: &mut Vec<Vec<u8>>) {
        let mut canon_path = Vec::new();
        let mut canon_query = Vec::new();
        Self::canonicalize_url(url, None, Some(&mut canon_path), Some(&mut canon_query));
        Self::generate_path_variants_to_check(&canon_path, &canon_query, paths);
    }

    /// `GeneratePatternsToCheck`: every host and path combination of `url`.
    pub fn generate_patterns_to_check(
        features: &FeatureList,
        url: &GURL,
        urls: &mut Vec<Vec<u8>>,
        registry: &dyn SuffixSet,
    ) {
        let mut canon_host = Vec::new();
        let mut canon_path = Vec::new();
        let mut canon_query = Vec::new();
        Self::canonicalize_url(
            url,
            Some(&mut canon_host),
            Some(&mut canon_path),
            Some(&mut canon_query),
        );
        let mut hosts = Vec::new();
        let mut paths = Vec::new();
        Self::generate_host_variants_to_check(features, &canon_host, &mut hosts, registry);
        Self::generate_path_variants_to_check(&canon_path, &canon_query, &mut paths);
        for host in &hosts {
            for path in &paths {
                let mut pattern = host.clone();
                pattern.extend_from_slice(path);
                urls.push(pattern);
            }
        }
    }

    /// `GetFullHash`: the full hash of the basic host and path pattern of `url`.
    pub fn get_full_hash(primitives: &dyn Primitives, url: &GURL) -> FullHashStr {
        let mut host = Vec::new();
        let mut path = Vec::new();
        Self::canonicalize_url(url, Some(&mut host), Some(&mut path), None);
        let mut input = host;
        input.extend_from_slice(&path);
        sha256(primitives, &input).to_vec()
    }

    /// `UrlToFullHashes`: the full hashes of the host and path patterns of
    /// `url`, appended to `full_hashes`. Nothing is added when `url` cannot be
    /// canonicalized.
    pub fn url_to_full_hashes(
        features: &FeatureList,
        primitives: &dyn Primitives,
        url: &GURL,
        full_hashes: &mut Vec<FullHashStr>,
        registry: &dyn SuffixSet,
    ) {
        let mut canon_host = Vec::new();
        let mut canon_path = Vec::new();
        let mut canon_query = Vec::new();
        Self::canonicalize_url(
            url,
            Some(&mut canon_host),
            Some(&mut canon_path),
            Some(&mut canon_query),
        );
        if canon_host.is_empty() {
            return;
        }
        let mut hosts = Vec::new();
        if url.host_is_ip_address(&Url::default()) {
            hosts.push(url.get_host());
        } else {
            Self::generate_host_variants_to_check(features, &canon_host, &mut hosts, registry);
        }
        let mut paths = Vec::new();
        Self::generate_path_variants_to_check(&canon_path, &canon_query, &mut paths);
        full_hashes.reserve(hosts.len() * paths.len());
        for host in &hosts {
            for path in &paths {
                let mut input = host.clone();
                input.extend_from_slice(path);
                full_hashes.push(sha256(primitives, &input).to_vec());
            }
        }
    }

    /// `GetRequestUrlAndHeaders`: the URL of a v4 request, and its headers.
    /// `request_base64` is the serialized request, encoded in base 64.
    pub fn get_request_url_and_headers(
        request_base64: &[u8],
        method_name: &[u8],
        config: &SbProtocolConfig,
        headers: &mut HttpRequestHeaders,
    ) -> GURL {
        let url_prefix = get_sb_v4_url_prefix();
        let spec = compose_url(
            url_prefix.as_bytes(),
            method_name,
            request_base64,
            config.key_param.as_bytes(),
        );
        Self::update_headers(headers);
        url_s2::gurl::GURL::from_bytes(&Url::default(), &spec)
    }

    /// `GetNextBackOffInterval`: the next back-off interval.
    ///
    /// The interval is `min(2^(n-1) * 15 minutes * (RAND + 1), 24 hours)` where
    /// `n` is the number of consecutive errors. `error_count` is incremented on
    /// each call. `multiplier` doubles after each error from the second one,
    /// up to the eighth, so it does not overflow.
    pub fn get_next_back_off_interval(
        error_count: &mut usize,
        multiplier: &mut usize,
        random: &dyn Random,
    ) -> TimeDelta {
        *error_count += 1;
        if *error_count > 1 && *error_count < 9 {
            // From error 9 on, the 24 hour maximum applies. The multiplier stops
            // growing there, so it does not overflow.
            *multiplier *= 2;
        }
        // `base::Minutes(double)` multiplies the minutes by the microseconds in a
        // minute, then truncates, so the value is computed in the same order.
        let minutes = *multiplier as f64 * (1.0 + random.double()) * 15.0;
        let next = TimeDelta::from_micros((minutes * 60_000_000.0) as i64);
        let day = TimeDelta::from_hours(24);
        if next < day {
            next
        } else {
            day
        }
    }

    /// `GetHashPrefix`: the first four bytes of a 32-byte full hash.
    ///
    /// # Panics
    ///
    /// Panics if `full_hash` is not 32 bytes long.
    pub fn get_hash_prefix(full_hash: &[u8]) -> HashPrefixStr {
        assert_eq!(full_hash.len(), MAX_HASH_PREFIX_LENGTH);
        full_hash[..MIN_HASH_PREFIX_LENGTH].to_vec()
    }

    /// `FullHashToHashPrefix`: the first `prefix_size` bytes of `full_hash`,
    /// in `hash_prefix`. Returns false when the hash is too short.
    pub fn full_hash_to_hash_prefix(
        full_hash: &[u8],
        prefix_size: PrefixSize,
        hash_prefix: &mut HashPrefixStr,
    ) -> bool {
        match full_hash.get(..prefix_size) {
            Some(prefix) => {
                *hash_prefix = prefix.to_vec();
                true
            }
            None => false,
        }
    }

    /// `FullHashToSmallestHashPrefix`: the shortest hash prefix of `full_hash`.
    pub fn full_hash_to_smallest_hash_prefix(
        full_hash: &[u8],
        hash_prefix: &mut HashPrefixStr,
    ) -> bool {
        Self::full_hash_to_hash_prefix(full_hash, MIN_HASH_PREFIX_LENGTH, hash_prefix)
    }

    /// `FullHashMatchesHashPrefix`: whether `hash_prefix` is the start of
    /// `full_hash`. A full hash shorter than the prefix does not match.
    pub fn full_hash_matches_hash_prefix(full_hash: &[u8], hash_prefix: &[u8]) -> bool {
        let n = hash_prefix.len();
        let head = &full_hash[..n.min(full_hash.len())];
        head == hash_prefix
    }

    /// `SetClientInfoFromConfig`.
    pub fn set_client_info_from_config(client_info: &mut ClientInfo, config: &SbProtocolConfig) {
        client_info.client_id = Some(config.client_name.clone());
        client_info.client_version = Some(config.version.clone());
    }

    /// `SetV5UserAgentHeader`: sets the User-Agent of a V5 request to the
    /// client name and the version, separated by a space.
    pub fn set_v5_user_agent_header(headers: &mut HttpRequestHeaders, config: &SbProtocolConfig) {
        let user_agent = format!("{} {}", config.client_name, config.version);
        headers.set_header(b"User-Agent", user_agent.as_bytes());
    }

    /// `GetListClientStatesFromStoreStateMap`: appends the client state of each
    /// list to `list_client_states`.
    pub fn get_list_client_states_from_store_state_map(
        store_state_map: &StoreStateMap,
        list_client_states: &mut Vec<Vec<u8>>,
    ) {
        list_client_states.extend(store_state_map.values().cloned());
    }

    /// `UpdateHeaders`: sets the header that makes the envelope server read a GET
    /// request as a POST.
    fn update_headers(headers: &mut HttpRequestHeaders) {
        headers.set_header_if_missing(b"X-HTTP-Method-Override", b"POST");
    }
}

/// `ComposeUrl`: the URL of a v4 request, from the prefix, the method, the
/// request and the key parameter.
fn compose_url(prefix: &[u8], method: &[u8], request_base64: &[u8], key_param: &[u8]) -> Vec<u8> {
    assert!(!prefix.is_empty() && !method.is_empty());
    let mut url = Vec::new();
    url.extend_from_slice(prefix);
    url.push(b'/');
    url.extend_from_slice(method);
    url.extend_from_slice(b"?$req=");
    url.extend_from_slice(request_base64);
    url.extend_from_slice(b"&$ct=application/x-protobuf");
    if !key_param.is_empty() {
        url.extend_from_slice(b"&key=");
        url.extend_from_slice(escape_query_param_value(key_param, true).as_bytes());
    }
    url
}

/// Removes the dots at both ends of `host`.
fn trim_dots(host: &[u8]) -> &[u8] {
    let start = host.iter().position(|&b| b != b'.').unwrap_or(host.len());
    let end = host
        .iter()
        .rposition(|&b| b != b'.')
        .map_or(start, |p| p + 1);
    &host[start..end.max(start)]
}

/// `StoresToCheck`: a set of list identifiers.
pub type StoresToCheck = HashSet<ListIdentifier>;

#[cfg(test)]
#[path = "sb_protocol_manager_util_tests.rs"]
mod tests;
