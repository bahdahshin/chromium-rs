// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/glic_settings_util.h` and `.cc`, and of
//! `GetPlatformHelpSuffix` from `glic_settings_util_desktop.cc`, for the Linux
//! branch.

use net_base_s1::url_util::{append_or_replace_query_parameter, get_value_for_key_in_query};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// Returns the platform-specific suffix for Glic help center URLs. Linux
/// returns `_linux`: `glic::GetPlatformHelpSuffix` in
/// `glic_settings_util_desktop.cc`, with `BUILDFLAG(IS_LINUX)`.
pub fn get_platform_help_suffix() -> &'static str {
    LINUX_HELP_SUFFIX
}

/// The suffix of `glic::GetPlatformHelpSuffix` with `BUILDFLAG(IS_CHROMEOS)`.
pub const CHROMEOS_HELP_SUFFIX: &str = "_chromeos";

/// The suffix of `glic::GetPlatformHelpSuffix` with `BUILDFLAG(IS_LINUX)`.
pub const LINUX_HELP_SUFFIX: &str = "_linux";

/// Returns a GURL derived from `url_string` that has platform-specific
/// parameters appended to the "p" query parameter if it exists.
/// `glic::GetHelpCenterUrl`, with the suffix of the Linux build.
pub fn get_help_center_url(url_string: &str) -> GURL {
    get_help_center_url_with_suffix(url_string, get_platform_help_suffix())
}

/// `glic::GetHelpCenterUrl` for a build whose `GetPlatformHelpSuffix()` is
/// `platform_suffix`: appends it to the "p" parameter, unless it is empty or
/// the value already ends with it.
///
/// The value of "p" is taken as text. A value that is not UTF-8 is not
/// changed, which the C++ does not do: it escapes the bytes. The query helper
/// of `net_base_s1` takes text only.
pub fn get_help_center_url_with_suffix(url_string: &str, platform_suffix: &str) -> GURL {
    let url = gurl(url_string);
    let Some(p_val) = get_value_for_key_in_query(&url, "p") else {
        return url;
    };
    if !platform_suffix.is_empty() && !p_val.ends_with(platform_suffix.as_bytes()) {
        let Ok(p_text) = std::str::from_utf8(&p_val) else {
            return url;
        };
        let new_value = format!("{p_text}{platform_suffix}");
        return append_or_replace_query_parameter(&Url::default(), &url, "p", Some(&new_value));
    }
    url
}

/// The strings of the help bubbles that the `Open*` functions show. These are
/// the grit IDS of `chrome/grit/generated_resources.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlicSettingsString {
    /// `IDS_GLIC_OS_WIDGET_TOGGLE_HELP_BUBBLE`.
    OsWidgetToggleHelpBubble,
    /// `IDS_GLIC_OS_WIDGET_KEYBOARD_SHORTCUT_HELP_BUBBLE`.
    OsWidgetKeyboardShortcutHelpBubble,
}

/// A promo bubble that points at an element of the settings page.
/// `ShowPromoInPage::Params` with the fields that the `Open*` functions set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsPromo {
    /// `bubble_anchor_id`: the element the bubble points at.
    pub bubble_anchor_id: &'static str,
    /// `bubble_text`.
    pub bubble_text: String,
    /// `target_url`: the settings page that the promo is shown in.
    pub target_url: GURL,
}

/// The browser calls of the `Open*` functions of `glic_settings_util_desktop.cc`.
/// The C++ takes a `Profile*`, and these calls are made on it.
pub trait GlicSettingsBrowser {
    /// `GetGlicProviderSpec(profile).GetSettingsSubpage()`.
    fn glic_settings_subpage(&self) -> String;

    /// `chrome::GetSettingsUrl(subpage)`.
    fn settings_url(&self, subpage: &str) -> GURL;

    /// `glic::Navigate` with `kSingletonTab` and `PAGE_TRANSITION_AUTO_TOPLEVEL`.
    fn navigate_singleton_tab(&self, url: GURL);

    /// `base::FeatureList::IsEnabled(features::kFedCmEmbedderInitiatedLogin)`.
    fn is_fedcm_embedder_initiated_login_enabled(&self) -> bool;

    /// `GetGooglePasswordManagerSubPageURLStr()`.
    fn google_password_manager_sub_page_url(&self) -> String;

    /// `l10n_util::GetStringUTF16` of `id`.
    fn string(&self, id: GlicSettingsString) -> String;

    /// `UserEducationService::MaybeShowNewBadge(profile, feature)`, for the
    /// feature named `feature`. Returns whether the badge is shown.
    fn maybe_show_new_badge(&self, feature: &str) -> bool;

    /// `ProfileBrowserCollection::FindTabbedBrowser()`, or a new browser window
    /// created for it. Returns false if there is no browser to show the promo in.
    fn has_tabbed_browser_or_creates_one(&self) -> bool;

    /// `ShowPromoInPage::Start` in the tabbed browser of the profile.
    fn show_promo_in_page(&self, promo: SettingsPromo);
}

/// `OpenGlicSettingsPageWithPromo`. `feature` is the name of the feature of
/// the new badge.
fn open_glic_settings_page_with_promo(
    browser: &dyn GlicSettingsBrowser,
    feature: &str,
    bubble_anchor_id: &'static str,
    string: GlicSettingsString,
) {
    if !browser.has_tabbed_browser_or_creates_one() {
        return;
    }
    if browser.maybe_show_new_badge(feature) {
        let target_url = browser.settings_url(&browser.glic_settings_subpage());
        browser.show_promo_in_page(SettingsPromo {
            bubble_anchor_id,
            bubble_text: browser.string(string),
            target_url,
        });
    } else {
        open_glic_settings_page(browser);
    }
}

/// `glic::OpenGlicSettingsPage`.
pub fn open_glic_settings_page(browser: &dyn GlicSettingsBrowser) {
    let url = browser.settings_url(&browser.glic_settings_subpage());
    browser.navigate_singleton_tab(url);
}

/// `glic::OpenGlicOsToggleSetting`.
pub fn open_glic_os_toggle_setting(browser: &dyn GlicSettingsBrowser) {
    open_glic_settings_page_with_promo(
        browser,
        FEATURE_GLIC,
        GLIC_OS_TOGGLE_ELEMENT_ID,
        GlicSettingsString::OsWidgetToggleHelpBubble,
    );
}

/// `glic::OpenGlicKeyboardShortcutSetting`.
pub fn open_glic_keyboard_shortcut_setting(browser: &dyn GlicSettingsBrowser) {
    open_glic_settings_page_with_promo(
        browser,
        FEATURE_GLIC_KEYBOARD_SHORTCUT_NEW_BADGE,
        GLIC_OS_WIDGET_KEYBOARD_SHORTCUT_ELEMENT_ID,
        GlicSettingsString::OsWidgetKeyboardShortcutHelpBubble,
    );
}

/// `glic::OpenGlicLocationSetting`. The C++ plans to highlight the
/// geolocation toggle, so it opens the settings page.
pub fn open_glic_location_setting(browser: &dyn GlicSettingsBrowser) {
    open_glic_settings_page(browser);
}

/// `glic::OpenPasswordManagerSettingsPage`.
pub fn open_password_manager_settings_page(browser: &dyn GlicSettingsBrowser) {
    let url = if browser.is_fedcm_embedder_initiated_login_enabled() {
        browser.settings_url(GLIC_LOGIN_SETTINGS_SUBPAGE)
    } else {
        gurl(&browser.google_password_manager_sub_page_url())
    };
    browser.navigate_singleton_tab(url);
}

/// `glic::OpenContactInfoSettingsPage`.
pub fn open_contact_info_settings_page(browser: &dyn GlicSettingsBrowser) {
    let url = browser.settings_url(CONTACT_INFO_SUB_PAGE);
    browser.navigate_singleton_tab(url);
}

/// `features::kGlic`.
const FEATURE_GLIC: &str = "kGlic";
/// `features::kGlicKeyboardShortcutNewBadge`.
const FEATURE_GLIC_KEYBOARD_SHORTCUT_NEW_BADGE: &str = "kGlicKeyboardShortcutNewBadge";
/// `kGlicOsToggleElementId`.
const GLIC_OS_TOGGLE_ELEMENT_ID: &str = "kGlicOsToggleElementId";
/// `kGlicOsWidgetKeyboardShortcutElementId`.
const GLIC_OS_WIDGET_KEYBOARD_SHORTCUT_ELEMENT_ID: &str = "kGlicOsWidgetKeyboardShortcutElementId";
/// `chrome::kGlicLoginSettingsSubpage`.
const GLIC_LOGIN_SETTINGS_SUBPAGE: &str = "ai/gemini/login";
/// `chrome::kContactInfoSubPage`.
const CONTACT_INFO_SUB_PAGE: &str = "contactInfo";

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(url: &GURL) -> &str {
        std::str::from_utf8(url.spec()).unwrap_or("")
    }

    /// `GlicSettingsUtilTest.GetHelpCenterUrl`, with the cases of
    /// `GenerateTestCases`.
    #[test]
    fn get_help_center_url_cases() {
        let suffix = get_platform_help_suffix();
        let cases: Vec<(String, String)> = vec![
            (
                "https://support.google.com/gemini?p=chrome_ks".to_string(),
                format!("https://support.google.com/gemini?p=chrome_ks{suffix}"),
            ),
            (
                "https://support.google.com/gemini?p=chrome_min".to_string(),
                format!("https://support.google.com/gemini?p=chrome_min{suffix}"),
            ),
            // Already has suffix.
            (
                format!("https://support.google.com/gemini?p=chrome_ks{suffix}"),
                format!("https://support.google.com/gemini?p=chrome_ks{suffix}"),
            ),
            // No 'p' parameter.
            (
                "https://support.google.com/gemini".to_string(),
                "https://support.google.com/gemini".to_string(),
            ),
            // Other parameter.
            (
                "https://support.google.com/gemini?foo=bar".to_string(),
                "https://support.google.com/gemini?foo=bar".to_string(),
            ),
        ];
        for (input, expected) in cases {
            assert_eq!(
                spec(&get_help_center_url(&input)),
                expected,
                "input: {input}"
            );
        }
    }

    #[test]
    fn linux_platform_suffix() {
        assert_eq!(get_platform_help_suffix(), "_linux");
    }

    /// The `GetHelpCenterUrl` cases with the suffix of the ChromeOS build.
    #[test]
    fn get_help_center_url_cases_chromeos() {
        let suffix = CHROMEOS_HELP_SUFFIX;
        assert_eq!(suffix, "_chromeos");
        let input = "https://support.google.com/gemini?p=chrome_ks";
        assert_eq!(
            spec(&get_help_center_url_with_suffix(input, suffix)),
            format!("{input}{suffix}")
        );
        let already = format!("{input}{suffix}");
        assert_eq!(
            spec(&get_help_center_url_with_suffix(&already, suffix)),
            already
        );
        assert_eq!(spec(&get_help_center_url_with_suffix(input, "")), input);
    }
}
