// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/extensions/glic_tab_picker_features.h` and
//! `glic_tab_picker_features.cc`.
//!
//! The C++ reads the feature state from the global `base::FeatureList`. Here
//! the list is passed in explicitly, as `chromium_base::feature::FeatureList`.

use chromium_base::feature::{EnumFeatureParam, FeatureList};
use extensions_common_s1::extension_features::{API_GLIC_PRIVATE, API_GLIC_PRIVATE_TAB_SHARING};

/// `extensions::GlicTabPickerMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlicTabPickerMode {
    /// Native Chrome tab picker modal (`openPinnedTabPicker`).
    Modal,
    /// Unbounded component-extension `tab_picker.html` iframe submenu.
    Iframe,
    /// Gemini Web native picker delegating candidate retrieval via service
    /// worker.
    Web,
}

/// `kGlicTabPickerModeModal`.
pub const GLIC_TAB_PICKER_MODE_MODAL: &str = "modal";
/// `kGlicTabPickerModeIframe`.
pub const GLIC_TAB_PICKER_MODE_IFRAME: &str = "iframe";
/// `kGlicTabPickerModeWeb`.
pub const GLIC_TAB_PICKER_MODE_WEB: &str = "web";

/// `kGlicTabSharingPickerModeOptions`: the text of each mode.
pub static GLIC_TAB_SHARING_PICKER_MODE_OPTIONS: &[(&str, GlicTabPickerMode)] = &[
    (GLIC_TAB_PICKER_MODE_MODAL, GlicTabPickerMode::Modal),
    (GLIC_TAB_PICKER_MODE_IFRAME, GlicTabPickerMode::Iframe),
    (GLIC_TAB_PICKER_MODE_WEB, GlicTabPickerMode::Web),
];

/// `kGlicTabSharingPickerModeParam`: the `tab_picker_mode` parameter of
/// `kApiGlicPrivateTabSharing`.
pub static GLIC_TAB_SHARING_PICKER_MODE_PARAM: EnumFeatureParam<GlicTabPickerMode> =
    EnumFeatureParam {
        feature: &API_GLIC_PRIVATE_TAB_SHARING,
        name: "tab_picker_mode",
        default: GlicTabPickerMode::Modal,
        options: GLIC_TAB_SHARING_PICKER_MODE_OPTIONS,
    };

/// `IsGlicTabPickerIframeModeEnabled`: both `kApiGlicPrivate` and
/// `kApiGlicPrivateTabSharing` are enabled, and `tab_picker_mode` is
/// `kIframe`.
pub fn is_glic_tab_picker_iframe_mode_enabled(features: &FeatureList) -> bool {
    if !features.is_enabled(&API_GLIC_PRIVATE)
        || !features.is_enabled(&API_GLIC_PRIVATE_TAB_SHARING)
    {
        return false;
    }
    GLIC_TAB_SHARING_PICKER_MODE_PARAM.get(features) == GlicTabPickerMode::Iframe
}

/// `IsGlicTabPickerWebModeEnabled`: both `kApiGlicPrivate` and
/// `kApiGlicPrivateTabSharing` are enabled, and `tab_picker_mode` is `kWeb`.
pub fn is_glic_tab_picker_web_mode_enabled(features: &FeatureList) -> bool {
    if !features.is_enabled(&API_GLIC_PRIVATE)
        || !features.is_enabled(&API_GLIC_PRIVATE_TAB_SHARING)
    {
        return false;
    }
    GLIC_TAB_SHARING_PICKER_MODE_PARAM.get(features) == GlicTabPickerMode::Web
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mode_is_modal() {
        let features = FeatureList::default();
        assert!(!is_glic_tab_picker_iframe_mode_enabled(&features));
        assert!(!is_glic_tab_picker_web_mode_enabled(&features));
        assert_eq!(
            GLIC_TAB_SHARING_PICKER_MODE_PARAM.get(&features),
            GlicTabPickerMode::Modal
        );
    }

    #[test]
    fn iframe_and_web_modes_need_both_features() {
        let mut features = FeatureList::default();
        features.set_param(&API_GLIC_PRIVATE_TAB_SHARING, "tab_picker_mode", "iframe");
        // `kApiGlicPrivateTabSharing` is off by default.
        assert!(!is_glic_tab_picker_iframe_mode_enabled(&features));

        features.set_enabled(&API_GLIC_PRIVATE_TAB_SHARING, true);
        assert!(is_glic_tab_picker_iframe_mode_enabled(&features));
        assert!(!is_glic_tab_picker_web_mode_enabled(&features));

        features.set_enabled(&API_GLIC_PRIVATE, false);
        assert!(!is_glic_tab_picker_iframe_mode_enabled(&features));

        let mut web = FeatureList::default();
        web.set_enabled(&API_GLIC_PRIVATE_TAB_SHARING, true);
        web.set_param(&API_GLIC_PRIVATE_TAB_SHARING, "tab_picker_mode", "web");
        assert!(is_glic_tab_picker_web_mode_enabled(&web));
        assert!(!is_glic_tab_picker_iframe_mode_enabled(&web));
    }

    #[test]
    fn unknown_mode_text_uses_default() {
        let mut features = FeatureList::default();
        features.set_enabled(&API_GLIC_PRIVATE_TAB_SHARING, true);
        features.set_param(&API_GLIC_PRIVATE_TAB_SHARING, "tab_picker_mode", "bogus");
        assert_eq!(
            GLIC_TAB_SHARING_PICKER_MODE_PARAM.get(&features),
            GlicTabPickerMode::Modal
        );
    }
}
