// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/skills/features.{h,cc}`.
//!
//! A feature is a [`Feature`] constant with its name and default state.

use chromium_base::feature::{Feature, FeatureParam};

/// `kSkillsEnabled` on Linux, where it is disabled by default.
pub const SKILLS_ENABLED: Feature = Feature {
    name: "SkillsEnabled",
    enabled_by_default: false,
};

/// `kSkillsEnabled` on ChromeOS, where it is enabled by default. Mac and
/// Windows have the same default. The name is the same as [`SKILLS_ENABLED`].
pub const SKILLS_ENABLED_CHROMEOS: Feature = Feature {
    name: "SkillsEnabled",
    enabled_by_default: true,
};

/// `kSkillsAndExtensionsAppMenu`.
pub const SKILLS_AND_EXTENSIONS_APP_MENU: Feature = Feature {
    name: "SkillsAndExtensionsAppMenu",
    enabled_by_default: false,
};

/// `kSkillsMetricsProviderEnabled`.
pub const SKILLS_METRICS_PROVIDER_ENABLED: Feature = Feature {
    name: "SkillsMetricsProviderEnabled",
    enabled_by_default: true,
};

/// `kSkillsRefinementEnabled`.
pub const SKILLS_REFINEMENT_ENABLED: Feature = Feature {
    name: "SkillsRefinementEnabled",
    enabled_by_default: true,
};

/// `kSkillsAutocomplete`.
pub const SKILLS_AUTOCOMPLETE: Feature = Feature {
    name: "SkillsAutocomplete",
    enabled_by_default: false,
};

/// `kSkills1PDisabledForNonEnLocales`.
pub const SKILLS_1P_DISABLED_FOR_NON_EN_LOCALES: Feature = Feature {
    name: "Skills1PDisabledForNonEnLocales",
    enabled_by_default: false,
};

/// `kSkillsSubheadersEnabled`.
pub const SKILLS_SUBHEADERS_ENABLED: Feature = Feature {
    name: "SkillsSubheadersEnabled",
    enabled_by_default: true,
};

/// `kSkillsWebViewV2Enabled`.
pub const SKILLS_WEB_VIEW_V2_ENABLED: Feature = Feature {
    name: "SkillsWebViewV2Enabled",
    enabled_by_default: false,
};

/// `kSkillsNoWebviewDialog`.
pub const SKILLS_NO_WEBVIEW_DIALOG: Feature = Feature {
    name: "SkillsNoWebviewDialog",
    enabled_by_default: false,
};

/// `kSkillsNoWebviewTab`.
pub const SKILLS_NO_WEBVIEW_TAB: Feature = Feature {
    name: "SkillsNoWebviewTab",
    enabled_by_default: false,
};

/// `kSkillsServiceApi`.
pub const SKILLS_SERVICE_API: Feature = Feature {
    name: "SkillsServiceApi",
    enabled_by_default: true,
};

/// `kSkillsServiceApiUrl`: the endpoint of the skills service, a parameter of
/// [`SKILLS_SERVICE_API`].
pub const SKILLS_SERVICE_API_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &SKILLS_SERVICE_API,
    name: "endpoint",
    default: "https://chromeskills.pa.googleapis.com/v1/management/firstPartySkills",
};

/// `kSkillsServiceApiOAuth2Scope`: the OAuth 2 scope of the skills service, a
/// parameter of [`SKILLS_SERVICE_API`].
pub const SKILLS_SERVICE_API_OAUTH2_SCOPE: FeatureParam<&'static str> = FeatureParam {
    feature: &SKILLS_SERVICE_API,
    name: "oauth2_scope",
    default: "https://www.googleapis.com/auth/chromeskills",
};

/// `kEnterprisePublishedSkillsPolicyEnabled`.
pub const ENTERPRISE_PUBLISHED_SKILLS_POLICY_ENABLED: Feature = Feature {
    name: "EnterprisePublishedSkillsPolicyEnabled",
    enabled_by_default: true,
};

/// `kInterceptedSkillsUrl`: a parameter of [`SKILLS_WEB_VIEW_V2_ENABLED`].
pub const INTERCEPTED_SKILLS_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &SKILLS_WEB_VIEW_V2_ENABLED,
    name: "intercepted_skills_url",
    default: "https://clients5.google.com/chromeskills/settings?utm_source=chrome-skills-settings",
};

/// `kSkillsSettingsPageUrl`: a parameter of [`SKILLS_WEB_VIEW_V2_ENABLED`].
pub const SKILLS_SETTINGS_PAGE_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &SKILLS_WEB_VIEW_V2_ENABLED,
    name: "skills_settings_page_url",
    default: "chrome://settings/ai/skills",
};
