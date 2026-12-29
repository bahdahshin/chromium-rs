// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/cookie_settings_unittest.cc`.
//!
//! Differences from the C++ test fixtures:
//!
//! - `CookieSettingsTestBase` is the helper functions of this module. Its
//!   mock clock is a [`TestClock`] that the test passes to the settings with
//!   [`CookieSettings::with_clock`], so that `FastForwardBy` is
//!   `TestClock::advance`. Its `base::MetricsSubSampler` and the histogram
//!   tester have no effect here, since the settings record no metrics.
//! - `ScopedFeatureList` is a [`FeatureList`] that is passed to
//!   [`CookieSettings::with_features`]. The settings copy the feature list when
//!   they are made, so features must be set before the settings are made.
//! - `CookieSettingsTestP` is [`TestP`], with [`TestP::all`] as its
//!   `INSTANTIATE_TEST_SUITE_P` values. A failing case names the failing
//!   combination in its message.
//! - `network::PermissionsPolicy` is not ported. The storage access tests use
//!   [`TestPermissionsPolicy`], which holds the two parts of
//!   `CreateFromParsedPolicy` that the tests use: the allowed origins and
//!   `matches_all_origins`. It answers only for the `storage-access` feature.
//!   The expected values are the C++ ones, and the logic that uses the policy
//!   is the ported `get_storage_access_status`.
//! - `url::ScopedSchemeRegistryForTests` and `url::AddStandardScheme` are used
//!   as in the C++ for the `chrome` scheme.
//! - `ForceEnableOverride` and `LegacyCookieFastPath` tests are loops over
//!   their parameter values.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta, TestClock};
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::ProviderType;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy_feature::PermissionsPolicyFeature;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings::{
    ContentSetting, ContentSettingPatternSource,
};
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s3::features::{FORCE_THIRD_PARTY_COOKIE_BLOCKING, THIRD_PARTY_STORAGE_PARTITIONING};
use net_base_s5::network_delegate::PrivacySetting;
use net_cookies_s1::canonical_cookie::{
    CanonicalCookie, CookieAccessResultList, CookieWithAccessResult,
};
use net_cookies_s1::cookie_util::StorageAccessStatus;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    CookieAccessSemantics, CookiePriority, CookieSameSite, CookieScopeSemantics,
    CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, ExclusionReasonBitset, ExemptionReason, WarningReason,
};
use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_url_request_s3::cookie_setting_override::{CookieSettingOverride, CookieSettingOverrides};
use services_network_s6::features::{
    ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS, FAST_PATH_UNIFORM_LEGACY_COOKIE_SETTINGS,
    POPULATE_PERMISSIONS_POLICY_ON_REQUEST, STORAGE_ACCESS_HEADERS_RESPECT_PERMISSIONS_POLICY,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s2::url_util::{add_standard_scheme, ScopedSchemeRegistryForTests};
use url_s3::origin::Origin;
use url_4::scheme_registry::SchemeType;

use crate::components::content_settings::core::common::cookie_settings_base::{
    CookieSettingsBase, PermissionsPolicy,
};
use crate::cookie_settings::{default_suffix_list, CookieSettings};

const K_URL: &str = "http://foo.com";
const K_SECURE_SCHEMED_URL: &str = "https://foo.com";
const K_OTHER_URL: &str = "http://other.com";
const K_UNRELATED_URL: &str = "http://unrelated.com";
const K_DOMAIN_URL: &str = "http://example.com";
const K_SUB_DOMAIN_URL: &str = "http://www.corp.example.com";
const K_CHROME_SCHEME: &str = "chrome";
const K_CHROME_SCHEMED_URL: &str = "chrome://new-tab-page/";
const K_DOMAIN: &str = "example.com";
const K_DOT_DOMAIN: &str = ".example.com";
const K_SUB_DOMAIN: &str = "www.corp.example.com";
const K_OTHER_DOMAIN: &str = "not-example.com";
const K_DOMAIN_WILDCARD_PATTERN: &str = "[*.]example.com";
const K_COOKIE_NAME: &str = "name";

/// `CookieSettingsTest::CreateSetting`, without the expiration.
fn create_setting(
    primary_pattern: &str,
    secondary_pattern: &str,
    setting: ContentSetting,
) -> ContentSettingPatternSource {
    ContentSettingPatternSource::new(
        &ContentSettingsPattern::from_string(primary_pattern),
        &ContentSettingsPattern::from_string(secondary_pattern),
        Value::from(setting as i32),
        ProviderType::kNone,
        false,
        RuleMetaData::default(),
    )
}

/// `CookieSettingsTestBase::CreateSetting` with the expiration, the provider
/// and the off-the-record flag. The lifetime is the time to the expiration on
/// `clock`.
fn create_setting_with(
    clock: &TestClock,
    primary_pattern: &str,
    secondary_pattern: &str,
    setting: ContentSetting,
    expiration: Time,
    source: ProviderType,
    off_the_record: bool,
) -> ContentSettingPatternSource {
    let mut metadata = RuleMetaData::default();
    let lifetime = if expiration.is_null() {
        TimeDelta::ZERO
    } else {
        expiration - clock.now()
    };
    metadata.set_expiration_and_lifetime(expiration, lifetime);
    ContentSettingPatternSource::new(
        &ContentSettingsPattern::from_string(primary_pattern),
        &ContentSettingsPattern::from_string(secondary_pattern),
        Value::from(setting as i32),
        source,
        off_the_record,
        metadata,
    )
}

/// `settings.set_content_settings(type, {...})`.
fn set_content_settings(
    settings: &mut CookieSettings,
    content_type: ContentSettingsType,
    rules: Vec<ContentSettingPatternSource>,
) {
    settings.set_content_settings(content_type, &rules);
}

/// `CookieSettings()` with the given features, and the clock `clock`.
fn settings_with(clock: &TestClock, features: FeatureList) -> CookieSettings {
    CookieSettings::with_clock(features, default_suffix_list(), Rc::new(clock.clone()))
}

/// `CookieSettings()` with the default features, and the clock `clock`.
fn settings(clock: &TestClock) -> CookieSettings {
    settings_with(clock, FeatureList::default())
}

/// `CookieSettings()` with the default features and clock.
fn new_settings() -> CookieSettings {
    settings(&TestClock::default())
}

fn overrides_of(overrides: &[CookieSettingOverride]) -> CookieSettingOverrides {
    overrides.iter().copied().collect()
}

/// `net::SiteForCookies()`: matches no URL.
fn sfc_null() -> SiteForCookies {
    SiteForCookies::default()
}

/// `net::SiteForCookies::FromUrl(GURL(url))`.
fn sfc_from_url(url: &str) -> SiteForCookies {
    let suffixes = default_suffix_list();
    SiteForCookies::from_url(&Url::default(), suffixes.as_ref(), &gurl(url))
}

/// `net::SiteForCookies(net::SchemefulSite(origin))`.
fn sfc_from_origin(origin: &Origin) -> SiteForCookies {
    let suffixes = default_suffix_list();
    let site = SchemefulSite::from_origin(&Url::default(), suffixes.as_ref(), origin);
    SiteForCookies::new(&Url::default(), site)
}

/// `GURL::spec()` as text. The spec of a URL is ASCII.
fn spec(url: &GURL) -> &str {
    std::str::from_utf8(url.spec()).expect("a URL spec is ASCII")
}

/// `url::Origin::Create(GURL(url))`.
fn origin_of(url: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(url))
}

/// `net::SchemefulSite(GURL(url))`.
fn site_of(url: &str) -> SchemefulSite {
    let suffixes = default_suffix_list();
    SchemefulSite::from_url(&Url::default(), suffixes.as_ref(), &gurl(url))
}

/// `net::CookiePartitionKey::FromURLForTesting(GURL(url))`, with the default
/// cross-site bit and no nonce.
fn partition_key(url: &str) -> CookiePartitionKey {
    partition_key_with(url, AncestorChainBit::CrossSite, None)
}

fn partition_key_with(
    url: &str,
    ancestor_chain_bit: AncestorChainBit,
    nonce: Option<UnguessableToken>,
) -> CookiePartitionKey {
    let suffixes = default_suffix_list();
    CookiePartitionKey::from_url_for_testing(
        &Url::default(),
        suffixes.as_ref(),
        &gurl(url),
        ancestor_chain_bit,
        nonce,
    )
}

/// `MakeCanonicalCookie`: a cookie that is not SameSite=None.
fn make_canonical_cookie(
    name: &str,
    domain: &str,
    partition_key: Option<CookiePartitionKey>,
) -> CanonicalCookie {
    make_cookie(name, domain, CookieSameSite::Unspecified, partition_key)
}

/// `MakeCanonicalSameSiteNoneCookie`.
fn make_canonical_same_site_none_cookie(
    name: &str,
    domain: &str,
    partition_key: Option<CookiePartitionKey>,
) -> CanonicalCookie {
    make_cookie(name, domain, CookieSameSite::NoRestriction, partition_key)
}

fn make_cookie(
    name: &str,
    domain: &str,
    same_site: CookieSameSite,
    partition_key: Option<CookiePartitionKey>,
) -> CanonicalCookie {
    CanonicalCookie::create_unsafe_cookie_for_testing(
        name,
        "1",
        domain,
        "/",
        Time::default(),
        Time::default(),
        Time::default(),
        Time::default(),
        true,
        false,
        same_site,
        CookiePriority::default(),
        CookieSourceType::Other,
        partition_key,
        CookieSourceScheme::Unset,
        -1,
    )
}

/// A `CookieAccessResult` with the default status, as `{*cookie, {}}`.
fn with_default_result(cookie: CanonicalCookie) -> CookieWithAccessResult {
    CookieWithAccessResult {
        cookie,
        access_result: CookieAccessResult::default(),
    }
}

/// A `CookieAccessResult` with the given status.
fn with_status(cookie: CanonicalCookie, status: CookieInclusionStatus) -> CookieWithAccessResult {
    CookieWithAccessResult {
        cookie,
        access_result: CookieAccessResult::from(status),
    }
}

/// `CookieInclusionStatus::MakeFromReasonsForTesting({exclusions})`.
fn status_with_exclusions(exclusions: &[ExclusionReason]) -> CookieInclusionStatus {
    CookieInclusionStatus::make_from_reasons_for_testing(
        exclusion_set(exclusions),
        Default::default(),
        ExemptionReason::None,
    )
}

fn exclusion_set(exclusions: &[ExclusionReason]) -> ExclusionReasonBitset {
    exclusions.iter().copied().collect()
}

/// The names of the cookies in `list`, sorted.
fn sorted_names(list: &CookieAccessResultList) -> Vec<&str> {
    let mut names: Vec<&str> = list.iter().map(|c| c.cookie.name()).collect();
    names.sort_unstable();
    names
}

/// `UnorderedElementsAre` on the names of the cookies.
fn assert_names(list: &CookieAccessResultList, expected: &[&str]) {
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(sorted_names(list), expected);
}

/// The inclusion status of the one cookie named `name` in `list`.
fn status_of<'a>(list: &'a CookieAccessResultList, name: &str) -> &'a CookieInclusionStatus {
    let found: Vec<&'a CookieWithAccessResult> =
        list.iter().filter(|c| c.cookie.name() == name).collect();
    assert_eq!(found.len(), 1, "cookie {name}");
    &found[0].access_result.status
}

/// `CookieSettingsTest::IsCookieAccessible`, through a check with the
/// expected exclusion and warning reason.
fn check_third_party_accessibility(
    settings: &CookieSettings,
    cookie: &CanonicalCookie,
    overrides: &CookieSettingOverrides,
    expected_exclusion_reason: Option<ExclusionReason>,
    expected_warning_reason: Option<WarningReason>,
) -> bool {
    let mut status = CookieInclusionStatus::default();
    let allowed = settings.is_cookie_accessible(
        cookie,
        &gurl(K_URL),
        &sfc_null(),
        Some(&origin_of(K_OTHER_URL)),
        overrides,
        Some(&mut status),
    );
    // EXPECT_NE(allowed, expected_exclusion_reason.has_value()).
    assert_ne!(allowed, expected_exclusion_reason.is_some());
    assert_eq!(allowed, status.is_include());
    if let Some(reason) = expected_exclusion_reason {
        assert!(status.has_exclusion_reason(reason));
    }
    if let Some(reason) = expected_warning_reason {
        assert!(status.has_warning_reason(reason));
    }
    allowed
}

/// `CookieSettingsTestP`'s parameters: `GrantSource` and `BlockSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GrantSource {
    /// Not eligible for additional grants.
    NoneGranted,
    /// Eligible for Storage Access grants via API usage.
    StorageAccessGrantsEligibleViaApi,
    /// Can use Storage Access permission grants via an HTTP response header.
    StorageAccessGrantsEligibleViaHeader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockSource {
    /// 3PCD is not enabled. But the test case can still block 3pc.
    NoneBlocked,
    /// Third-party cookie blocking is enabled through a flag.
    ForceThirdPartyCookieBlockingFlagEnabled,
}

/// One combination of the parameters of `CookieSettingsTestP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TestP {
    grant: GrantSource,
    block: BlockSource,
}

impl TestP {
    /// The values of `INSTANTIATE_TEST_SUITE_P`: the product of the two lists.
    fn all() -> Vec<TestP> {
        let grants = [
            GrantSource::NoneGranted,
            GrantSource::StorageAccessGrantsEligibleViaApi,
            GrantSource::StorageAccessGrantsEligibleViaHeader,
        ];
        let blocks = [
            BlockSource::NoneBlocked,
            BlockSource::ForceThirdPartyCookieBlockingFlagEnabled,
        ];
        grants
            .iter()
            .flat_map(|&grant| blocks.iter().map(move |&block| TestP { grant, block }))
            .collect()
    }

    /// The feature list of the test: the flag features when the block source
    /// is the flag.
    fn features(&self) -> FeatureList {
        let mut features = FeatureList::default();
        if self.is_force_third_party_cookie_blocking_flag_enabled() {
            features.set_enabled(&FORCE_THIRD_PARTY_COOKIE_BLOCKING, true);
            features.set_enabled(&THIRD_PARTY_STORAGE_PARTITIONING, true);
        }
        features
    }

    /// Whether the setting comes from the testing flag if the test case has
    /// 3pc blocked.
    fn is_force_third_party_cookie_blocking_flag_enabled(&self) -> bool {
        self.block == BlockSource::ForceThirdPartyCookieBlockingFlagEnabled
    }

    fn is_tpcd_enabled(&self) -> bool {
        self.is_force_third_party_cookie_blocking_flag_enabled()
    }

    fn is_storage_access_grant_eligible_via_api(&self) -> bool {
        self.grant == GrantSource::StorageAccessGrantsEligibleViaApi
    }

    fn is_storage_access_grant_eligible_via_header(&self) -> bool {
        self.grant == GrantSource::StorageAccessGrantsEligibleViaHeader
    }

    fn overrides(&self) -> CookieSettingOverrides {
        let mut overrides = CookieSettingOverrides::new();
        if self.is_storage_access_grant_eligible_via_api() {
            overrides.insert(CookieSettingOverride::StorageAccessGrantEligible);
        }
        if self.is_storage_access_grant_eligible_via_header() {
            overrides.insert(CookieSettingOverride::StorageAccessGrantEligibleViaHeader);
        }
        overrides
    }

    /// Assumes that cookie access would be blocked if not for a Storage Access
    /// API grant. `allow` is the setting if access is expected to be allowed.
    fn setting_with_saa_override(&self, allow: ContentSetting) -> ContentSetting {
        assert!(allow == ContentSetting::Allow || allow == ContentSetting::SessionOnly);
        if self.is_storage_access_grant_eligible_via_api()
            || self.is_storage_access_grant_eligible_via_header()
        {
            allow
        } else {
            ContentSetting::Block
        }
    }

    /// Assumes that cookie access would be blocked if not for some usage of the
    /// Storage Access API. This is not the same as a SAA permission grant.
    fn setting_with_saa_via_api(&self, allow: ContentSetting) -> ContentSetting {
        assert!(allow == ContentSetting::Allow || allow == ContentSetting::SessionOnly);
        if self.is_storage_access_grant_eligible_via_api() {
            allow
        } else {
            ContentSetting::Block
        }
    }

    /// The settings of the test, with the clock `clock`.
    fn settings(&self, clock: &TestClock) -> CookieSettings {
        settings_with(clock, self.features())
    }
}

/// `network::PermissionsPolicy::CreateFromParsedPolicy` with one declaration
/// for `storage-access`: the origins the declaration allows, and whether it
/// matches all origins. See the module documentation.
struct TestPermissionsPolicy {
    allowed_origins: Vec<Origin>,
    matches_all_origins: bool,
}

impl PermissionsPolicy for TestPermissionsPolicy {
    fn is_feature_enabled_for_origin(
        &self,
        feature: PermissionsPolicyFeature,
        origin: &Origin,
    ) -> bool {
        feature == PermissionsPolicyFeature::kStorageAccessAPI
            && (self.matches_all_origins || self.allowed_origins.contains(origin))
    }
}

/// The features that the storage access policy tests enable.
fn permissions_policy_features(populate: bool, respect_headers: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&POPULATE_PERMISSIONS_POLICY_ON_REQUEST, populate);
    features.set_enabled(
        &STORAGE_ACCESS_HEADERS_RESPECT_PERMISSIONS_POLICY,
        respect_headers,
    );
    features
}

// ---------------------------------------------------------------------------
// The tests that do not depend on the parameters.

#[test]
fn create_delete_cookie_on_exit_predicate_no_settings() {
    let settings = CookieSettings::new();
    assert!(settings.create_delete_cookie_on_exit_predicate().is_none());
}

#[test]
fn create_delete_cookie_on_exit_predicate_no_session_only() {
    let mut settings = CookieSettings::new();
    settings.set_content_settings(
        ContentSettingsType::COOKIES,
        &vec![create_setting("*", "*", ContentSetting::Allow)],
    );
    assert!(settings.create_delete_cookie_on_exit_predicate().is_none());
}

#[test]
fn create_delete_cookie_on_exit_predicate_session_only() {
    let mut settings = CookieSettings::new();
    settings.set_content_settings(
        ContentSettingsType::COOKIES,
        &vec![create_setting("*", "*", ContentSetting::SessionOnly)],
    );
    let predicate = settings
        .create_delete_cookie_on_exit_predicate()
        .expect("the predicate is made for a session-only origin");
    assert!(predicate("foo.com", CookieSourceScheme::NonSecure));
}

#[test]
fn create_delete_cookie_on_exit_predicate_exception_only() {
    let mut settings = CookieSettings::new();
    settings.set_content_settings(
        ContentSettingsType::COOKIES,
        &vec![create_setting(
            "https://foo.com",
            "*",
            ContentSetting::SessionOnly,
        )],
    );
    let predicate = settings
        .create_delete_cookie_on_exit_predicate()
        .expect("the predicate is made for a session-only origin");
    assert!(predicate("foo.com", CookieSourceScheme::Secure));
    assert!(!predicate("other.com", CookieSourceScheme::Secure));
}

#[test]
fn create_delete_cookie_on_exit_predicate_allow() {
    let mut settings = CookieSettings::new();
    settings.set_content_settings(
        ContentSettingsType::COOKIES,
        &vec![
            create_setting(K_URL, "*", ContentSetting::Allow),
            create_setting("*", "*", ContentSetting::SessionOnly),
        ],
    );
    let predicate = settings
        .create_delete_cookie_on_exit_predicate()
        .expect("the predicate is made for a session-only origin");
    assert!(!predicate("foo.com", CookieSourceScheme::NonSecure));
}

#[test]
fn create_delete_cookie_on_exit_predicate_owns_snapshot() {
    let mut settings = Box::new(CookieSettings::new());
    settings.set_content_settings(
        ContentSettingsType::COOKIES,
        &vec![create_setting(
            "https://foo.com",
            "*",
            ContentSetting::SessionOnly,
        )],
    );

    let predicate = settings
        .create_delete_cookie_on_exit_predicate()
        .expect("the predicate is made for a session-only origin");

    // Replace the live settings so "https://foo.com" is now ALLOW.
    settings.set_content_settings(
        ContentSettingsType::COOKIES,
        &vec![create_setting(
            "https://foo.com",
            "*",
            ContentSetting::Allow,
        )],
    );
    assert!(predicate("foo.com", CookieSourceScheme::Secure));

    // Destroy the original CookieSettings instance entirely. The predicate
    // must still evaluate the snapshot.
    drop(settings);
    assert!(predicate("foo.com", CookieSourceScheme::Secure));
    assert!(!predicate("other.com", CookieSourceScheme::Secure));
}

#[test]
fn legacy_cookie_access_default() {
    let settings = CookieSettings::new();
    assert_eq!(
        settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
        ContentSetting::Block
    );
    assert_eq!(
        CookieAccessSemantics::Nonlegacy,
        settings.get_cookie_access_semantics_for_domain(K_DOMAIN)
    );
}

#[test]
fn cookie_access_semantics_for_domain() {
    let mut settings = CookieSettings::new();
    settings.set_content_settings(
        ContentSettingsType::LEGACY_COOKIE_ACCESS,
        &vec![create_setting(K_DOMAIN, "*", ContentSetting::Allow)],
    );
    let cases = [
        // These two test cases are LEGACY because they match the setting.
        (CookieAccessSemantics::Legacy, K_DOMAIN),
        (CookieAccessSemantics::Legacy, K_DOT_DOMAIN),
        // These two test cases default into NONLEGACY. Subdomain does not
        // match the pattern.
        (CookieAccessSemantics::Nonlegacy, K_SUB_DOMAIN),
        (CookieAccessSemantics::Nonlegacy, K_OTHER_DOMAIN),
    ];
    for (status, cookie_domain) in cases {
        assert_eq!(
            status,
            settings.get_cookie_access_semantics_for_domain(cookie_domain)
        );
    }
}

#[test]
fn cookie_access_semantics_for_domain_with_wildcard() {
    let mut settings = CookieSettings::new();
    settings.set_content_settings(
        ContentSettingsType::LEGACY_COOKIE_ACCESS,
        &vec![create_setting(
            K_DOMAIN_WILDCARD_PATTERN,
            "*",
            ContentSetting::Allow,
        )],
    );
    let cases = [
        // These three test cases are LEGACY because they match the setting.
        (CookieAccessSemantics::Legacy, K_DOMAIN),
        (CookieAccessSemantics::Legacy, K_DOT_DOMAIN),
        // Subdomain also matches the pattern.
        (CookieAccessSemantics::Legacy, K_SUB_DOMAIN),
        // This test case defaults into NONLEGACY.
        (CookieAccessSemantics::Nonlegacy, K_OTHER_DOMAIN),
    ];
    for (status, cookie_domain) in cases {
        assert_eq!(
            status,
            settings.get_cookie_access_semantics_for_domain(cookie_domain)
        );
    }
}

#[test]
fn should_always_allow_cookies() {
    let mut settings = CookieSettings::new();
    settings.set_secure_origin_cookies_allowed_schemes(&[K_CHROME_SCHEME.to_string()]);
    settings.set_block_third_party_cookies(false);
    let no_overrides = Default::default();
    assert!(!settings.should_always_allow_cookies_for_testing(
        &gurl(K_URL),
        &gurl(K_CHROME_SCHEMED_URL),
        &no_overrides
    ));
    assert!(settings.should_always_allow_cookies_for_testing(
        &gurl(K_SECURE_SCHEMED_URL),
        &gurl(K_CHROME_SCHEMED_URL),
        &no_overrides
    ));

    settings.set_block_third_party_cookies(true);
    assert!(!settings.should_always_allow_cookies_for_testing(
        &gurl(K_URL),
        &gurl(K_CHROME_SCHEMED_URL),
        &no_overrides
    ));
    assert!(settings.should_always_allow_cookies_for_testing(
        &gurl(K_SECURE_SCHEMED_URL),
        &gurl(K_CHROME_SCHEMED_URL),
        &no_overrides
    ));
    let force_allow = [CookieSettingOverride::ForceAllowCookies]
        .into_iter()
        .collect();
    assert!(settings.should_always_allow_cookies_for_testing(
        &gurl(K_URL),
        &gurl(K_OTHER_URL),
        &force_allow
    ));
}

#[test]
fn get_cookie_setting_default() {
    let settings = new_settings();
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Allow
    );
}

#[test]
fn get_cookie_setting() {
    let mut settings = new_settings();
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting(K_URL, K_URL, ContentSetting::Block)],
    );
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn get_cookie_setting_multiple_providers() {
    let clock = TestClock::default();
    let mut settings = settings(&clock);
    let base = Time::default();
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![
            create_setting_with(
                &clock,
                K_URL,
                K_URL,
                ContentSetting::SessionOnly,
                base,
                ProviderType::kPolicyProvider,
                false,
            ),
            create_setting_with(
                &clock,
                "*",
                "*",
                ContentSetting::Block,
                base,
                ProviderType::kPolicyProvider,
                false,
            ),
            create_setting_with(
                &clock,
                K_OTHER_URL,
                K_OTHER_URL,
                ContentSetting::Allow,
                base,
                ProviderType::kPrefProvider,
                false,
            ),
            create_setting_with(
                &clock,
                "*",
                "*",
                ContentSetting::Allow,
                base,
                ProviderType::kDefaultProvider,
                false,
            ),
        ],
    );
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_URL),
            &Default::default(),
            None
        ),
        ContentSetting::SessionOnly
    );
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_OTHER_URL),
            &sfc_null(),
            &gurl(K_OTHER_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn get_cookie_setting_otr_providers() {
    let clock = TestClock::default();
    let mut settings = settings(&clock);
    let base = Time::default();
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![
            create_setting_with(
                &clock,
                K_URL,
                K_URL,
                ContentSetting::SessionOnly,
                base,
                ProviderType::kPrefProvider,
                true,
            ),
            create_setting_with(
                &clock,
                "*",
                "*",
                ContentSetting::Block,
                base,
                ProviderType::kPrefProvider,
                true,
            ),
            create_setting_with(
                &clock,
                K_OTHER_URL,
                K_OTHER_URL,
                ContentSetting::Allow,
                base,
                ProviderType::kPrefProvider,
                false,
            ),
            create_setting_with(
                &clock,
                "*",
                "*",
                ContentSetting::Allow,
                base,
                ProviderType::kDefaultProvider,
                false,
            ),
        ],
    );
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_URL),
            &Default::default(),
            None
        ),
        ContentSetting::SessionOnly
    );
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_OTHER_URL),
            &sfc_null(),
            &gurl(K_OTHER_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn get_cookie_setting_must_match_both_patterns() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        // This setting needs K_OTHER_URL as the secondary pattern.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Block)],
        );
        let overrides = p.overrides();
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(K_URL),
                &sfc_from_url(K_URL),
                &gurl(K_URL),
                &overrides,
                None
            ),
            ContentSetting::Allow,
            "{p:?}"
        );
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(K_OTHER_URL),
                &sfc_null(),
                &gurl(K_URL),
                &overrides,
                None
            ),
            if p.is_force_third_party_cookie_blocking_flag_enabled() {
                ContentSetting::Block
            } else {
                ContentSetting::Allow
            },
            "{p:?}"
        );

        // This is blocked because both patterns match.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(K_URL),
                &sfc_null(),
                &gurl(K_OTHER_URL),
                &overrides,
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
    }
}

#[test]
fn get_cookie_setting_gets_first_setting() {
    let mut settings = new_settings();
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![
            create_setting(K_URL, K_URL, ContentSetting::Block),
            create_setting("*", K_URL, ContentSetting::SessionOnly),
        ],
    );
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn get_cookie_setting_dont_block_third_party() {
    let mut settings = new_settings();
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting("*", "*", ContentSetting::Allow)],
    );
    settings.set_block_third_party_cookies(false);
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_OTHER_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Allow
    );
}

#[test]
fn get_cookie_setting_block_third_party() {
    let mut settings = new_settings();
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting("*", "*", ContentSetting::Allow)],
    );
    settings.set_block_third_party_cookies(true);
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_OTHER_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn is_cookie_accessible_cookie_setting_override_block_same_site_none_cookie() {
    let mut settings = new_settings();
    let cookie = make_canonical_same_site_none_cookie("name", K_URL, None);

    settings.set_block_third_party_cookies(false);

    // Third-party cookie is accessible with no source blocking it.
    assert!(check_third_party_accessibility(
        &settings,
        &cookie,
        &Default::default(),
        None,
        Some(WarningReason::ThirdPartyPhaseout),
    ));

    // Third-party cookies are blocked by overrides.
    assert!(!check_third_party_accessibility(
        &settings,
        &cookie,
        &overrides_of(&[CookieSettingOverride::ForceDisableThirdPartyCookies]),
        Some(ExclusionReason::UserPreferences),
        None,
    ));

    // Force-disable override takes precedence over force-enable override.
    assert!(!check_third_party_accessibility(
        &settings,
        &cookie,
        &overrides_of(&[
            CookieSettingOverride::ForceDisableThirdPartyCookies,
            CookieSettingOverride::ForceEnableThirdPartyCookies,
        ]),
        Some(ExclusionReason::UserPreferences),
        None,
    ));

    let overrides = overrides_of(&[CookieSettingOverride::ForceDisableThirdPartyCookies]);
    // No override can overrule a site-specific setting.
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting(K_URL, "*", ContentSetting::Block)],
    );
    assert!(!check_third_party_accessibility(
        &settings,
        &cookie,
        &overrides,
        Some(ExclusionReason::UserPreferences),
        None,
    ));

    // No override can overrule a global setting.
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting("*", "*", ContentSetting::Block)],
    );
    assert!(!check_third_party_accessibility(
        &settings,
        &cookie,
        &overrides,
        Some(ExclusionReason::UserPreferences),
        None,
    ));
}

#[test]
fn force_disable_partitioned_cookies() {
    let clock = TestClock::default();
    let mut settings = settings(&clock);
    let url = gurl(K_URL);
    let top_frame_origin = origin_of(K_OTHER_URL);
    let partitioned_cookie = make_canonical_cookie(
        "__Host-partitioned",
        K_URL,
        Some(partition_key(K_OTHER_URL)),
    );
    let unpartitioned_cookie =
        make_canonical_same_site_none_cookie("__Host-unpartitioned", K_URL, None);
    let overrides = overrides_of(&[CookieSettingOverride::ForceDisablePartitionedCookies]);

    // With 3PCs allowed, unpartitioned cookies are allowed while partitioned
    // cookies are blocked with `EXCLUDE_USER_PREFERENCES`.
    settings.set_block_third_party_cookies(false);
    let mut status = CookieInclusionStatus::default();
    assert!(settings.is_cookie_accessible(
        &unpartitioned_cookie,
        &url,
        &sfc_null(),
        Some(&top_frame_origin),
        &overrides,
        Some(&mut status),
    ));
    status.reset_for_testing();
    assert!(!settings.is_cookie_accessible(
        &partitioned_cookie,
        &url,
        &sfc_null(),
        Some(&top_frame_origin),
        &overrides,
        Some(&mut status),
    ));
    assert!(status.has_only_exclusion_reason(ExclusionReason::UserPreferences));
    assert_eq!(
        settings.is_privacy_mode_enabled(&url, &sfc_null(), Some(&top_frame_origin), &overrides),
        PrivacySetting::StateAllowed
    );

    // With 3PCs blocked, both unpartitioned and partitioned cookies are blocked,
    // and privacy mode is `kStateDisallowed`.
    settings.set_block_third_party_cookies(true);
    status.reset_for_testing();
    assert!(!settings.is_cookie_accessible(
        &unpartitioned_cookie,
        &url,
        &sfc_null(),
        Some(&top_frame_origin),
        &overrides,
        Some(&mut status),
    ));
    status.reset_for_testing();
    assert!(!settings.is_cookie_accessible(
        &partitioned_cookie,
        &url,
        &sfc_null(),
        Some(&top_frame_origin),
        &overrides,
        Some(&mut status),
    ));
    assert_eq!(
        settings.is_privacy_mode_enabled(&url, &sfc_null(), Some(&top_frame_origin), &overrides),
        PrivacySetting::StateDisallowed
    );

    // `kForceDisablePartitionedCookies` still blocks partitioned cookies even if
    // `kForceAllowCookies` is also set.
    let combined = overrides_of(&[
        CookieSettingOverride::ForceAllowCookies,
        CookieSettingOverride::ForceDisablePartitionedCookies,
    ]);
    status.reset_for_testing();
    assert!(settings.is_cookie_accessible(
        &unpartitioned_cookie,
        &url,
        &sfc_null(),
        Some(&top_frame_origin),
        &combined,
        Some(&mut status),
    ));
    status.reset_for_testing();
    assert!(!settings.is_cookie_accessible(
        &partitioned_cookie,
        &url,
        &sfc_null(),
        Some(&top_frame_origin),
        &combined,
        Some(&mut status),
    ));
}

#[test]
fn is_cookie_accessible_always_allow_cookie_not_affected() {
    let _scoped_registry = ScopedSchemeRegistryForTests::new();
    add_standard_scheme(K_CHROME_SCHEME, SchemeType::WithHost)
        .expect("the chrome scheme is added once");

    let mut settings = new_settings();
    settings.set_block_third_party_cookies(false);
    settings.set_secure_origin_cookies_allowed_schemes(&[K_CHROME_SCHEME.to_string()]);
    let mut status = CookieInclusionStatus::default();

    let cookie = make_canonical_same_site_none_cookie("name", K_SECURE_SCHEMED_URL, None);

    assert!(settings.is_cookie_accessible(
        &cookie,
        &gurl(K_SECURE_SCHEMED_URL),
        &sfc_null(),
        Some(&origin_of(K_CHROME_SCHEMED_URL)),
        &Default::default(),
        Some(&mut status),
    ));
    assert!(!status.has_warning_reason(WarningReason::ThirdPartyPhaseout));
}

#[test]
fn explicit_setting_noop_when_cookies_are_allowed() {
    // The C++ names are `url.GetHost()` and `top_level_url.GetHost()`.
    let top_level_host = "foo.com";
    let url_host = "other.com";

    let mut settings = new_settings();
    let mut status = CookieInclusionStatus::default();
    settings.set_block_third_party_cookies(false);

    // Explicit setting.
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting(
            url_host,
            top_level_host,
            ContentSetting::Allow,
        )],
    );

    let cookie = make_canonical_same_site_none_cookie("name", K_OTHER_URL, None);

    assert!(settings.is_cookie_accessible(
        &cookie,
        &gurl(K_OTHER_URL),
        &sfc_null(),
        Some(&origin_of(K_URL)),
        &Default::default(),
        Some(&mut status),
    ));

    // When cookies are explicitly allowed, no exemption or warning reason should
    // be attached.
    assert_eq!(status.exemption_reason(), ExemptionReason::None);
    assert!(status.warning_reasons().is_empty());
}

#[test]
fn get_cookie_setting_override_preserves_session_only_setting() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::SessionOnly)],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::STORAGE_ACCESS,
            vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
        );
        settings.set_block_third_party_cookies(true);
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(K_URL),
                &sfc_null(),
                &gurl(K_OTHER_URL),
                &p.overrides(),
                None
            ),
            p.setting_with_saa_override(ContentSetting::SessionOnly),
            "{p:?}"
        );
    }
}

#[test]
fn get_cookie_setting_dont_block_third_party_with_exception() {
    let mut settings = new_settings();
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
    );
    settings.set_block_third_party_cookies(true);
    assert_eq!(
        settings.get_cookie_setting(
            &gurl(K_URL),
            &sfc_null(),
            &gurl(K_OTHER_URL),
            &Default::default(),
            None
        ),
        ContentSetting::Allow
    );
}

// The Storage Access API should unblock storage access that would otherwise be
// blocked.
#[test]
fn get_cookie_setting_saa_unblocks() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let top_level_url = K_URL;
        let url = K_OTHER_URL;
        let third_url = K_DOMAIN_URL;

        let mut settings = p.settings(&clock);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        settings.set_block_third_party_cookies(true);

        set_content_settings(
            &mut settings,
            ContentSettingsType::STORAGE_ACCESS,
            vec![create_setting(
                "other.com",
                "foo.com",
                ContentSetting::Allow,
            )],
        );

        // When requesting our setting for the embedder/top-level combination our
        // grant is for access should be allowed. For any other domain pairs access
        // should still be blocked.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            p.setting_with_saa_override(ContentSetting::Allow),
            "{p:?}"
        );

        // Invalid pair the |top_level_url| granting access to |url| is now
        // being loaded under |url| as the top level url.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(top_level_url),
                &sfc_null(),
                &gurl(url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );

        // Invalid pairs where a |third_url| is used.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(third_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(third_url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );

        // If third-party cookies are blocked, SAA grant takes precedence over
        // possible override to allow 3PCs.
        settings.set_block_third_party_cookies(true);
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            p.setting_with_saa_override(ContentSetting::Allow),
            "{p:?}"
        );

        // If cookies are globally blocked, SAA grants and 3PC override
        // should both be ignored.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        settings.set_block_third_party_cookies(true);
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
    }
}

#[test]
fn get_cookie_setting_saa_unblocks_via_fed_cm() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let top_level_url = K_URL;
        let url = K_OTHER_URL;
        let third_url = K_DOMAIN_URL;

        let mut settings = p.settings(&clock);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        settings.set_block_third_party_cookies(true);

        let site_pattern = |url: &str| {
            String::from_utf8(site_of(url).serialize()).expect("a site serializes as UTF-8")
        };
        set_content_settings(
            &mut settings,
            ContentSettingsType::FEDERATED_IDENTITY_SHARING,
            vec![create_setting(
                &site_pattern(url),
                &site_pattern(top_level_url),
                ContentSetting::Allow,
            )],
        );

        // When requesting our setting for the embedder/top-level combination our
        // grant is for access should be allowed. For any other domain pairs access
        // should still be blocked.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            p.setting_with_saa_via_api(ContentSetting::Allow),
            "{p:?}"
        );

        // Grants are not bidirectional.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(top_level_url),
                &sfc_null(),
                &gurl(url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );

        // Unrelated contexts do not get access.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(third_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(third_url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );

        // If cookies are globally blocked, SAA grants and 3PC override
        // should both be ignored.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        settings.set_block_third_party_cookies(true);
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
    }
}

// Subdomains of the granted embedding url should not gain access if a valid
// grant exists.
#[test]
fn get_cookie_setting_saa_resource_wildcards() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let top_level_url = K_URL;
        let url = K_DOMAIN_URL;

        let mut settings = p.settings(&clock);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        settings.set_block_third_party_cookies(true);

        set_content_settings(
            &mut settings,
            ContentSettingsType::STORAGE_ACCESS,
            vec![create_setting(K_DOMAIN, "foo.com", ContentSetting::Allow)],
        );

        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            p.setting_with_saa_override(ContentSetting::Allow),
            "{p:?}"
        );

        assert_eq!(
            settings.get_cookie_setting(
                &gurl(K_SUB_DOMAIN_URL),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
    }
}

// Subdomains of the granted top level url should not grant access if a valid
// grant exists.
#[test]
fn get_cookie_setting_saa_top_level_wildcards() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let top_level_url = K_DOMAIN_URL;
        let url = K_URL;

        let mut settings = p.settings(&clock);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        settings.set_block_third_party_cookies(true);

        set_content_settings(
            &mut settings,
            ContentSettingsType::STORAGE_ACCESS,
            vec![create_setting("foo.com", K_DOMAIN, ContentSetting::Allow)],
        );

        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            p.setting_with_saa_override(ContentSetting::Allow),
            "{p:?}"
        );

        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(K_SUB_DOMAIN_URL),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
    }
}

// Any Storage Access API grant should not override an explicit setting to block
// cookie access.
#[test]
fn get_cookie_setting_saa_respects_settings() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let top_level_url = K_URL;
        let url = K_OTHER_URL;

        let mut settings = p.settings(&clock);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );

        set_content_settings(
            &mut settings,
            ContentSettingsType::STORAGE_ACCESS,
            vec![create_setting(
                "other.com",
                "foo.com",
                ContentSetting::Allow,
            )],
        );

        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
    }
}

// Once a grant expires access should no longer be given.
#[test]
fn get_cookie_setting_saa_expired_grant() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let top_level_url = K_URL;
        let url = K_OTHER_URL;

        let mut settings = p.settings(&clock);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        settings.set_block_third_party_cookies(true);

        let expiration_time = clock.now() + TimeDelta::from_secs(100);
        set_content_settings(
            &mut settings,
            ContentSettingsType::STORAGE_ACCESS,
            vec![create_setting_with(
                &clock,
                "other.com",
                "foo.com",
                ContentSetting::Allow,
                expiration_time,
                ProviderType::kNone,
                false,
            )],
        );

        // When requesting our setting for the embedder/top-level combination our
        // grant is for access should be allowed. For any other domain pairs access
        // should still be blocked.
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            p.setting_with_saa_override(ContentSetting::Allow),
            "{p:?}"
        );

        // If we fastforward past the expiration of our grant the result should be
        // CONTENT_SETTING_BLOCK now.
        clock.advance(TimeDelta::from_secs(101));
        assert_eq!(
            settings.get_cookie_setting(
                &gurl(url),
                &sfc_null(),
                &gurl(top_level_url),
                &p.overrides(),
                None
            ),
            ContentSetting::Block,
            "{p:?}"
        );
    }
}

#[test]
fn get_cookie_setting_secure_origin_cookies_allowed() {
    let mut settings = new_settings();
    settings.set_secure_origin_cookies_allowed_schemes(&["chrome".to_string()]);
    settings.set_block_third_party_cookies(true);

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("https://foo.com"),
            &sfc_null(),
            &gurl("chrome://foo"),
            &Default::default(),
            None
        ),
        ContentSetting::Allow
    );

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("chrome://foo"),
            &sfc_null(),
            &gurl("https://foo.com"),
            &Default::default(),
            None
        ),
        ContentSetting::Block
    );

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("http://foo.com"),
            &sfc_null(),
            &gurl("chrome://foo"),
            &Default::default(),
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn set_secure_origin_cookies_allowed_origins() {
    let _scoped_registry = ScopedSchemeRegistryForTests::new();
    add_standard_scheme(K_CHROME_SCHEME, SchemeType::WithHost)
        .expect("the chrome scheme is added once");

    let mut settings = new_settings();
    settings.set_secure_origin_cookies_allowed_origins(vec![(
        origin_of("chrome://foo"),
        vec![site_of("https://foo.com"), site_of("https://bar.com")],
    )]);
    settings.set_block_third_party_cookies(true);

    let no_overrides: CookieSettingOverrides = Default::default();

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("https://foo.com"),
            &sfc_null(),
            &gurl("chrome://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Allow
    );
    assert!(settings.should_ignore_same_site_restrictions(
        &gurl("https://foo.com"),
        &sfc_null(),
        &origin_of("chrome://foo"),
    ));

    // Not applicable for http://
    assert_eq!(
        settings.get_cookie_setting(
            &gurl("http://foo.com"),
            &sfc_null(),
            &gurl("chrome://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Block
    );
    assert!(!settings.should_ignore_same_site_restrictions(
        &gurl("http://foo.com"),
        &sfc_null(),
        &origin_of("chrome://foo"),
    ));

    // It is schemeful-site level.
    assert_eq!(
        settings.get_cookie_setting(
            &gurl("https://www.foo.com"),
            &sfc_null(),
            &gurl("chrome://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Allow
    );
    assert!(settings.should_ignore_same_site_restrictions(
        &gurl("https://www.foo.com"),
        &sfc_null(),
        &origin_of("chrome://foo"),
    ));

    // Wrong first-party.
    assert_eq!(
        settings.get_cookie_setting(
            &gurl("https://foo.com"),
            &sfc_null(),
            &gurl("chrome://bar"),
            &no_overrides,
            None
        ),
        ContentSetting::Block
    );
    assert!(!settings.should_ignore_same_site_restrictions(
        &gurl("https://foo.com"),
        &sfc_null(),
        &origin_of("chrome://bar"),
    ));

    // bar.com is OK
    assert_eq!(
        settings.get_cookie_setting(
            &gurl("https://bar.com"),
            &sfc_null(),
            &gurl("chrome://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Allow
    );
    assert!(settings.should_ignore_same_site_restrictions(
        &gurl("https://bar.com"),
        &sfc_null(),
        &origin_of("chrome://foo"),
    ));

    // baz.com is not
    assert_eq!(
        settings.get_cookie_setting(
            &gurl("https://baz.com"),
            &sfc_null(),
            &gurl("chrome://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Block
    );
    assert!(!settings.should_ignore_same_site_restrictions(
        &gurl("https://baz.com"),
        &sfc_null(),
        &origin_of("chrome://foo"),
    ));
}

#[test]
fn get_cookie_setting_with_third_party_cookies_allowed_scheme() {
    let mut settings = new_settings();
    settings.set_third_party_cookies_allowed_schemes(&["chrome-extension".to_string()]);
    settings.set_block_third_party_cookies(true);

    let no_overrides: CookieSettingOverrides = Default::default();
    assert_eq!(
        settings.get_cookie_setting(
            &gurl("http://foo.com"),
            &sfc_null(),
            &gurl("chrome-extension://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Allow
    );

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("http://foo.com"),
            &sfc_null(),
            &gurl("other-scheme://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Block
    );

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("chrome-extension://foo"),
            &sfc_null(),
            &gurl("http://foo.com"),
            &no_overrides,
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn get_cookie_setting_matching_scheme_cookies_allowed() {
    let mut settings = new_settings();
    settings.set_matching_scheme_cookies_allowed_schemes(&["chrome-extension".to_string()]);
    settings.set_block_third_party_cookies(true);

    let no_overrides: CookieSettingOverrides = Default::default();
    assert_eq!(
        settings.get_cookie_setting(
            &gurl("chrome-extension://bar"),
            &sfc_null(),
            &gurl("chrome-extension://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Allow
    );

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("http://foo.com"),
            &sfc_null(),
            &gurl("chrome-extension://foo"),
            &no_overrides,
            None
        ),
        ContentSetting::Block
    );

    assert_eq!(
        settings.get_cookie_setting(
            &gurl("chrome-extension://foo"),
            &sfc_null(),
            &gurl("http://foo.com"),
            &no_overrides,
            None
        ),
        ContentSetting::Block
    );
}

#[test]
fn is_privacy_mode_enabled() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        settings.set_block_third_party_cookies(true);
        let overrides = p.overrides();

        // Third-party requests should only have accessed to partitioned state.
        let third_party_partitioned_or_all_allowed = PrivacySetting::PartitionedStateAllowedOnly;
        assert_eq!(
            third_party_partitioned_or_all_allowed,
            settings.is_privacy_mode_enabled(
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides
            ),
            "{p:?}"
        );

        // Same for requests with a null site_for_cookies, even if the
        // top_frame_origin matches.
        let first_party_partitioned_or_all_allowed = if p.is_storage_access_grant_eligible_via_api()
            || p.is_storage_access_grant_eligible_via_header()
        {
            PrivacySetting::StateAllowed
        } else {
            PrivacySetting::PartitionedStateAllowedOnly
        };
        assert_eq!(
            first_party_partitioned_or_all_allowed,
            settings.is_privacy_mode_enabled(
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_URL)),
                &overrides
            ),
            "{p:?}"
        );

        // The first party is able to send any type of state.
        assert_eq!(
            PrivacySetting::StateAllowed,
            settings.is_privacy_mode_enabled(
                &gurl(K_URL),
                &sfc_from_url(K_URL),
                Some(&origin_of(K_URL)),
                &overrides
            ),
            "{p:?}"
        );

        // Setting a site-specific rule for the top-level frame origin when it is
        // embedded on an unrelated site should not affect if partitioned state is
        // allowed.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting(
                K_OTHER_URL,
                K_UNRELATED_URL,
                ContentSetting::Block,
            )],
        );
        assert_eq!(
            third_party_partitioned_or_all_allowed,
            settings.is_privacy_mode_enabled(
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides
            ),
            "{p:?}"
        );

        // No state is allowed if there's a site-specific rule that blocks access,
        // regardless of the kind of request.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting(K_URL, "*", ContentSetting::Block)],
        );
        // Third-party requests:
        assert_eq!(
            PrivacySetting::StateDisallowed,
            settings.is_privacy_mode_enabled(
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides
            ),
            "{p:?}"
        );

        // Requests with a null site_for_cookies, but matching top_frame_origin.
        assert_eq!(
            PrivacySetting::StateDisallowed,
            settings.is_privacy_mode_enabled(
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_URL)),
                &overrides
            ),
            "{p:?}"
        );
        // First-party requests.
        assert_eq!(
            PrivacySetting::StateDisallowed,
            settings.is_privacy_mode_enabled(
                &gurl(K_URL),
                &sfc_from_url(K_URL),
                Some(&origin_of(K_URL)),
                &overrides
            ),
            "{p:?}"
        );
    }
}

#[test]
fn is_cookie_accessible_same_site_none_cookie() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        settings.set_block_third_party_cookies(true);
        let overrides = p.overrides();
        let grant = p.is_storage_access_grant_eligible_via_api()
            || p.is_storage_access_grant_eligible_via_header();
        let cookie = make_canonical_same_site_none_cookie(K_COOKIE_NAME, K_URL, None);
        let phaseout_exclusion = if p.is_tpcd_enabled() {
            ExclusionReason::ThirdPartyPhaseout
        } else {
            ExclusionReason::UserPreferences
        };

        // Third-party cookies are blocked, so the cookie should not be accessible by
        // default in a third-party context.
        let mut status = CookieInclusionStatus::default();
        assert!(
            !settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        assert!(
            !status.has_warning_reason(WarningReason::ThirdPartyPhaseout),
            "{p:?}"
        );
        assert!(status.has_exclusion_reason(phaseout_exclusion), "{p:?}");

        // Note that the SiteForCookies matches nothing, so this is a third-party
        // context even though the `url` matches the `top_frame_origin`.
        status.reset_for_testing();
        assert_eq!(
            settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_URL)),
                &overrides,
                Some(&mut status),
            ),
            grant,
            "{p:?}"
        );
        assert_eq!(
            status.has_exclusion_reason(phaseout_exclusion),
            !grant,
            "{p:?}"
        );
        assert_eq!(
            status.exemption_reason() == ExemptionReason::StorageAccess,
            grant,
            "{p:?}"
        );

        // No override can overrule a site-specific setting.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting(K_URL, "*", ContentSetting::Block)],
        );
        status.reset_for_testing();
        assert!(
            !settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        // Cookies blocked by a site-specific setting should still use
        // `EXCLUDE_USER_PREFERENCES` reason.
        assert!(
            status.has_exclusion_reason(ExclusionReason::UserPreferences),
            "{p:?}"
        );

        // No override can overrule a global setting.
        status.reset_for_testing();
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        assert!(
            !settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        assert!(
            status.has_only_exclusion_reason(ExclusionReason::UserPreferences),
            "{p:?}"
        );
    }
}

#[test]
fn is_cookie_accessible_same_site_lax_cookie() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        settings.set_block_third_party_cookies(true);
        let overrides = p.overrides();
        let grant = p.is_storage_access_grant_eligible_via_api()
            || p.is_storage_access_grant_eligible_via_header();
        let cookie = make_canonical_cookie(K_COOKIE_NAME, K_URL, None);

        let mut status = CookieInclusionStatus::default();
        assert!(
            !settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );

        if p.is_tpcd_enabled() {
            // This cookie is blocked due to SameSite=Lax, thus the following reasons
            // are irrelevant.
            assert!(
                !status.has_warning_reason(WarningReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert!(
                !status.has_exclusion_reason(ExclusionReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert!(
                !status.has_exclusion_reason(ExclusionReason::UserPreferences),
                "{p:?}"
            );
        } else {
            assert!(
                status.has_exclusion_reason(ExclusionReason::UserPreferences),
                "{p:?}"
            );
        }
        // Note that the SiteForCookies matches nothing, so this is a third-party
        // context even though the `url` matches the `top_frame_origin`.
        status.reset_for_testing();
        assert_eq!(
            settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_URL)),
                &overrides,
                Some(&mut status),
            ),
            grant,
            "{p:?}"
        );
        // This cookie is not SameSite=None cookie, thus exemption reason is
        // irrelevant.
        assert_eq!(status.exemption_reason(), ExemptionReason::None, "{p:?}");

        // No override can overrule a site-specific setting.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting(K_URL, "*", ContentSetting::Block)],
        );
        status.reset_for_testing();
        assert!(
            !settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        // Cookies blocked by a site-specific setting should still use
        // `EXCLUDE_USER_PREFERENCES` reason.
        assert!(
            status.has_exclusion_reason(ExclusionReason::UserPreferences),
            "{p:?}"
        );

        // No override can overrule a global setting.
        status.reset_for_testing();
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        assert!(
            !settings.is_cookie_accessible(
                &cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin_of(K_OTHER_URL)),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        assert!(
            status.has_exclusion_reason(ExclusionReason::UserPreferences),
            "{p:?}"
        );
    }
}

#[test]
fn is_cookie_accessible_partitioned_cookies() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        let overrides = p.overrides();
        let mut status = CookieInclusionStatus::default();
        settings.set_block_third_party_cookies(true);

        let partitioned_cookie = make_canonical_cookie(
            "__Host-partitioned",
            K_URL,
            Some(partition_key(K_OTHER_URL)),
        );
        let top = origin_of(K_OTHER_URL);

        assert!(
            settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );

        // If third-party cookie blocking is disabled, the partitioned cookie should
        // still be available
        settings.set_block_third_party_cookies(false);
        assert!(
            settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );

        // If there is a site-specific content setting blocking cookies, then
        // partitioned cookies should not be available.
        settings.set_block_third_party_cookies(false);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting(K_URL, "*", ContentSetting::Block)],
        );
        assert!(
            !settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );

        // If third-party cookie blocking is enabled and there is a site-specific
        // content setting blocking the top-frame origin's cookies, then the
        // partitioned cookie should be blocked as well.
        settings.set_block_third_party_cookies(true);
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting("*", K_OTHER_URL, ContentSetting::Block)],
        );
        assert!(
            !settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );

        // If third-party cookie blocking is enabled and there is a site-specific
        // setting for the top-frame origin that only applies on an unrelated site,
        // then the partitioned cookie should still be allowed.
        set_content_settings(
            &mut settings,
            ContentSettingsType::COOKIES,
            vec![create_setting(
                K_UNRELATED_URL,
                K_OTHER_URL,
                ContentSetting::Block,
            )],
        );
        assert!(
            settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );

        // If third-party cookie blocking is enabled and there is a matching Storage
        // Access setting whose value is BLOCK, then the partitioned cookie should
        // still be allowed.
        settings.set_block_third_party_cookies(true);
        set_content_settings(
            &mut settings,
            ContentSettingsType::STORAGE_ACCESS,
            vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Block)],
        );
        assert!(
            settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );

        // Partitioned cookies are not affected by 3pc phaseout, so the
        // *_THIRD_PARTY_PHASEOUT warning/exclusion reason is irrelevant.
        assert!(
            !status.has_warning_reason(WarningReason::ThirdPartyPhaseout),
            "{p:?}"
        );
        assert!(
            !status.has_exclusion_reason(ExclusionReason::ThirdPartyPhaseout),
            "{p:?}"
        );
    }
}

#[test]
fn is_cookie_accessible_none_exemption_reason() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        let overrides = p.overrides();
        let mut status = CookieInclusionStatus::default();
        settings.set_block_third_party_cookies(true);

        let partitioned_cookie = make_canonical_same_site_none_cookie(
            "__Host-partitioned",
            K_URL,
            Some(partition_key(K_OTHER_URL)),
        );
        let samesitelax_cookie = make_canonical_cookie("samesite_lax", K_URL, None);
        let top = origin_of(K_OTHER_URL);

        // Precautionary - partitioned cookies should be allowed with no exemption
        // reason.
        assert!(
            settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        assert_eq!(status.exemption_reason(), ExemptionReason::None, "{p:?}");

        // Sets exemptions
        if p.is_storage_access_grant_eligible_via_api()
            || p.is_storage_access_grant_eligible_via_header()
        {
            // Sets the storage access granted by Storage Access API.
            set_content_settings(
                &mut settings,
                ContentSettingsType::STORAGE_ACCESS,
                vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
            );
        } else {
            // Sets a site-specific setting
            set_content_settings(
                &mut settings,
                ContentSettingsType::COOKIES,
                vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
            );
        }
        // Partitioned cookies should be allowed with no exemption reason even with
        // the exemptions.
        status.reset_for_testing();
        assert!(
            settings.is_cookie_accessible(
                &partitioned_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        assert_eq!(status.exemption_reason(), ExemptionReason::None, "{p:?}");

        // non-SameSite=None cookies should have no exemption reason.
        status.reset_for_testing();
        assert!(
            settings.is_cookie_accessible(
                &samesitelax_cookie,
                &gurl(K_URL),
                &sfc_null(),
                Some(&top),
                &overrides,
                Some(&mut status),
            ),
            "{p:?}"
        );
        assert_eq!(status.exemption_reason(), ExemptionReason::None, "{p:?}");
    }
}

#[test]
fn annotate_and_move_user_blocked_cookies_cross_site_embed() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        settings.set_block_third_party_cookies(true);
        let overrides = p.overrides();

        let mut maybe_included_cookies: CookieAccessResultList = vec![
            with_default_result(make_canonical_same_site_none_cookie(
                "third_party",
                K_URL,
                None,
            )),
            with_default_result(make_canonical_cookie("cookie", K_URL, None)),
        ];
        let mut excluded_cookies: CookieAccessResultList = vec![
            // The ExclusionReason below is irrelevant, as long as there is one.
            with_status(
                make_canonical_same_site_none_cookie("excluded_other", K_URL, None),
                status_with_exclusions(&[ExclusionReason::SecureOnly]),
            ),
            with_status(
                make_canonical_cookie("excluded_samesitelax", K_URL, None),
                status_with_exclusions(&[ExclusionReason::SecureOnly]),
            ),
        ];
        let origin = origin_of(K_OTHER_URL);

        // Note that `url` does not match the `top_frame_origin`.
        assert_eq!(
            settings.annotate_and_move_user_blocked_cookies(
                &gurl(K_URL),
                &sfc_null(),
                Some(&origin),
                &overrides,
                &mut maybe_included_cookies,
                &mut excluded_cookies,
            ),
            p.is_tpcd_enabled(),
            "{p:?}"
        );

        if p.is_tpcd_enabled() {
            assert_names(&maybe_included_cookies, &["cookie"]);
            // This cookie really ought to be excluded based on SameSite rules, but since
            // those are not enforced by CookieSettings, and CookieSettings doesn't add
            // 3PCD-related exclusion reasons to non-SameSite=None cookies, we don't
            // expect an exclusion reason for this cookie.
            let cookie = status_of(&maybe_included_cookies, "cookie");
            assert!(cookie.is_include(), "{p:?}");
            assert!(
                !cookie.has_warning_reason(WarningReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert_eq!(cookie.exemption_reason(), ExemptionReason::None, "{p:?}");

            assert_names(
                &excluded_cookies,
                &["excluded_other", "third_party", "excluded_samesitelax"],
            );
            assert!(
                status_of(&excluded_cookies, "excluded_other")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::SecureOnly
                    ])),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "third_party")
                    .has_exclusion_reason(ExclusionReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "excluded_samesitelax")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::SecureOnly
                    ])),
                "{p:?}"
            );
        } else {
            // The 3pcs are blocked by user.
            assert!(maybe_included_cookies.is_empty(), "{p:?}");
            assert_names(
                &excluded_cookies,
                &[
                    "cookie",
                    "excluded_other",
                    "excluded_samesitelax",
                    "third_party",
                ],
            );
            assert!(
                status_of(&excluded_cookies, "cookie").has_exactly_exclusion_reasons_for_testing(
                    exclusion_set(&[ExclusionReason::UserPreferences])
                ),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "excluded_other")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::SecureOnly,
                        ExclusionReason::UserPreferences,
                    ])),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "excluded_samesitelax")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::SecureOnly,
                        ExclusionReason::UserPreferences,
                    ])),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "third_party")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::UserPreferences
                    ])),
                "{p:?}"
            );
        }
    }
}

#[test]
fn annotate_and_move_user_blocked_cookies_cross_site_embed_3pc_allowed() {
    let mut settings = new_settings();
    settings.set_block_third_party_cookies(false);

    let mut maybe_included_cookies: CookieAccessResultList = vec![
        with_default_result(make_canonical_cookie("lax_by_default", K_URL, None)),
        with_default_result(make_canonical_same_site_none_cookie(
            "third_party",
            K_URL,
            None,
        )),
    ];
    let mut excluded_cookies: CookieAccessResultList = vec![];
    let origin = origin_of(K_OTHER_URL);

    // Note that `url` does not match the `top_frame_origin`.
    assert!(settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_URL),
        &sfc_null(),
        Some(&origin),
        &Default::default(),
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));

    // Verify that the allowed cookie has the expected warning reason.
    assert_names(&maybe_included_cookies, &["lax_by_default", "third_party"]);
    let lax = status_of(&maybe_included_cookies, "lax_by_default");
    assert!(lax.is_include());
    assert!(!lax.has_warning_reason(WarningReason::ThirdPartyPhaseout));
    let third_party = status_of(&maybe_included_cookies, "third_party");
    assert!(third_party.is_include());
    assert!(third_party.has_exactly_warning_reasons_for_testing(
        [WarningReason::ThirdPartyPhaseout].into_iter().collect()
    ));
}

#[test]
fn annotate_and_move_user_blocked_cookies_cross_site_embed_cookie_setting_override_block_3pc() {
    let mut settings = new_settings();
    settings.set_block_third_party_cookies(false);

    let origin = origin_of(K_OTHER_URL);

    let overrides = overrides_of(&[CookieSettingOverride::ForceDisableThirdPartyCookies]);
    let mut maybe_included_cookies: CookieAccessResultList = vec![with_default_result(
        make_canonical_same_site_none_cookie("third_party", K_URL, None),
    )];
    let mut excluded_cookies: CookieAccessResultList = vec![];

    assert!(!settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_URL),
        &sfc_null(),
        Some(&origin),
        &overrides,
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));

    assert_names(&excluded_cookies, &["third_party"]);
    assert!(
        status_of(&excluded_cookies, "third_party").has_exactly_exclusion_reasons_for_testing(
            exclusion_set(&[ExclusionReason::UserPreferences])
        )
    );
}

#[test]
fn annotate_and_move_user_blocked_cookies_same_site_embed_3pc_allowed() {
    let mut settings = new_settings();
    settings.set_block_third_party_cookies(false);

    let mut maybe_included_cookies: CookieAccessResultList = vec![with_default_result(
        make_canonical_same_site_none_cookie("cookie", K_DOMAIN_URL, None),
    )];
    let mut excluded_cookies: CookieAccessResultList = vec![];
    let origin = origin_of(K_DOMAIN_URL);

    // This is a first-party context.
    assert!(settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_SUB_DOMAIN_URL),
        &sfc_from_origin(&origin),
        Some(&origin),
        &Default::default(),
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));

    // Verify that the allowed cookie does not have the 3PC warning reason.
    assert_names(&maybe_included_cookies, &["cookie"]);
    let cookie = status_of(&maybe_included_cookies, "cookie");
    assert!(cookie.is_include());
    assert!(!cookie.has_warning_reason(WarningReason::ThirdPartyPhaseout));
    assert_eq!(cookie.exemption_reason(), ExemptionReason::None);

    // This is a third-party context, even though the request URL and the
    // top-frame URL are same-site with each other.
    maybe_included_cookies[0].access_result.status = CookieInclusionStatus::default();
    assert!(settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_SUB_DOMAIN_URL),
        &sfc_null(),
        Some(&origin),
        &Default::default(),
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));

    // Verify that the allowed cookie has the 3PC warning reason.
    assert_names(&maybe_included_cookies, &["cookie"]);
    assert!(status_of(&maybe_included_cookies, "cookie")
        .has_warning_reason(WarningReason::ThirdPartyPhaseout));
}

#[test]
fn annotate_and_move_user_blocked_cookies_same_site_embed_first_party_context() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        settings.set_block_third_party_cookies(true);

        let mut maybe_included_cookies: CookieAccessResultList = vec![
            with_default_result(make_canonical_same_site_none_cookie(
                "third_party",
                K_URL,
                None,
            )),
            with_default_result(make_canonical_cookie("cookie", K_URL, None)),
        ];
        let mut excluded_cookies: CookieAccessResultList = vec![
            // The ExclusionReason below is irrelevant, as long as there is one.
            with_status(
                make_canonical_same_site_none_cookie("excluded_other", K_URL, None),
                status_with_exclusions(&[ExclusionReason::SecureOnly]),
            ),
            with_status(
                make_canonical_cookie("excluded_samesitelax", K_URL, None),
                status_with_exclusions(&[ExclusionReason::SecureOnly]),
            ),
        ];
        let origin = origin_of(K_URL);

        // Note that `url` does not match the `top_frame_origin`.
        assert!(
            settings.annotate_and_move_user_blocked_cookies(
                &gurl(K_URL),
                &sfc_from_url(K_URL),
                Some(&origin),
                &p.overrides(),
                &mut maybe_included_cookies,
                &mut excluded_cookies,
            ),
            "{p:?}"
        );

        assert_names(&maybe_included_cookies, &["cookie", "third_party"]);
        for name in ["cookie", "third_party"] {
            // This cookie really ought to be excluded based on SameSite rules, but those
            // are not enforced by CookieSettings.
            let status = status_of(&maybe_included_cookies, name);
            assert!(status.is_include(), "{p:?}");
            assert!(
                !status.has_warning_reason(WarningReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert_eq!(status.exemption_reason(), ExemptionReason::None, "{p:?}");
        }

        assert_names(
            &excluded_cookies,
            &["excluded_other", "excluded_samesitelax"],
        );
        assert!(
            status_of(&excluded_cookies, "excluded_other")
                .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                    ExclusionReason::SecureOnly
                ])),
            "{p:?}"
        );
        assert!(
            status_of(&excluded_cookies, "excluded_samesitelax")
                .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                    ExclusionReason::SecureOnly
                ])),
            "{p:?}"
        );
    }
}

#[test]
fn annotate_and_move_user_blocked_cookies_same_site_embed_third_party_context() {
    for p in TestP::all() {
        let clock = TestClock::default();
        let mut settings = p.settings(&clock);
        settings.set_block_third_party_cookies(true);

        let mut maybe_included_cookies: CookieAccessResultList = vec![
            with_default_result(make_canonical_same_site_none_cookie(
                "cookie",
                K_DOMAIN_URL,
                None,
            )),
            with_default_result(make_canonical_cookie("samesite_lax", K_DOMAIN_URL, None)),
        ];
        let mut excluded_cookies: CookieAccessResultList = vec![
            // The ExclusionReason below is irrelevant, as long as there is one.
            with_status(
                make_canonical_same_site_none_cookie("excluded_other", K_DOMAIN_URL, None),
                status_with_exclusions(&[ExclusionReason::SecureOnly]),
            ),
        ];
        let origin = origin_of(K_DOMAIN_URL);

        let expected_any_allowed = p.is_storage_access_grant_eligible_via_api()
            || p.is_storage_access_grant_eligible_via_header()
            || p.is_tpcd_enabled();

        // Note that the site of `url` matches the site of `top_frame_origin`. This is
        // a third-party context for the purposes of third-party-cookie-blocking, even
        // though the request URL and the top-frame URL are same-site with each other.
        assert_eq!(
            settings.annotate_and_move_user_blocked_cookies(
                &gurl(K_SUB_DOMAIN_URL),
                &sfc_null(),
                Some(&origin),
                &p.overrides(),
                &mut maybe_included_cookies,
                &mut excluded_cookies,
            ),
            expected_any_allowed,
            "{p:?}"
        );

        if p.is_storage_access_grant_eligible_via_api()
            || p.is_storage_access_grant_eligible_via_header()
        {
            assert_names(&maybe_included_cookies, &["cookie", "samesite_lax"]);
            let cookie = status_of(&maybe_included_cookies, "cookie");
            assert!(cookie.is_include(), "{p:?}");
            assert!(
                !cookie.has_warning_reason(WarningReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert_eq!(
                cookie.exemption_reason(),
                ExemptionReason::StorageAccess,
                "{p:?}"
            );
            let lax = status_of(&maybe_included_cookies, "samesite_lax");
            assert!(lax.is_include(), "{p:?}");
            assert!(
                !lax.has_warning_reason(WarningReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert_eq!(lax.exemption_reason(), ExemptionReason::None, "{p:?}");
            assert_names(&excluded_cookies, &["excluded_other"]);
            assert!(
                status_of(&excluded_cookies, "excluded_other")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::SecureOnly
                    ])),
                "{p:?}"
            );
        } else if p.is_tpcd_enabled() {
            assert_names(&maybe_included_cookies, &["samesite_lax"]);
            let lax = status_of(&maybe_included_cookies, "samesite_lax");
            assert!(lax.is_include(), "{p:?}");
            assert!(
                !lax.has_warning_reason(WarningReason::ThirdPartyPhaseout),
                "{p:?}"
            );
            assert_eq!(lax.exemption_reason(), ExemptionReason::None, "{p:?}");
            assert_names(&excluded_cookies, &["cookie", "excluded_other"]);
            assert!(
                status_of(&excluded_cookies, "cookie").has_exactly_exclusion_reasons_for_testing(
                    exclusion_set(&[ExclusionReason::ThirdPartyPhaseout])
                ),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "excluded_other")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::SecureOnly
                    ])),
                "{p:?}"
            );
        } else {
            // 3pc is blocked by user.
            assert!(maybe_included_cookies.is_empty(), "{p:?}");
            assert_names(
                &excluded_cookies,
                &["cookie", "samesite_lax", "excluded_other"],
            );
            assert!(
                status_of(&excluded_cookies, "cookie").has_exactly_exclusion_reasons_for_testing(
                    exclusion_set(&[ExclusionReason::UserPreferences])
                ),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "samesite_lax")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::UserPreferences
                    ])),
                "{p:?}"
            );
            assert!(
                status_of(&excluded_cookies, "excluded_other")
                    .has_exactly_exclusion_reasons_for_testing(exclusion_set(&[
                        ExclusionReason::SecureOnly,
                        ExclusionReason::UserPreferences,
                    ])),
                "{p:?}"
            );
        }
    }
}

/// `MakePartitionedCookie()`.
fn make_partitioned_cookie() -> CookieAccessResultList {
    vec![with_default_result(make_canonical_cookie(
        "__Host-partitioned",
        K_URL,
        Some(partition_key(K_OTHER_URL)),
    ))]
}

#[test]
fn annotate_and_move_user_blocked_cookies_partitioned_cookies() {
    let mut settings = new_settings();

    let mut maybe_included_cookies = make_partitioned_cookie();
    let mut excluded_cookies: CookieAccessResultList = vec![];

    let top_level_origin = origin_of(K_OTHER_URL);

    // If 3PC blocking is enabled and there are no site-specific content settings
    // then partitioned cookies should be allowed.
    settings.set_block_third_party_cookies(true);
    assert!(settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_URL),
        &sfc_null(),
        Some(&top_level_origin),
        &Default::default(),
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));
    assert_names(&maybe_included_cookies, &["__Host-partitioned"]);
    assert!(status_of(&maybe_included_cookies, "__Host-partitioned").is_include());
    assert!(excluded_cookies.is_empty());

    // If there is a site-specific content setting blocking cookies, then
    // partitioned cookies should not be allowed.
    maybe_included_cookies = make_partitioned_cookie();
    excluded_cookies = vec![];
    settings.set_block_third_party_cookies(false);
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting(K_URL, "*", ContentSetting::Block)],
    );
    assert!(!settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_URL),
        &sfc_null(),
        Some(&top_level_origin),
        &Default::default(),
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));
    assert!(maybe_included_cookies.is_empty());
    assert_names(&excluded_cookies, &["__Host-partitioned"]);
    assert!(status_of(&excluded_cookies, "__Host-partitioned")
        .has_exclusion_reason(ExclusionReason::UserPreferences));

    // If there is a site-specific content setting blocking cookies on the
    // current origin, then partitioned cookies should not be allowed.
    maybe_included_cookies = make_partitioned_cookie();
    excluded_cookies = vec![];
    settings.set_block_third_party_cookies(true);
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting(K_URL, "*", ContentSetting::Block)],
    );
    assert!(!settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_URL),
        &sfc_null(),
        Some(&top_level_origin),
        &Default::default(),
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));
    assert!(maybe_included_cookies.is_empty());
    assert_names(&excluded_cookies, &["__Host-partitioned"]);
    assert!(status_of(&excluded_cookies, "__Host-partitioned")
        .has_exclusion_reason(ExclusionReason::UserPreferences));

    // If there is a site-specific content setting blocking cookies on the
    // current top-level origin but only when it is embedded on an unrelated site,
    // then partitioned cookies should still be allowed.
    maybe_included_cookies = make_partitioned_cookie();
    excluded_cookies = vec![];
    settings.set_block_third_party_cookies(true);
    set_content_settings(
        &mut settings,
        ContentSettingsType::COOKIES,
        vec![create_setting(
            K_OTHER_URL,
            K_UNRELATED_URL,
            ContentSetting::Block,
        )],
    );
    assert!(settings.annotate_and_move_user_blocked_cookies(
        &gurl(K_URL),
        &sfc_null(),
        Some(&top_level_origin),
        &Default::default(),
        &mut maybe_included_cookies,
        &mut excluded_cookies,
    ));
    assert_names(&maybe_included_cookies, &["__Host-partitioned"]);
    assert!(status_of(&maybe_included_cookies, "__Host-partitioned").is_include());
    assert!(excluded_cookies.is_empty());
}

/// A `PermissionsPolicy` that allows `storage-access` for `origin`.
fn allowing_policy(origin: &Origin) -> TestPermissionsPolicy {
    TestPermissionsPolicy {
        allowed_origins: vec![origin.clone()],
        matches_all_origins: false,
    }
}

/// A `PermissionsPolicy` that allows `storage-access` for no origin.
fn blocking_policy() -> TestPermissionsPolicy {
    TestPermissionsPolicy {
        allowed_origins: vec![],
        matches_all_origins: false,
    }
}

#[test]
fn get_storage_access_status() {
    let clock = TestClock::default();
    let features = permissions_policy_features(true, true);
    let mut settings = settings_with(&clock, features);
    let url = gurl(K_URL);
    let top_frame_origin = origin_of(K_OTHER_URL);
    settings.set_block_third_party_cookies(true);

    let origin = Origin::create(&Url::default(), &url);
    let allowing = allowing_policy(&origin);
    let blocking = blocking_policy();
    let no_overrides: CookieSettingOverrides = Default::default();
    let grant = overrides_of(&[CookieSettingOverride::StorageAccessGrantEligible]);
    let via_header = overrides_of(&[CookieSettingOverride::StorageAccessGrantEligibleViaHeader]);

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_from_url(K_URL),
            Some(&origin),
            &no_overrides,
            None,
            Some(&allowing),
            true,
        ),
        None
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_from_url(K_URL),
            Some(&origin),
            &grant,
            None,
            Some(&allowing),
            true,
        ),
        None
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &no_overrides,
            None,
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::None)
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &grant,
            None,
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::None)
    );

    set_content_settings(
        &mut settings,
        ContentSettingsType::STORAGE_ACCESS,
        vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &no_overrides,
            None,
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::Inactive)
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &no_overrides,
            None,
            Some(&blocking),
            true,
        ),
        Some(StorageAccessStatus::None)
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &grant,
            None,
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::Active)
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &via_header,
            None,
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::Active)
    );

    let cookie_partition_key = partition_key_with(
        K_OTHER_URL,
        AncestorChainBit::CrossSite,
        Some(UnguessableToken::create(&SystemRandom)),
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &no_overrides,
            Some(&cookie_partition_key),
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::None)
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &grant,
            Some(&cookie_partition_key),
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::None)
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &via_header,
            Some(&cookie_partition_key),
            Some(&allowing),
            true,
        ),
        Some(StorageAccessStatus::None)
    );
}

#[test]
fn get_storage_access_status_storage_access_not_potentially_allowed() {
    let clock = TestClock::default();
    let mut settings = settings(&clock);
    let url = gurl(K_URL);
    let origin = Origin::create(&Url::default(), &url);
    let top_frame_origin = origin_of(K_OTHER_URL);
    settings.set_block_third_party_cookies(true);
    set_content_settings(
        &mut settings,
        ContentSettingsType::STORAGE_ACCESS,
        vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
    );

    let allowing = TestPermissionsPolicy {
        allowed_origins: vec![],
        matches_all_origins: true,
    };
    let no_overrides: CookieSettingOverrides = Default::default();

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_from_url(K_URL),
            Some(&origin),
            &no_overrides,
            None,
            Some(&allowing),
            false,
        ),
        None
    );

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &no_overrides,
            None,
            Some(&allowing),
            false,
        ),
        Some(StorageAccessStatus::None)
    );

    // When third-party cookies are not blocked, storage access is already active
    // via non-SAA rules regardless of `is_storage_access_potentially_allowed`.
    settings.set_block_third_party_cookies(false);
    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &no_overrides,
            None,
            Some(&allowing),
            false,
        ),
        Some(StorageAccessStatus::Active)
    );
}

#[test]
fn get_storage_access_status_storage_access_not_potentially_allowed_feature_disabled() {
    let clock = TestClock::default();
    let mut features = FeatureList::default();
    features.set_enabled(&ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS, false);
    let mut settings = settings_with(&clock, features);
    let url = gurl(K_URL);
    let top_frame_origin = origin_of(K_OTHER_URL);
    settings.set_block_third_party_cookies(true);
    set_content_settings(
        &mut settings,
        ContentSettingsType::STORAGE_ACCESS,
        vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
    );

    let allowing = TestPermissionsPolicy {
        allowed_origins: vec![],
        matches_all_origins: true,
    };

    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &Default::default(),
            None,
            Some(&allowing),
            false,
        ),
        Some(StorageAccessStatus::Inactive)
    );
}

// Remove this test once the feature launches (crbug.com/382291442).
#[test]
fn get_storage_access_status_respect_permissions_policy_disabled() {
    let clock = TestClock::default();
    let features = permissions_policy_features(true, false);
    let mut settings = settings_with(&clock, features);
    let url = gurl(K_URL);
    let top_frame_origin = origin_of(K_OTHER_URL);
    settings.set_block_third_party_cookies(true);

    set_content_settings(
        &mut settings,
        ContentSettingsType::STORAGE_ACCESS,
        vec![create_setting(K_URL, K_OTHER_URL, ContentSetting::Allow)],
    );

    let blocking = TestPermissionsPolicy {
        allowed_origins: vec![],
        matches_all_origins: false,
    };
    assert_eq!(
        settings.get_storage_access_status(
            &url,
            &sfc_null(),
            Some(&top_frame_origin),
            &Default::default(),
            None,
            Some(&blocking),
            true,
        ),
        Some(StorageAccessStatus::Inactive)
    );
}

#[test]
fn is_cookie_accessible_sandbox_value_allows_same_site_none_cookies_when_set() {
    let clock = TestClock::default();
    let mut settings = settings(&clock);
    let url = gurl(K_URL);
    let origin = Origin::create(&Url::default(), &url);
    settings.set_block_third_party_cookies(true);

    let cookie = make_canonical_same_site_none_cookie("name", spec(&url), None);

    // Cookie should be blocked by 3PC Blocking
    assert!(!settings.is_cookie_accessible(
        &cookie,
        &url,
        &sfc_null(),
        Some(&origin),
        &Default::default(),
        None,
    ));

    // Override should allow cookie access despite null SiteForCookies due to the
    // sandboxed context.
    let mut status = CookieInclusionStatus::default();
    assert!(settings.is_cookie_accessible(
        &cookie,
        &url,
        &sfc_null(),
        Some(&origin),
        &overrides_of(&[CookieSettingOverride::AllowSameSiteNoneCookiesInSandbox]),
        Some(&mut status),
    ));
    assert_eq!(
        status.exemption_reason(),
        ExemptionReason::SameSiteNoneCookiesInSandbox
    );
}

#[test]
fn is_cookie_accessible_sandbox_value_does_not_allow_cross_site_cookies_when_set() {
    let clock = TestClock::default();
    let mut settings = settings(&clock);
    let cross_site_url = gurl(K_OTHER_URL);
    let origin = origin_of(K_URL);
    settings.set_block_third_party_cookies(true);

    // Create a cross-site cookie
    let cookie = make_canonical_same_site_none_cookie("name", spec(&cross_site_url), None);

    // Override should not allow cookie that is cross-site with the top-level to
    // be included in cross-site request
    let mut status = CookieInclusionStatus::default();
    assert!(!settings.is_cookie_accessible(
        &cookie,
        &cross_site_url,
        &sfc_null(),
        Some(&origin),
        &overrides_of(&[CookieSettingOverride::AllowSameSiteNoneCookiesInSandbox]),
        Some(&mut status),
    ));
    assert_eq!(status.exemption_reason(), ExemptionReason::None);
}

/// One case of `CookieSettingsForceEnableOverrideTest`.
struct ForceEnableCase {
    settings_types: &'static [ContentSettingsType],
    overrides: &'static [CookieSettingOverride],
    cookie_access_allowed: bool,
    warning_reason_shown: bool,
}

const FORCE_ENABLE_CASES: [ForceEnableCase; 3] = [
    // No overrides or settings.
    ForceEnableCase {
        settings_types: &[],
        overrides: &[],
        cookie_access_allowed: false,
        warning_reason_shown: false,
    },
    // Override applied. Cookie should be allowed with warning reason.
    ForceEnableCase {
        settings_types: &[],
        overrides: &[CookieSettingOverride::ForceEnableThirdPartyCookies],
        cookie_access_allowed: true,
        warning_reason_shown: true,
    },
    // Override and setting applied. Explicit setting should mean no warning.
    ForceEnableCase {
        settings_types: &[ContentSettingsType::COOKIES],
        overrides: &[CookieSettingOverride::ForceEnableThirdPartyCookies],
        cookie_access_allowed: true,
        warning_reason_shown: false,
    },
];

/// The settings of `CookieSettingsForceEnableOverrideTest`: the force flag is
/// enabled, and each of the settings types of `case` allows `kOtherURL`.
fn force_enable_settings(clock: &TestClock, case: &ForceEnableCase) -> CookieSettings {
    let mut features = FeatureList::default();
    features.set_enabled(&FORCE_THIRD_PARTY_COOKIE_BLOCKING, true);
    let mut settings = settings_with(clock, features);
    for &settings_type in case.settings_types {
        set_content_settings(
            &mut settings,
            settings_type,
            vec![create_setting(K_OTHER_URL, K_URL, ContentSetting::Allow)],
        );
    }
    settings
}

#[test]
fn force_enable_override_is_cookie_accessible() {
    for case in &FORCE_ENABLE_CASES {
        let clock = TestClock::default();
        let settings = force_enable_settings(&clock, case);
        let cookie = make_canonical_same_site_none_cookie(K_COOKIE_NAME, K_OTHER_URL, None);
        let mut status = CookieInclusionStatus::default();
        assert_eq!(
            settings.is_cookie_accessible(
                &cookie,
                &gurl(K_OTHER_URL),
                &sfc_null(),
                Some(&origin_of(K_URL)),
                &overrides_of(case.overrides),
                Some(&mut status),
            ),
            case.cookie_access_allowed
        );
        assert_eq!(
            status.has_warning_reason(WarningReason::ThirdPartyPhaseout),
            case.warning_reason_shown
        );
    }
}

#[test]
fn force_enable_override_annotate_and_move_user_blocked_cookies() {
    for case in &FORCE_ENABLE_CASES {
        let clock = TestClock::default();
        let settings = force_enable_settings(&clock, case);
        let mut maybe_included_cookies: CookieAccessResultList = vec![with_default_result(
            make_canonical_same_site_none_cookie(K_COOKIE_NAME, K_OTHER_URL, None),
        )];
        let mut excluded_cookies: CookieAccessResultList = vec![];

        assert_eq!(
            settings.annotate_and_move_user_blocked_cookies(
                &gurl(K_OTHER_URL),
                &sfc_null(),
                Some(&origin_of(K_URL)),
                &overrides_of(case.overrides),
                &mut maybe_included_cookies,
                &mut excluded_cookies,
            ),
            case.cookie_access_allowed
        );

        if case.cookie_access_allowed {
            assert_names(&maybe_included_cookies, &[K_COOKIE_NAME]);
            let status = status_of(&maybe_included_cookies, K_COOKIE_NAME);
            assert!(status.is_include());
            let expected_warnings: BTreeSet<WarningReason> = if case.warning_reason_shown {
                [WarningReason::ThirdPartyPhaseout].into_iter().collect()
            } else {
                BTreeSet::new()
            };
            assert!(status.has_exactly_warning_reasons_for_testing(expected_warnings));
            assert_eq!(status.exemption_reason(), ExemptionReason::None);
            assert!(excluded_cookies.is_empty());
        } else {
            assert!(maybe_included_cookies.is_empty());
            assert_names(&excluded_cookies, &[K_COOKIE_NAME]);
        }
    }
}

/// The three cases of `CookieSettingsLegacyCookieFastPathTest`, one for each
/// value of `GetParam()`.
const FAST_PATH_PARAMS: [bool; 2] = [false, true];

fn fast_path_settings(clock: &TestClock, enabled: bool) -> CookieSettings {
    let mut features = FeatureList::default();
    features.set_enabled(&FAST_PATH_UNIFORM_LEGACY_COOKIE_SETTINGS, enabled);
    settings_with(clock, features)
}

#[test]
fn legacy_cookie_fast_path_default_empty_settings() {
    for enabled in FAST_PATH_PARAMS {
        let clock = TestClock::default();
        let settings = fast_path_settings(&clock, enabled);

        for domain in [K_DOMAIN, K_DOT_DOMAIN, ""] {
            assert_eq!(
                settings.get_setting_for_legacy_cookie_access(domain),
                ContentSetting::Block,
                "{enabled}"
            );
            assert_eq!(
                settings.get_cookie_access_semantics_for_domain(domain),
                CookieAccessSemantics::Nonlegacy,
                "{enabled}"
            );
            assert_eq!(
                settings.get_setting_for_legacy_cookie_scope(domain),
                ContentSetting::Block,
                "{enabled}"
            );
            assert_eq!(
                settings.get_cookie_scope_semantics_for_domain(domain),
                CookieScopeSemantics::Nonlegacy,
                "{enabled}"
            );
        }
    }
}

#[test]
fn legacy_cookie_fast_path_uniform_wildcards_and_precedence() {
    for enabled in FAST_PATH_PARAMS {
        let clock = TestClock::default();
        let mut settings = fast_path_settings(&clock, enabled);

        // Single non-expiring universal wildcard BLOCK.
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        for domain in [K_DOMAIN, K_DOT_DOMAIN, ""] {
            assert_eq!(
                settings.get_setting_for_legacy_cookie_access(domain),
                ContentSetting::Block,
                "{enabled}"
            );
            assert_eq!(
                settings.get_setting_for_legacy_cookie_scope(domain),
                ContentSetting::Block,
                "{enabled}"
            );
        }

        // Single non-expiring universal wildcard ALLOW.
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        for domain in [K_DOMAIN, K_DOT_DOMAIN, ""] {
            assert_eq!(
                settings.get_setting_for_legacy_cookie_access(domain),
                ContentSetting::Allow,
                "{enabled}"
            );
            assert_eq!(
                settings.get_cookie_access_semantics_for_domain(domain),
                CookieAccessSemantics::Legacy,
                "{enabled}"
            );
            assert_eq!(
                settings.get_setting_for_legacy_cookie_scope(domain),
                ContentSetting::Allow,
                "{enabled}"
            );
            assert_eq!(
                settings.get_cookie_scope_semantics_for_domain(domain),
                CookieScopeSemantics::Legacy,
                "{enabled}"
            );
        }

        // Multi-provider precedence: higher-priority policy ALLOW before default
        // BLOCK.
        let mut policy_allow = create_setting("*", "*", ContentSetting::Allow);
        policy_allow.source = ProviderType::kPolicyProvider;
        let mut default_block = create_setting("*", "*", ContentSetting::Block);
        default_block.source = ProviderType::kDefaultProvider;

        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![policy_allow.clone(), default_block.clone()],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![policy_allow.clone(), default_block.clone()],
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );

        // Higher-priority uniform policy ALLOW shadows lower-priority host rules.
        let mut pref_domain_block = create_setting(K_DOMAIN, "*", ContentSetting::Block);
        pref_domain_block.source = ProviderType::kPrefProvider;
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![
                policy_allow.clone(),
                pref_domain_block.clone(),
                default_block.clone(),
            ],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![policy_allow, pref_domain_block, default_block],
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_OTHER_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_OTHER_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
    }
}

#[test]
fn legacy_cookie_fast_path_transitions_and_fallback() {
    for enabled in FAST_PATH_PARAMS {
        let clock = TestClock::default();
        let mut settings = fast_path_settings(&clock, enabled);

        // Start with uniform wildcard ALLOW.
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![create_setting("*", "*", ContentSetting::Allow)],
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_OTHER_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_OTHER_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );

        // Transition to host/wildcard rules mixed with universal default: disables
        // fast path and evaluates rules per domain.
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![
                create_setting(K_DOMAIN_WILDCARD_PATTERN, "*", ContentSetting::Allow),
                create_setting("*", "*", ContentSetting::Block),
            ],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![
                create_setting(K_DOMAIN, "*", ContentSetting::Allow),
                create_setting("*", "*", ContentSetting::Block),
            ],
        );

        assert_eq!(
            settings.get_cookie_access_semantics_for_domain(K_DOMAIN),
            CookieAccessSemantics::Legacy,
            "{enabled}"
        );
        assert_eq!(
            settings.get_cookie_access_semantics_for_domain(K_SUB_DOMAIN),
            CookieAccessSemantics::Legacy,
            "{enabled}"
        );
        assert_eq!(
            settings.get_cookie_access_semantics_for_domain(K_OTHER_DOMAIN),
            CookieAccessSemantics::Nonlegacy,
            "{enabled}"
        );
        assert_eq!(
            settings.get_cookie_scope_semantics_for_domain(K_DOMAIN),
            CookieScopeSemantics::Legacy,
            "{enabled}"
        );
        assert_eq!(
            settings.get_cookie_scope_semantics_for_domain(K_SUB_DOMAIN),
            CookieScopeSemantics::Legacy,
            "{enabled}"
        );
        assert_eq!(
            settings.get_cookie_scope_semantics_for_domain(K_OTHER_DOMAIN),
            CookieScopeSemantics::Nonlegacy,
            "{enabled}"
        );

        // Transition back to uniform BLOCK.
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![create_setting("*", "*", ContentSetting::Block)],
        );
        assert_eq!(
            settings.get_cookie_access_semantics_for_domain(K_DOMAIN),
            CookieAccessSemantics::Nonlegacy,
            "{enabled}"
        );
        assert_eq!(
            settings.get_cookie_scope_semantics_for_domain(K_DOMAIN),
            CookieScopeSemantics::Nonlegacy,
            "{enabled}"
        );
    }
}

#[test]
fn legacy_cookie_fast_path_handles_expiring_wildcard() {
    for enabled in FAST_PATH_PARAMS {
        let clock = TestClock::default();
        let mut settings = fast_path_settings(&clock, enabled);

        let expiring_allow = create_setting_with(
            &clock,
            "*",
            "*",
            ContentSetting::Allow,
            clock.now() + TimeDelta::from_secs(10),
            ProviderType::kNone,
            false,
        );

        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![expiring_allow.clone()],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![expiring_allow],
        );

        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );

        clock.advance(TimeDelta::from_secs(15));

        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Block,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Block,
            "{enabled}"
        );

        // Multi-provider expiration: once a higher-priority provider's entry expires,
        // lookup falls through to the lower-priority provider.
        let expiring_policy_block = create_setting_with(
            &clock,
            "*",
            "*",
            ContentSetting::Block,
            clock.now() + TimeDelta::from_secs(10),
            ProviderType::kPolicyProvider,
            false,
        );
        let default_allow = create_setting_with(
            &clock,
            "*",
            "*",
            ContentSetting::Allow,
            Time::default(),
            ProviderType::kDefaultProvider,
            false,
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![expiring_policy_block.clone(), default_allow.clone()],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![expiring_policy_block, default_allow],
        );

        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Block,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Block,
            "{enabled}"
        );

        clock.advance(TimeDelta::from_secs(15));

        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );

        // When a higher-priority wildcard rule expires and a lower-priority provider
        // has host-specific rules, lookup falls back to per-domain matching.
        let expiring_policy_allow = create_setting_with(
            &clock,
            "*",
            "*",
            ContentSetting::Allow,
            clock.now() + TimeDelta::from_secs(10),
            ProviderType::kPolicyProvider,
            false,
        );
        let pref_domain_allow = create_setting_with(
            &clock,
            K_DOMAIN,
            "*",
            ContentSetting::Allow,
            Time::default(),
            ProviderType::kPrefProvider,
            false,
        );
        let default_block = create_setting_with(
            &clock,
            "*",
            "*",
            ContentSetting::Block,
            Time::default(),
            ProviderType::kDefaultProvider,
            false,
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![
                expiring_policy_allow.clone(),
                pref_domain_allow.clone(),
                default_block.clone(),
            ],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![expiring_policy_allow, pref_domain_allow, default_block],
        );

        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_OTHER_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_OTHER_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );

        clock.advance(TimeDelta::from_secs(15));

        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_OTHER_DOMAIN),
            ContentSetting::Block,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_OTHER_DOMAIN),
            ContentSetting::Block,
            "{enabled}"
        );
    }
}

#[test]
fn legacy_cookie_fast_path_falls_back_when_provider_has_multiple_all_host_patterns() {
    for enabled in FAST_PATH_PARAMS {
        let clock = TestClock::default();
        let mut settings = fast_path_settings(&clock, enabled);

        // A provider with multiple all-hosts entries falls back to per-domain
        // matching.
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![
                create_setting("http://*/*", "*", ContentSetting::Allow),
                create_setting("*", "*", ContentSetting::Block),
            ],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![
                create_setting("http://*/*", "*", ContentSetting::Allow),
                create_setting("*", "*", ContentSetting::Block),
            ],
        );

        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_access(""),
            ContentSetting::Block,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(K_DOMAIN),
            ContentSetting::Allow,
            "{enabled}"
        );
        assert_eq!(
            settings.get_setting_for_legacy_cookie_scope(""),
            ContentSetting::Block,
            "{enabled}"
        );
    }
}

#[test]
fn legacy_cookie_fast_path_falls_back_for_scheme_scoped_all_host_patterns() {
    for enabled in FAST_PATH_PARAMS {
        let clock = TestClock::default();
        let mut settings = fast_path_settings(&clock, enabled);

        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            vec![create_setting("https://*/*", "*", ContentSetting::Allow)],
        );
        set_content_settings(
            &mut settings,
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            vec![create_setting("https://*/*", "*", ContentSetting::Allow)],
        );

        for domain in [K_DOMAIN, K_DOT_DOMAIN, ""] {
            assert_eq!(
                settings.get_setting_for_legacy_cookie_access(domain),
                ContentSetting::Block,
                "{enabled}"
            );
            assert_eq!(
                settings.get_setting_for_legacy_cookie_scope(domain),
                ContentSetting::Block,
                "{enabled}"
            );
        }
    }
}
