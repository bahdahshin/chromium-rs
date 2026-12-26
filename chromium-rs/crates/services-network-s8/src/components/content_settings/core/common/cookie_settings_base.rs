// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/cookie_settings_base.{h,cc}`.
//!
//! The C++ class `content_settings::CookieSettingsBase` is an abstract base
//! class. Its pure virtual methods are the trait methods that have no body
//! here, and its other methods are default methods. The C++ private virtual
//! methods are public trait methods here, since Rust has no friend access.
//!
//! The file is ported in full. The free functions `is_valid_setting`,
//! `is_allowed`, `get_first_party_url` and `get_content_settings_types` are the
//! static members, and the private helpers of the C++ file are private here.
//! `network::PermissionsPolicy`, which the storage access checks call, is not
//! ported: the caller implements [`PermissionsPolicy`].

use chromium_base::feature::FeatureList;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::ProviderType;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy_feature::PermissionsPolicyFeature;
use components_content_settings_s1::content_settings::{
    ContentSetting, SettingInfo, SettingSource,
};
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s1::url_util::change_web_socket_scheme_to_http_scheme;
use net_base_s3::features::THIRD_PARTY_STORAGE_PARTITIONING;
use net_cookies_s1::cookie_util::{self, StorageAccessStatus};
use net_cookies_s2::cookie_constants::CookieSourceScheme;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_url_request_s3::cookie_setting_override::{CookieSettingOverride, CookieSettingOverrides};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use services_network_s6::features::{
    ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS, POPULATE_PERMISSIONS_POLICY_ON_REQUEST,
    STORAGE_ACCESS_HEADERS_RESPECT_PERMISSIONS_POLICY,
};
use url_s3::origin::Origin;

use crate::components::content_settings::core::common::host_indexed_content_settings::ContentSettingsForOneType;

/// `network::PermissionsPolicy`, the part that the storage access checks call.
/// The C++ class is not ported. The caller supplies an implementation, as the
/// C++ caller supplies the policy of the request.
pub trait PermissionsPolicy {
    /// `IsFeatureEnabledForOrigin`.
    fn is_feature_enabled_for_origin(
        &self,
        feature: PermissionsPolicyFeature,
        origin: &Origin,
    ) -> bool;
}

/// `content_settings::CookieSettingsBase::ThirdPartyCookieAllowMechanism`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThirdPartyCookieAllowMechanism {
    /// No exemption.
    #[default]
    None = 0,
    /// Allowed by an explicit content setting.
    AllowByExplicitSetting = 1,
    /// Allowed by the global "allow third-party cookies" setting.
    AllowByGlobalSetting = 2,
    /// Allowed by a Storage Access API grant.
    AllowByStorageAccess = 6,
    /// Allowed by an enterprise policy that allows cookies for URLs.
    AllowByEnterprisePolicyCookieAllowedForUrls = 10,
    /// Allowed because the first-party scheme is in the allowed list.
    AllowByScheme = 19,
    /// Allowed by the sandbox value of the request.
    AllowBySandboxValue = 21,
}

/// `content_settings::CookieSettingsBase::ModifierMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModifierMode {
    /// No override.
    Undefined = 0,
    /// Force third-party cookies to be allowed.
    Allow = 1,
    /// Force third-party cookies to be blocked.
    Block = 3,
}

/// `content_settings::CookieSettingsBase::CookieSettingWithMetadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CookieSettingWithMetadata {
    cookie_setting: ContentSetting,
    allow_partitioned_cookies: bool,
    is_explicit_setting: bool,
    third_party_cookie_allow_mechanism: ThirdPartyCookieAllowMechanism,
    is_third_party_request: bool,
}

impl CookieSettingWithMetadata {
    /// Creates the setting, with the fields in the order of the C++ constructor.
    pub fn new(
        cookie_setting: ContentSetting,
        allow_partitioned_cookies: bool,
        is_explicit_setting: bool,
        third_party_cookie_allow_mechanism: ThirdPartyCookieAllowMechanism,
        is_third_party_request: bool,
    ) -> CookieSettingWithMetadata {
        CookieSettingWithMetadata {
            cookie_setting,
            allow_partitioned_cookies,
            is_explicit_setting,
            third_party_cookie_allow_mechanism,
            is_third_party_request,
        }
    }

    /// `BlockedByThirdPartyCookieBlocking`. The C++ `CHECK` is an `assert!`.
    pub fn blocked_by_third_party_cookie_blocking(&self) -> bool {
        let out = !is_allowed(self.cookie_setting) && self.allow_partitioned_cookies;
        assert!(!out || self.is_third_party_request);
        out
    }

    /// `cookie_setting()`.
    pub fn cookie_setting(&self) -> ContentSetting {
        self.cookie_setting
    }

    /// `allow_partitioned_cookies()`.
    pub fn allow_partitioned_cookies(&self) -> bool {
        self.allow_partitioned_cookies
    }

    /// `is_explicit_setting()`.
    pub fn is_explicit_setting(&self) -> bool {
        self.is_explicit_setting
    }

    /// `third_party_cookie_allow_mechanism()`.
    pub fn third_party_cookie_allow_mechanism(&self) -> ThirdPartyCookieAllowMechanism {
        self.third_party_cookie_allow_mechanism
    }

    /// `is_third_party_request()`.
    pub fn is_third_party_request(&self) -> bool {
        self.is_third_party_request
    }
}

impl Default for CookieSettingWithMetadata {
    fn default() -> Self {
        CookieSettingWithMetadata {
            cookie_setting: ContentSetting::Allow,
            allow_partitioned_cookies: true,
            is_explicit_setting: false,
            third_party_cookie_allow_mechanism: ThirdPartyCookieAllowMechanism::None,
            is_third_party_request: false,
        }
    }
}

/// The content settings types that the cookie settings use. The C++ is a
/// `base::fixed_flat_set`, here a sorted-by-use slice.
const COOKIE_SETTINGS_TYPES: [ContentSettingsType; 5] = [
    ContentSettingsType::COOKIES,
    ContentSettingsType::LEGACY_COOKIE_ACCESS,
    ContentSettingsType::STORAGE_ACCESS,
    ContentSettingsType::FEDERATED_IDENTITY_SHARING,
    ContentSettingsType::LEGACY_COOKIE_SCOPE,
];

/// `CookieSettingsBase::GetContentSettingsTypes`.
pub fn get_content_settings_types() -> &'static [ContentSettingsType] {
    &COOKIE_SETTINGS_TYPES
}

/// `CookieSettingsBase::IsValidSetting`.
pub fn is_valid_setting(setting: ContentSetting) -> bool {
    setting == ContentSetting::Allow
        || setting == ContentSetting::SessionOnly
        || setting == ContentSetting::Block
}

/// `CookieSettingsBase::IsAllowed`.
pub fn is_allowed(setting: ContentSetting) -> bool {
    debug_assert!(is_valid_setting(setting));
    setting == ContentSetting::Allow || setting == ContentSetting::SessionOnly
}

/// `CookieSettingsBase::GetFirstPartyURL`: the top-level origin's URL, or the
/// representative URL of the site for cookies if there is no top-level origin.
pub fn get_first_party_url(
    site_for_cookies: &SiteForCookies,
    top_frame_origin: Option<&Origin>,
) -> GURL {
    let deps = Url::default();
    match top_frame_origin {
        Some(origin) => origin.get_url(&deps),
        None => site_for_cookies.representative_url(&deps),
    }
}

/// `IsEligibleForStorageAccess` of the C++ file. Returns true if the request is
/// eligible for storage access.
fn is_eligible_for_storage_access(overrides: &CookieSettingOverrides) -> bool {
    overrides.contains(&CookieSettingOverride::StorageAccessGrantEligible)
        || overrides.contains(&CookieSettingOverride::StorageAccessGrantEligibleViaHeader)
}

/// `IsStorageAccessAllowedByPermissionsPolicy` of the C++ file. Returns true if
/// the `permissions_policy` allows the "storage-access" feature for `origin`.
fn is_storage_access_allowed_by_permissions_policy(
    origin: &Origin,
    features: &FeatureList,
    permissions_policy: Option<&dyn PermissionsPolicy>,
) -> bool {
    if !features.is_enabled(&POPULATE_PERMISSIONS_POLICY_ON_REQUEST)
        || !features.is_enabled(&STORAGE_ACCESS_HEADERS_RESPECT_PERMISSIONS_POLICY)
    {
        return true;
    }
    // The C++ `CHECK`.
    assert!(permissions_policy.is_some());
    permissions_policy.is_some_and(|policy| {
        policy.is_feature_enabled_for_origin(PermissionsPolicyFeature::kStorageAccessAPI, origin)
    })
}

/// `IsThirdPartyPartitionedStorageEnabled` of the C++ file.
fn is_third_party_partitioned_storage_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&THIRD_PARTY_STORAGE_PARTITIONING)
}

/// `IsThirdPartyRequest` of the C++ file. The static cookie policy
/// `BLOCK_ALL_THIRD_PARTY_COOKIES` refuses a request that is not first party.
fn is_third_party_request(
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    suffixes: &dyn SuffixSet,
) -> bool {
    !site_for_cookies.is_first_party(&Url::default(), suffixes, url)
}

/// `IsAllowedBySandboxValue` of the C++ file.
fn is_allowed_by_sandbox_value(
    url: &GURL,
    first_party_url: &GURL,
    overrides: &CookieSettingOverrides,
    suffixes: &dyn SuffixSet,
) -> bool {
    if !overrides.contains(&CookieSettingOverride::AllowSameSiteNoneCookiesInSandbox) {
        return false;
    }
    let deps = Url::default();
    let origin = Origin::create(&deps, url);
    let first_party_origin = Origin::create(&deps, first_party_url);
    SchemefulSite::is_same_site_origins(&deps, suffixes, &origin, &first_party_origin)
}

/// `IsAllowedByStorageAccessGrant` of the C++ file.
fn is_allowed_by_storage_access_grant<B: CookieSettingsBase + ?Sized>(
    base: &B,
    url: &GURL,
    first_party_url: &GURL,
    overrides: &CookieSettingOverrides,
) -> bool {
    if !overrides.contains(&CookieSettingOverride::StorageAccessGrantEligible)
        && !overrides.contains(&CookieSettingOverride::StorageAccessGrantEligibleViaHeader)
    {
        return false;
    }
    let deps = Url::default();
    let origin = Origin::create(&deps, url);
    let first_party_origin = Origin::create(&deps, first_party_url);
    if SchemefulSite::is_same_site_origins(&deps, base.suffixes(), &origin, &first_party_origin) {
        return true;
    }
    if base.get_content_setting(
        url,
        first_party_url,
        ContentSettingsType::STORAGE_ACCESS,
        None,
    ) == ContentSetting::Allow
    {
        return true;
    }
    overrides.contains(&CookieSettingOverride::StorageAccessGrantEligible)
        && base.get_content_setting(
            url,
            first_party_url,
            ContentSettingsType::FEDERATED_IDENTITY_SHARING,
            None,
        ) == ContentSetting::Allow
}

/// The outcome of `CookieSettingsBase::DecideAccess`.
enum AccessDecision {
    AllowAll(ThirdPartyCookieAllowMechanism),
    AllowPartitioned,
    BlockAll,
}

/// `CookieSettingsBase::DecideAccess`.
#[allow(clippy::too_many_arguments)]
fn decide_access<B: CookieSettingsBase + ?Sized>(
    base: &B,
    suffixes: &dyn SuffixSet,
    url: &GURL,
    first_party_url: &GURL,
    is_third_party_request: bool,
    overrides: &CookieSettingOverrides,
    setting: ContentSetting,
    is_explicit_setting: bool,
    block_third_party_cookies: bool,
    setting_info: &SettingInfo,
) -> AccessDecision {
    assert!(!url.scheme_is_ws_or_wss());

    if !is_allowed(setting) {
        return AccessDecision::BlockAll;
    }
    if !is_third_party_request {
        return AccessDecision::AllowAll(ThirdPartyCookieAllowMechanism::None);
    }
    if !block_third_party_cookies {
        return AccessDecision::AllowAll(ThirdPartyCookieAllowMechanism::AllowByGlobalSetting);
    }
    let first_party_scheme = std::str::from_utf8(first_party_url.scheme()).unwrap_or("");
    if base.is_third_party_cookies_allowed_scheme(first_party_scheme) {
        return AccessDecision::AllowAll(ThirdPartyCookieAllowMechanism::AllowByScheme);
    }
    if is_allowed_by_storage_access_grant(base, url, first_party_url, overrides) {
        return AccessDecision::AllowAll(ThirdPartyCookieAllowMechanism::AllowByStorageAccess);
    }
    if is_allowed_by_sandbox_value(url, first_party_url, overrides, suffixes) {
        return AccessDecision::AllowAll(ThirdPartyCookieAllowMechanism::AllowBySandboxValue);
    }
    if is_explicit_setting && setting_info.source == SettingSource::Policy {
        return AccessDecision::AllowAll(
            ThirdPartyCookieAllowMechanism::AllowByEnterprisePolicyCookieAllowedForUrls,
        );
    }
    if is_explicit_setting {
        return AccessDecision::AllowAll(ThirdPartyCookieAllowMechanism::AllowByExplicitSetting);
    }
    AccessDecision::AllowPartitioned
}

/// The part of `CookieSettingsBase` that `CookieSettings` implements, and the
/// methods that the base class computes from them. The required methods are
/// the C++ pure virtual methods, or the methods that the C++ base reads from
/// its subclass.
pub trait CookieSettingsBase {
    /// The suffix list that the same-site and first-party checks use.
    fn suffixes(&self) -> &dyn SuffixSet;

    /// The feature flags that the base class reads. The C++ reads the global
    /// `base::FeatureList`.
    fn features(&self) -> &FeatureList;

    /// `GetContentSetting`, the C++ private pure virtual method. Returns the
    /// setting of `content_type` for the two URLs, and fills in `info` if it is
    /// given.
    fn get_content_setting(
        &self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
        info: Option<&mut SettingInfo>,
    ) -> ContentSetting;

    /// `ShouldAlwaysAllowCookies`, the C++ private pure virtual method.
    fn should_always_allow_cookies(
        &self,
        url: &GURL,
        first_party_url: &GURL,
        overrides: &CookieSettingOverrides,
    ) -> bool;

    /// `ShouldBlockThirdPartyCookies`, the C++ private pure virtual method.
    fn should_block_third_party_cookies(
        &self,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
    ) -> bool;

    /// `IsThirdPartyCookiesAllowedScheme`, the C++ private pure virtual method.
    fn is_third_party_cookies_allowed_scheme(&self, scheme: &str) -> bool;

    /// `GetModifierMode`.
    fn get_modifier_mode(
        &self,
        _top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
    ) -> ModifierMode {
        if overrides.contains(&CookieSettingOverride::ForceDisableThirdPartyCookies) {
            return ModifierMode::Block;
        }
        if overrides.contains(&CookieSettingOverride::ForceEnableThirdPartyCookies) {
            return ModifierMode::Allow;
        }
        ModifierMode::Undefined
    }

    /// `MaybeBlockThirdPartyCookiesPerModifiers`.
    fn maybe_block_third_party_cookies_per_modifiers(
        &self,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
    ) -> Option<bool> {
        match self.get_modifier_mode(top_frame_origin, overrides) {
            ModifierMode::Allow => Some(false),
            ModifierMode::Block => Some(true),
            ModifierMode::Undefined => None,
        }
    }

    /// `ShouldDeleteCookieOnExit`. Returns whether a cookie for `domain` with
    /// `scheme` must be deleted when the session ends, given the rules of
    /// `cookie_settings`.
    fn should_delete_cookie_on_exit(
        &self,
        cookie_settings: &ContentSettingsForOneType,
        domain: &str,
        scheme: CookieSourceScheme,
    ) -> bool {
        let origin = net_cookies_s1::cookie_util::cookie_origin_to_url(
            domain,
            scheme == CookieSourceScheme::Secure,
        );
        let mut setting_info = SettingInfo::default();
        let setting = self.get_content_setting(
            &origin,
            &GURL::default(),
            ContentSettingsType::COOKIES,
            Some(&mut setting_info),
        );
        debug_assert!(is_valid_setting(setting));
        if setting == ContentSetting::Allow {
            return false;
        }
        let unset_or_insecure_without_binding = (scheme == CookieSourceScheme::NonSecure
            && !net_cookies_s1::cookie_util::is_scheme_bound_cookies_enabled(self.features()))
            || scheme == CookieSourceScheme::Unset;
        if unset_or_insecure_without_binding {
            return self.should_delete_cookie_on_exit(
                cookie_settings,
                domain,
                CookieSourceScheme::Secure,
            );
        }
        let mut matches_session_only_rule = false;
        for entry in cookie_settings {
            if entry.source == ProviderType::kWebuiAllowlistProvider
                && !entry.secondary_pattern.matches_all_hosts()
            {
                continue;
            }
            let host = if entry.primary_pattern.matches_all_hosts() {
                entry.secondary_pattern.get_host()
            } else {
                entry.primary_pattern.get_host()
            };
            if net_cookies_s1::cookie_util::is_domain_match(domain, host) {
                if entry.get_content_setting() == ContentSetting::Allow {
                    return false;
                } else if entry.get_content_setting() == ContentSetting::SessionOnly {
                    matches_session_only_rule = true;
                }
            }
        }
        setting == ContentSetting::SessionOnly || matches_session_only_rule
    }

    /// `GetCookieSettingInternal`. The core of the C++ decision: the setting
    /// of the cookies of `request_url` in `site_for_cookies`, with the metadata
    /// of how the decision was made. `info` receives the setting's rule when
    /// it is given.
    fn get_cookie_setting_internal(
        &self,
        request_url: &GURL,
        site_for_cookies: &SiteForCookies,
        first_party_url: &GURL,
        overrides: &CookieSettingOverrides,
        info: Option<&mut SettingInfo>,
    ) -> CookieSettingWithMetadata {
        let deps = Url::default();
        let websocket_mapped_url;
        let url: &GURL = if request_url.scheme_is_ws_or_wss() {
            websocket_mapped_url = change_web_socket_scheme_to_http_scheme(&deps, request_url);
            &websocket_mapped_url
        } else {
            request_url
        };

        let allow_partitioned_cookies =
            !overrides.contains(&CookieSettingOverride::ForceDisablePartitionedCookies);

        if self.should_always_allow_cookies(url, first_party_url, overrides) {
            if let Some(info) = info {
                *info = SettingInfo::default();
            }
            return CookieSettingWithMetadata::new(
                ContentSetting::Allow,
                allow_partitioned_cookies,
                false,
                ThirdPartyCookieAllowMechanism::None,
                false,
            );
        }

        let is_third_party = is_third_party_request(url, site_for_cookies, self.suffixes());

        let mut setting_info = SettingInfo::default();
        let cookie_setting = self.get_content_setting(
            url,
            first_party_url,
            ContentSettingsType::COOKIES,
            Some(&mut setting_info),
        );

        let is_explicit_setting = !setting_info.primary_pattern.matches_all_hosts()
            || !setting_info.secondary_pattern.matches_all_hosts();

        let block_third_party_cookies = self.should_block_third_party_cookies(
            Some(&Origin::create(&deps, first_party_url)),
            overrides,
        );

        let choice = decide_access(
            self,
            self.suffixes(),
            url,
            first_party_url,
            is_third_party,
            overrides,
            cookie_setting,
            is_explicit_setting,
            block_third_party_cookies,
            &setting_info,
        );

        match choice {
            AccessDecision::AllowAll(mechanism) => {
                assert!(is_allowed(cookie_setting));
                assert!(
                    !is_third_party
                        || !block_third_party_cookies
                        || mechanism != ThirdPartyCookieAllowMechanism::None
                );
                assert!(is_third_party || mechanism == ThirdPartyCookieAllowMechanism::None);
                if let Some(info) = info {
                    *info = setting_info;
                }
                let out = CookieSettingWithMetadata::new(
                    cookie_setting,
                    allow_partitioned_cookies,
                    is_explicit_setting,
                    mechanism,
                    is_third_party,
                );
                assert!(!out.blocked_by_third_party_cookie_blocking());
                out
            }
            AccessDecision::AllowPartitioned => {
                assert!(is_third_party);
                assert!(block_third_party_cookies);
                assert!(!is_explicit_setting);
                if let Some(info) = info {
                    *info = setting_info;
                }
                let out = CookieSettingWithMetadata::new(
                    ContentSetting::Block,
                    allow_partitioned_cookies,
                    is_explicit_setting,
                    ThirdPartyCookieAllowMechanism::None,
                    is_third_party,
                );
                assert_eq!(
                    out.blocked_by_third_party_cookie_blocking(),
                    allow_partitioned_cookies
                );
                out
            }
            AccessDecision::BlockAll => {
                assert_eq!(cookie_setting, ContentSetting::Block);
                if let Some(info) = info {
                    *info = setting_info;
                }
                let out = CookieSettingWithMetadata::new(
                    ContentSetting::Block,
                    false,
                    is_explicit_setting,
                    ThirdPartyCookieAllowMechanism::None,
                    is_third_party,
                );
                assert!(!out.blocked_by_third_party_cookie_blocking());
                out
            }
        }
    }

    /// `GetCookieSetting`: the setting of the cookies, without the metadata.
    fn get_cookie_setting(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        first_party_url: &GURL,
        overrides: &CookieSettingOverrides,
        info: Option<&mut SettingInfo>,
    ) -> ContentSetting {
        self.get_cookie_setting_internal(url, site_for_cookies, first_party_url, overrides, info)
            .cookie_setting()
    }

    /// `GetThirdPartyCookieAllowMechanism`.
    fn get_third_party_cookie_allow_mechanism(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        first_party_url: &GURL,
        overrides: &CookieSettingOverrides,
        info: Option<&mut SettingInfo>,
    ) -> ThirdPartyCookieAllowMechanism {
        self.get_cookie_setting_internal(url, site_for_cookies, first_party_url, overrides, info)
            .third_party_cookie_allow_mechanism()
    }

    /// `IsFullCookieAccessAllowed`. Returns whether the unpartitioned cookies
    /// of `url` are allowed. The metadata is set when `cookie_settings` is
    /// given, and it is not set when the partition key forbids unpartitioned
    /// cookie access.
    fn is_full_cookie_access_allowed(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
        cookie_partition_key: Option<&CookiePartitionKey>,
        cookie_settings: Option<&mut CookieSettingWithMetadata>,
    ) -> bool {
        if cookie_partition_key.is_some_and(|key| key.forbids_unpartitioned_cookie_access()) {
            return false;
        }
        let first_party_url = get_first_party_url(site_for_cookies, top_frame_origin);
        let setting = self.get_cookie_setting_internal(
            url,
            site_for_cookies,
            &first_party_url,
            overrides,
            None,
        );
        if let Some(out) = cookie_settings {
            *out = setting;
        }
        is_allowed(setting.cookie_setting())
    }

    /// `IsAnyStorageAccessAllowed`. Returns whether any cookie or storage
    /// access is allowed. A nonce of the partition key is left out for the
    /// check of the site-level permission, as the C++ does.
    fn is_any_storage_access_allowed(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
        cookie_partition_key: Option<&CookiePartitionKey>,
        cookie_settings: Option<&mut CookieSettingWithMetadata>,
    ) -> bool {
        let nonceless_partition_key: Option<CookiePartitionKey> = match cookie_partition_key {
            Some(key) if CookiePartitionKey::has_nonce(Some(key)) => {
                CookiePartitionKey::from_storage_key_components(
                    key.site().clone(),
                    CookiePartitionKey::bool_to_ancestor_chain_bit(key.is_third_party()),
                    None,
                )
            }
            Some(key) => Some(key.clone()),
            None => None,
        };

        let mut setting_with_metadata = CookieSettingWithMetadata::default();
        let allow = self.is_full_cookie_access_allowed(
            url,
            site_for_cookies,
            top_frame_origin,
            overrides,
            nonceless_partition_key.as_ref(),
            Some(&mut setting_with_metadata),
        );
        if let Some(out) = cookie_settings {
            *out = setting_with_metadata;
        }

        allow
            || (setting_with_metadata.blocked_by_third_party_cookie_blocking()
                && is_third_party_partitioned_storage_enabled(self.features()))
            // Allow storage when --test-third-party-cookie-phaseout is used, but
            // ensure that only partitioned storage is available. This developer
            // flag is meant to simulate Chrome's behavior when 3P cookies are
            // turned down to help developers test their site.
            || (cookie_util::is_force_third_party_cookie_blocking_enabled(self.features())
                && !overrides.contains(&CookieSettingOverride::ForceDisablePartitionedCookies))
    }

    /// `IsCookieSessionOnly`. Whether the setting of the cookies of `origin` is
    /// session-only, with no first-party URL.
    fn is_cookie_session_only(&self, origin: &GURL) -> bool {
        let mut setting_info = SettingInfo::default();
        let setting = self.get_content_setting(
            origin,
            &GURL::default(),
            ContentSettingsType::COOKIES,
            Some(&mut setting_info),
        );
        debug_assert!(is_valid_setting(setting));
        setting == ContentSetting::SessionOnly
    }

    /// `GetStorageAccessStatus`. Returns `None` for a first-party request.
    /// Otherwise returns how the Storage Access API applies to the request.
    #[allow(clippy::too_many_arguments)]
    fn get_storage_access_status(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
        cookie_partition_key: Option<&CookiePartitionKey>,
        permissions_policy: Option<&dyn PermissionsPolicy>,
        is_storage_access_potentially_allowed: bool,
    ) -> Option<StorageAccessStatus> {
        if !is_third_party_request(url, site_for_cookies, self.suffixes()) {
            return None;
        }
        let enforce_storage_access_restrictions = !is_storage_access_potentially_allowed
            && self
                .features()
                .is_enabled(&ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS);
        // Callers must have already stripped Storage Access overrides when storage
        // access is not potentially allowed.
        assert!(!enforce_storage_access_restrictions || !is_eligible_for_storage_access(overrides));

        // Third-party cookies are already allowed, through non-SAA rules or an
        // active SAA override.
        if self.is_full_cookie_access_allowed(
            url,
            site_for_cookies,
            top_frame_origin,
            overrides,
            cookie_partition_key,
            None,
        ) {
            return Some(StorageAccessStatus::Active);
        }
        // If storage access is not potentially allowed, the request cannot opt in
        // via Storage Access Headers. If `overrides` was already eligible for
        // storage access, no grant permits access, so a header would not help.
        if enforce_storage_access_restrictions || is_eligible_for_storage_access(overrides) {
            return Some(StorageAccessStatus::None);
        }
        let origin = Origin::create(&Url::default(), url);
        if !is_storage_access_allowed_by_permissions_policy(
            &origin,
            self.features(),
            permissions_policy,
        ) {
            return Some(StorageAccessStatus::None);
        }
        let mut header_overrides = overrides.clone();
        header_overrides.insert(CookieSettingOverride::StorageAccessGrantEligibleViaHeader);
        if self.is_full_cookie_access_allowed(
            url,
            site_for_cookies,
            top_frame_origin,
            &header_overrides,
            cookie_partition_key,
            None,
        ) {
            return Some(StorageAccessStatus::Inactive);
        }
        Some(StorageAccessStatus::None)
    }
}
