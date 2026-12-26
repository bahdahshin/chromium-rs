// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/cookie_settings.{h,cc}`.
//!
//! `CookieSettings` handles cookie access and deletion logic for the network
//! service. The C++ class derives from `content_settings::CookieSettingsBase`,
//! here the trait [`CookieSettingsBase`], which is in
//! `components/content_settings/core/common/cookie_settings_base.rs`.
//!
//! ## Differences from the C++
//!
//! - The C++ reads the global `base::FeatureList` and the built-in public
//!   suffix list. The port keeps a copy of the feature list, and an
//!   `Rc<dyn SuffixSet>`. [`CookieSettings::with_features`] takes them.
//!   [`CookieSettings::new`] uses the features as they are at that call, and a
//!   small suffix list. Changing the features later does not change the
//!   settings.
//! - `NOTREACHED()` in `GetCookieAccessSemanticsForDomain` and
//!   `GetCookieScopeSemanticsForDomain` returns `Unknown`. Debug builds assert.
//! - The C++ `base::Owned` snapshot of the delete-on-exit predicate is an
//!   `Rc` held by the closure that
//!   [`CookieSettings::create_delete_cookie_on_exit_predicate`] returns.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::Clock;
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_content_settings_s1::content_settings::{
    get_setting_source_from_provider_type, ContentSetting, ContentSettingPatternSource, SettingInfo,
};
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use components_content_settings_s1::content_settings_utils::value_to_content_setting;
use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s5::network_delegate::PrivacySetting;
use net_cookies_s1::canonical_cookie::{CanonicalCookie, CookieAccessResultList};
use net_cookies_s1::cookie_util;
use net_cookies_s2::cookie_constants::{
    CookieAccessSemantics, CookieSameSite, CookieScopeSemantics, CookieSourceScheme,
};
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, ExemptionReason, WarningReason,
};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_url_request_s3::cookie_setting_override::{CookieSettingOverride, CookieSettingOverrides};
use services_network_s5::public::cpp::session_cookie_delete_predicate::DeleteCookiePredicate;
use services_network_s6::features::FAST_PATH_UNIFORM_LEGACY_COOKIE_SETTINGS;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::components::content_settings::core::common::cookie_settings_base::{
    self as base, get_content_settings_types, is_allowed, CookieSettingWithMetadata,
    CookieSettingsBase, ModifierMode, ThirdPartyCookieAllowMechanism,
};
use crate::components::content_settings::core::common::host_indexed_content_settings::{
    ContentSettingsForOneType, DefaultClock, HostIndexedContentSettings, UniformSettingResult,
};

/// `CookieSettings::EntryIndex`: the indices of the rules of each content
/// settings type.
pub type EntryIndex = BTreeMap<ContentSettingsType, Vec<HostIndexedContentSettings>>;

/// A suffix list that `CookieSettings::new` uses. The C++ reads the built-in
/// list, which is not ported. This list is the one of the cookie tests of
/// the other crates.
pub(crate) fn default_suffix_list() -> Rc<dyn SuffixSet> {
    Rc::new(RuleList::new(&["com", "org", "test", "net", "co.uk"], &[]))
}

/// The scheme of a [`Origin`] or a [`GURL`] as text. Schemes are ASCII.
fn scheme_as_str(scheme: &[u8]) -> &str {
    std::str::from_utf8(scheme).unwrap_or("")
}

/// `ShouldApply3pcdRelatedReasons`.
fn should_apply_3pcd_related_reasons(cookie: &CanonicalCookie) -> bool {
    cookie.same_site() == CookieSameSite::NoRestriction && !cookie.is_partitioned()
}

/// `IsValidType`.
fn is_valid_type(content_type: ContentSettingsType) -> bool {
    get_content_settings_types().contains(&content_type)
}

/// `GetExemptionReason`.
fn get_exemption_reason(allow_mechanism: ThirdPartyCookieAllowMechanism) -> ExemptionReason {
    match allow_mechanism {
        ThirdPartyCookieAllowMechanism::AllowByExplicitSetting => ExemptionReason::UserSetting,
        ThirdPartyCookieAllowMechanism::AllowByGlobalSetting
        | ThirdPartyCookieAllowMechanism::AllowByEnterprisePolicyCookieAllowedForUrls => {
            ExemptionReason::EnterprisePolicy
        }
        ThirdPartyCookieAllowMechanism::AllowByStorageAccess => ExemptionReason::StorageAccess,
        ThirdPartyCookieAllowMechanism::None => ExemptionReason::None,
        ThirdPartyCookieAllowMechanism::AllowByScheme => ExemptionReason::Scheme,
        ThirdPartyCookieAllowMechanism::AllowBySandboxValue => {
            ExemptionReason::SameSiteNoneCookiesInSandbox
        }
    }
}

/// `IsOriginOpaqueHttpOrHttps`.
fn is_origin_opaque_http_or_https(top_frame_origin: Option<&Origin>) -> bool {
    let Some(origin) = top_frame_origin else {
        return false;
    };
    if !origin.opaque() {
        return false;
    }
    let deps = Url::default();
    origin
        .get_tuple_or_precursor_tuple_if_opaque()
        .get_url(&deps)
        .scheme_is_http_or_https()
}

/// `GetUniformLegacySetting`.
fn get_uniform_legacy_setting(indices: &[HostIndexedContentSettings]) -> Option<ContentSetting> {
    match HostIndexedContentSettings::get_uniform_setting(indices) {
        UniformSettingResult::HasPerUrlSettings(_) => None,
        UniformSettingResult::HasNoSettings(_) => Some(ContentSetting::Block),
        UniformSettingResult::Value(value) => Some(value_to_content_setting(&value)),
    }
}

/// `CookieSettings::IsCookieAllowed`.
fn is_cookie_allowed(cookie: &CanonicalCookie, setting: &CookieSettingWithMetadata) -> bool {
    if cookie.is_partitioned() {
        return setting.allow_partitioned_cookies();
    }
    is_allowed(setting.cookie_setting())
}

/// `CookieSettings::PrivacySetting`.
fn privacy_setting(setting: &CookieSettingWithMetadata) -> PrivacySetting {
    if is_allowed(setting.cookie_setting()) {
        return PrivacySetting::StateAllowed;
    }
    if setting.allow_partitioned_cookies() {
        return PrivacySetting::PartitionedStateAllowedOnly;
    }
    PrivacySetting::StateDisallowed
}

/// `network::CookieSettings`. Handles cookie access and deletion logic for
/// the network service.
pub struct CookieSettings {
    block_third_party_cookies: bool,
    secure_origin_cookies_allowed_schemes: BTreeSet<String>,
    secure_origin_cookies_allowed_origins: HashMap<Origin, Vec<SchemefulSite>>,
    matching_scheme_cookies_allowed_schemes: BTreeSet<String>,
    third_party_cookies_allowed_schemes: BTreeSet<String>,
    content_settings: EntryIndex,
    features: FeatureList,
    suffixes: Rc<dyn SuffixSet>,
    clock: Rc<dyn Clock>,
}

impl CookieSettings {
    /// `CookieSettings()`, with the features as they are now, and the default
    /// suffix list.
    pub fn new() -> CookieSettings {
        Self::with_features(FeatureList::default(), default_suffix_list())
    }

    /// `CookieSettings()` with the features and the suffix list given.
    pub fn with_features(features: FeatureList, suffixes: Rc<dyn SuffixSet>) -> CookieSettings {
        Self::with_clock(features, suffixes, Rc::new(DefaultClock))
    }

    /// `CookieSettings()` with the clock that decides whether a content
    /// setting has expired. The C++ uses `base::DefaultClock`; the tests pass
    /// a `TestClock` here.
    pub fn with_clock(
        features: FeatureList,
        suffixes: Rc<dyn SuffixSet>,
        clock: Rc<dyn Clock>,
    ) -> CookieSettings {
        let block_third_party_cookies =
            cookie_util::is_force_third_party_cookie_blocking_enabled(&features);
        let mut settings = CookieSettings {
            block_third_party_cookies,
            secure_origin_cookies_allowed_schemes: BTreeSet::new(),
            secure_origin_cookies_allowed_origins: HashMap::new(),
            matching_scheme_cookies_allowed_schemes: BTreeSet::new(),
            third_party_cookies_allowed_schemes: BTreeSet::new(),
            content_settings: BTreeMap::new(),
            features,
            suffixes,
            clock,
        };
        // Initialize content_settings_ until we receive data.
        for &content_type in get_content_settings_types() {
            settings.set_content_settings(content_type, &Vec::new());
        }
        settings
    }

    /// `CookieSettings::GetContentSettingsTypes`.
    pub fn get_content_settings_types() -> &'static [ContentSettingsType] {
        get_content_settings_types()
    }

    /// The feature list that the settings read. The C++ reads the global one.
    pub fn features(&self) -> &FeatureList {
        &self.features
    }

    /// The suffix list that the settings use for registrable domains.
    pub fn suffixes(&self) -> &dyn SuffixSet {
        self.suffixes.as_ref()
    }

    /// `set_block_third_party_cookies`.
    pub fn set_block_third_party_cookies(&mut self, block_third_party_cookies: bool) {
        self.block_third_party_cookies = block_third_party_cookies;
    }

    /// `set_secure_origin_cookies_allowed_schemes`.
    pub fn set_secure_origin_cookies_allowed_schemes(&mut self, schemes: &[String]) {
        self.secure_origin_cookies_allowed_schemes.clear();
        self.secure_origin_cookies_allowed_schemes
            .extend(schemes.iter().cloned());
    }

    /// `set_secure_origin_cookies_allowed_origins`. Opaque origins are ignored.
    pub fn set_secure_origin_cookies_allowed_origins(
        &mut self,
        secure_origin_cookies_allowed_origins: Vec<(Origin, Vec<SchemefulSite>)>,
    ) {
        self.secure_origin_cookies_allowed_origins.clear();
        for (origin, sites) in secure_origin_cookies_allowed_origins {
            if !origin.opaque() {
                self.secure_origin_cookies_allowed_origins
                    .insert(origin, sites);
            }
        }
    }

    /// `set_matching_scheme_cookies_allowed_schemes`.
    pub fn set_matching_scheme_cookies_allowed_schemes(&mut self, schemes: &[String]) {
        self.matching_scheme_cookies_allowed_schemes.clear();
        self.matching_scheme_cookies_allowed_schemes
            .extend(schemes.iter().cloned());
    }

    /// `set_third_party_cookies_allowed_schemes`.
    pub fn set_third_party_cookies_allowed_schemes(&mut self, schemes: &[String]) {
        self.third_party_cookies_allowed_schemes.clear();
        self.third_party_cookies_allowed_schemes
            .extend(schemes.iter().cloned());
    }

    /// `set_content_settings`. Replaces the rules of `content_type`. For
    /// cookies, adds a default allow rule when the rules have no wildcard
    /// default.
    pub fn set_content_settings(
        &mut self,
        content_type: ContentSettingsType,
        settings: &ContentSettingsForOneType,
    ) {
        assert!(is_valid_type(content_type), "{}", content_type as i32);

        self.content_settings.insert(
            content_type,
            HostIndexedContentSettings::create_with_clock(settings, false, self.clock.clone()),
        );

        if content_type == ContentSettingsType::COOKIES {
            // Cookies use allow-by-default settings, so ensure the default is
            // set appropriately.
            let needs_default = match settings.last() {
                None => true,
                Some(last) => {
                    last.primary_pattern != ContentSettingsPattern::wildcard()
                        || last.secondary_pattern != ContentSettingsPattern::wildcard()
                }
            };
            if needs_default {
                let indices = self.content_settings.entry(content_type).or_default();
                indices.push(HostIndexedContentSettings::with_source_and_clock(
                    self.clock.clone(),
                    chromium_mojom::components::content_settings::core::common::content_settings_enums::ProviderType::kDefaultProvider,
                    false,
                    false,
                ));
                if let Some(index) = indices.last_mut() {
                    index.set_value(
                        &ContentSettingsPattern::wildcard(),
                        &ContentSettingsPattern::wildcard(),
                        Value::from(ContentSetting::Allow as i32),
                        Default::default(),
                    );
                }
            }
        }
    }

    /// `CreateDeleteCookieOnExitPredicate`. Returns a predicate that takes the
    /// domain of a cookie and its scheme, and returns whether the cookie must
    /// be deleted on exit. `None` if no origin is session-only.
    pub fn create_delete_cookie_on_exit_predicate(&self) -> Option<DeleteCookiePredicate> {
        if !self.has_session_only_origins() {
            return None;
        }
        let mut settings: ContentSettingsForOneType = Vec::new();
        for index in self.get_host_indexed_content_settings(ContentSettingsType::COOKIES) {
            for (key, value) in index.iter() {
                settings.push(ContentSettingPatternSource {
                    primary_pattern: key.primary_pattern.clone(),
                    secondary_pattern: key.secondary_pattern.clone(),
                    setting_value: value.value.clone(),
                    metadata: value.metadata.clone(),
                    source: index.source(),
                    incognito: index.off_the_record().unwrap_or(false),
                });
            }
        }

        // The returned predicate may be evaluated later, after `self` has
        // changed or is gone, so it owns a snapshot of the settings.
        let mut snapshot =
            CookieSettings::with_features(self.features.clone(), self.suffixes.clone());
        snapshot.set_content_settings(ContentSettingsType::COOKIES, &settings);
        let snapshot = Rc::new(snapshot);
        Some(Rc::new(move |domain: &str, scheme: CookieSourceScheme| {
            snapshot.should_delete_cookie_on_exit(&settings, domain, scheme)
        }))
    }

    /// `ShouldIgnoreSameSiteRestrictions`.
    pub fn should_ignore_same_site_restrictions(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_level_origin: &Origin,
    ) -> bool {
        if !url.scheme_is_cryptographic() {
            return false;
        }
        if self
            .secure_origin_cookies_allowed_schemes
            .contains(scheme_as_str(top_level_origin.scheme()))
            && !site_for_cookies.is_null()
        {
            return true;
        }
        self.has_secure_origin_exception(top_level_origin, url)
    }

    /// `GetCookieAccessSemanticsForDomain`. The `cookie_domain` may have a
    /// leading dot.
    pub fn get_cookie_access_semantics_for_domain(
        &self,
        cookie_domain: &str,
    ) -> CookieAccessSemantics {
        match self.get_setting_for_legacy_cookie_access(cookie_domain) {
            ContentSetting::Allow => CookieAccessSemantics::Legacy,
            ContentSetting::Block => CookieAccessSemantics::Nonlegacy,
            _ => {
                // NOTREACHED() in the C++.
                debug_assert!(false, "unexpected legacy cookie access setting");
                CookieAccessSemantics::Unknown
            }
        }
    }

    /// `GetCookieScopeSemanticsForDomain`. The `cookie_domain` may have a
    /// leading dot.
    pub fn get_cookie_scope_semantics_for_domain(
        &self,
        cookie_domain: &str,
    ) -> CookieScopeSemantics {
        match self.get_setting_for_legacy_cookie_scope(cookie_domain) {
            ContentSetting::Allow => CookieScopeSemantics::Legacy,
            ContentSetting::Block => CookieScopeSemantics::Nonlegacy,
            _ => {
                // NOTREACHED() in the C++.
                debug_assert!(false, "unexpected legacy cookie scope setting");
                CookieScopeSemantics::Unknown
            }
        }
    }

    /// `GetSettingForLegacyCookieAccess`.
    pub fn get_setting_for_legacy_cookie_access(&self, cookie_domain: &str) -> ContentSetting {
        if self
            .features
            .is_enabled(&FAST_PATH_UNIFORM_LEGACY_COOKIE_SETTINGS)
        {
            if let Some(setting) = get_uniform_legacy_setting(
                self.get_host_indexed_content_settings(ContentSettingsType::LEGACY_COOKIE_ACCESS),
            ) {
                return setting;
            }
        }
        // The content setting patterns are treated as domains, not URLs, so
        // the scheme is irrelevant (so we can just arbitrarily pass false).
        let cookie_domain_url = cookie_util::cookie_origin_to_url(cookie_domain, false);
        self.get_content_setting(
            &cookie_domain_url,
            &GURL::default(),
            ContentSettingsType::LEGACY_COOKIE_ACCESS,
            None,
        )
    }

    /// `GetSettingForLegacyCookieScope`.
    pub fn get_setting_for_legacy_cookie_scope(&self, cookie_domain: &str) -> ContentSetting {
        if self
            .features
            .is_enabled(&FAST_PATH_UNIFORM_LEGACY_COOKIE_SETTINGS)
        {
            if let Some(setting) = get_uniform_legacy_setting(
                self.get_host_indexed_content_settings(ContentSettingsType::LEGACY_COOKIE_SCOPE),
            ) {
                return setting;
            }
        }
        // The content setting patterns are treated as registrable domains,
        // not URLs, so the scheme is irrelevant (so we can just arbitrarily
        // pass false).
        let deps = Url::default();
        let registrable_domain = SchemefulSite::from_url(
            &deps,
            self.suffixes.as_ref(),
            &cookie_util::cookie_origin_to_url(cookie_domain, false),
        );
        self.get_content_setting(
            &registrable_domain.get_url(&deps),
            &GURL::default(),
            ContentSettingsType::LEGACY_COOKIE_SCOPE,
            None,
        )
    }

    /// `IsCookieAccessible`. Returns whether `cookie` may be sent or set, and
    /// adds the reasons to `cookie_inclusion_status` when it is given.
    pub fn is_cookie_accessible(
        &self,
        cookie: &CanonicalCookie,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
        cookie_inclusion_status: Option<&mut CookieInclusionStatus>,
    ) -> bool {
        let setting_with_metadata = self.get_cookie_setting_with_metadata(
            url,
            site_for_cookies,
            top_frame_origin,
            overrides,
        );
        let allowed = is_cookie_allowed(cookie, &setting_with_metadata);
        if let Some(status) = cookie_inclusion_status {
            self.augment_inclusion_status(
                cookie,
                top_frame_origin,
                &setting_with_metadata,
                overrides,
                status,
            );
        }
        allowed
    }

    /// `AnnotateAndMoveUserBlockedCookies`. Annotates the cookies with the
    /// reasons of the user's settings, and moves the excluded ones from
    /// `maybe_included_cookies` to `excluded_cookies`. The order of the
    /// remaining cookies is kept. Returns false if the settings block all
    /// cookies.
    pub fn annotate_and_move_user_blocked_cookies(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
        maybe_included_cookies: &mut CookieAccessResultList,
        excluded_cookies: &mut CookieAccessResultList,
    ) -> bool {
        let setting_with_metadata = self.get_cookie_setting_with_metadata(
            url,
            site_for_cookies,
            top_frame_origin,
            overrides,
        );
        // Add `WARN_THIRD_PARTY_PHASEOUT` `WarningReason` for allowed cookies
        // that meet the conditions, and add the `ExclusionReason` for cookies
        // that ought to be blocked.
        for cookie in maybe_included_cookies.iter_mut() {
            self.augment_inclusion_status(
                &cookie.cookie,
                top_frame_origin,
                &setting_with_metadata,
                overrides,
                &mut cookie.access_result.status,
            );
        }
        for cookie in excluded_cookies.iter_mut() {
            self.augment_inclusion_status(
                &cookie.cookie,
                top_frame_origin,
                &setting_with_metadata,
                overrides,
                &mut cookie.access_result.status,
            );
        }
        // A stable partition: the included cookies stay in `maybe_included`
        // in their order, and the others move to `excluded`, also in order.
        let mut kept = Vec::new();
        let mut moved = Vec::new();
        for cookie in maybe_included_cookies.drain(..) {
            if cookie.access_result.status.is_include() {
                kept.push(cookie);
            } else {
                moved.push(cookie);
            }
        }
        *maybe_included_cookies = kept;
        excluded_cookies.extend(moved);

        cookie_util::dcheck_included_and_excluded_cookie_lists(
            maybe_included_cookies,
            excluded_cookies,
        );

        is_allowed(setting_with_metadata.cookie_setting()) || !maybe_included_cookies.is_empty()
    }

    /// `ArePrivateStateTokensAllowed`. Whether Private State Tokens are
    /// allowed for the top-level site of `primary_url`.
    pub fn are_private_state_tokens_allowed(&self, primary_url: &GURL) -> bool {
        self.get_content_setting(primary_url, primary_url, ContentSettingsType::COOKIES, None)
            == ContentSetting::Allow
    }

    /// `IsPrivacyModeEnabled`.
    pub fn is_privacy_mode_enabled(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
    ) -> PrivacySetting {
        privacy_setting(&self.get_cookie_setting_with_metadata(
            url,
            site_for_cookies,
            top_frame_origin,
            overrides,
        ))
    }

    /// `ShouldAlwaysAllowCookiesForTesting`.
    pub fn should_always_allow_cookies_for_testing(
        &self,
        url: &GURL,
        first_party_url: &GURL,
        overrides: &CookieSettingOverrides,
    ) -> bool {
        self.should_always_allow_cookies(url, first_party_url, overrides)
    }

    /// `GetCookieSettingWithMetadata`. Private in the C++.
    fn get_cookie_setting_with_metadata(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
    ) -> CookieSettingWithMetadata {
        self.get_cookie_setting_internal(
            url,
            site_for_cookies,
            &Self::first_party_url_for_metadata(site_for_cookies, top_frame_origin),
            overrides,
            None,
        )
    }

    /// `FirstPartyURLForMetadata`. Forwards to the first-party URL in most
    /// cases, except when the top-level origin is opaque HTTP or HTTPS.
    fn first_party_url_for_metadata(
        site_for_cookies: &SiteForCookies,
        top_frame_origin: Option<&Origin>,
    ) -> GURL {
        match top_frame_origin {
            Some(origin) if is_origin_opaque_http_or_https(Some(origin)) => origin
                .get_tuple_or_precursor_tuple_if_opaque()
                .get_url(&Url::default()),
            _ => base::get_first_party_url(site_for_cookies, top_frame_origin),
        }
    }

    /// `AugmentInclusionStatus`. Adds the exclusion reasons, warnings and
    /// exemption reasons for `cookie` in this context.
    fn augment_inclusion_status(
        &self,
        cookie: &CanonicalCookie,
        top_frame_origin: Option<&Origin>,
        setting_with_metadata: &CookieSettingWithMetadata,
        overrides: &CookieSettingOverrides,
        out_status: &mut CookieInclusionStatus,
    ) {
        let could_be_affected_by_tpc_phaseout = !setting_with_metadata.is_explicit_setting()
            && setting_with_metadata.is_third_party_request();

        if is_cookie_allowed(cookie, setting_with_metadata) {
            if !should_apply_3pcd_related_reasons(cookie) {
                return;
            }
            let allow_mechanism = setting_with_metadata.third_party_cookie_allow_mechanism();
            if self.should_block_third_party_cookies(top_frame_origin, overrides)
                && setting_with_metadata.is_third_party_request()
            {
                assert!(allow_mechanism != ThirdPartyCookieAllowMechanism::None);
                out_status.maybe_set_exemption_reason(get_exemption_reason(allow_mechanism));
            } else if could_be_affected_by_tpc_phaseout {
                out_status.add_warning_reason(WarningReason::ThirdPartyPhaseout);
            }
            return;
        }

        // The cookie is blocked.
        if setting_with_metadata.allow_partitioned_cookies()
            && could_be_affected_by_tpc_phaseout
            && self.is_third_party_phaseout_enabled(top_frame_origin, overrides)
        {
            // This cookie is blocked due to 3PCD.
            if !should_apply_3pcd_related_reasons(cookie) {
                return;
            }
            out_status.add_exclusion_reason(ExclusionReason::ThirdPartyPhaseout);
            return;
        }

        // The cookie is blocked, but not by 3PCD.
        out_status.add_exclusion_reason(ExclusionReason::UserPreferences);
    }

    /// `IsThirdPartyPhaseoutEnabled`. Private in the C++.
    fn is_third_party_phaseout_enabled(
        &self,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
    ) -> bool {
        match self.get_modifier_mode(top_frame_origin, overrides) {
            ModifierMode::Undefined => {
                cookie_util::is_force_third_party_cookie_blocking_enabled(&self.features)
            }
            ModifierMode::Allow | ModifierMode::Block => false,
        }
    }

    /// `HasSessionOnlyOrigins`. Whether at least one cookie setting is session
    /// only.
    fn has_session_only_origins(&self) -> bool {
        for index in self.get_host_indexed_content_settings(ContentSettingsType::COOKIES) {
            for (_, value) in index.iter() {
                if value_to_content_setting(&value.value) == ContentSetting::SessionOnly {
                    return true;
                }
            }
        }
        false
    }

    /// `HasSecureOriginException`. Whether `url` is in the secure-origin
    /// exceptions of `first_party_origin`.
    fn has_secure_origin_exception(&self, first_party_origin: &Origin, url: &GURL) -> bool {
        let Some(sites) = self
            .secure_origin_cookies_allowed_origins
            .get(first_party_origin)
        else {
            return false;
        };
        let deps = Url::default();
        let url_site = SchemefulSite::from_url(&deps, self.suffixes.as_ref(), url);
        sites.contains(&url_site)
    }

    /// `GetHostIndexedContentSettings`. Every type is set in the constructor,
    /// so the rules are always there.
    fn get_host_indexed_content_settings(
        &self,
        content_type: ContentSettingsType,
    ) -> &[HostIndexedContentSettings] {
        assert!(is_valid_type(content_type), "{}", content_type as i32);
        match self.content_settings.get(&content_type) {
            Some(indices) => indices,
            None => &[],
        }
    }
}

impl Default for CookieSettings {
    fn default() -> Self {
        CookieSettings::new()
    }
}

impl CookieSettingsBase for CookieSettings {
    fn suffixes(&self) -> &dyn SuffixSet {
        self.suffixes.as_ref()
    }

    fn features(&self) -> &FeatureList {
        &self.features
    }

    fn get_content_setting(
        &self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
        info: Option<&mut SettingInfo>,
    ) -> ContentSetting {
        for index in self.get_host_indexed_content_settings(content_type) {
            if let Some((key, value)) = index.find(primary_url, secondary_url) {
                if let Some(info) = info {
                    info.primary_pattern = key.primary_pattern.clone();
                    info.secondary_pattern = key.secondary_pattern.clone();
                    info.metadata = value.metadata.clone();
                    info.source = get_setting_source_from_provider_type(index.source());
                }
                return value_to_content_setting(&value.value);
            }
        }

        if let Some(info) = info {
            info.primary_pattern = ContentSettingsPattern::wildcard();
            info.secondary_pattern = ContentSettingsPattern::wildcard();
            info.metadata = Default::default();
        }
        ContentSetting::Block
    }

    fn should_always_allow_cookies(
        &self,
        url: &GURL,
        first_party_url: &GURL,
        overrides: &CookieSettingOverrides,
    ) -> bool {
        if overrides.contains(&CookieSettingOverride::ForceAllowCookies) {
            return true;
        }
        if url.scheme_is_cryptographic() {
            if self
                .secure_origin_cookies_allowed_schemes
                .contains(scheme_as_str(first_party_url.scheme()))
            {
                return true;
            }
            let deps = Url::default();
            if self.has_secure_origin_exception(&Origin::create(&deps, first_party_url), url) {
                return true;
            }
        }
        self.matching_scheme_cookies_allowed_schemes
            .contains(scheme_as_str(url.scheme()))
            && url.scheme() == first_party_url.scheme()
    }

    fn should_block_third_party_cookies(
        &self,
        top_frame_origin: Option<&Origin>,
        overrides: &CookieSettingOverrides,
    ) -> bool {
        if let Some(modifier_decision) =
            self.maybe_block_third_party_cookies_per_modifiers(top_frame_origin, overrides)
        {
            return modifier_decision;
        }
        self.block_third_party_cookies
            || cookie_util::is_force_third_party_cookie_blocking_enabled(&self.features)
    }

    fn is_third_party_cookies_allowed_scheme(&self, scheme: &str) -> bool {
        self.third_party_cookies_allowed_schemes.contains(scheme)
    }
}
