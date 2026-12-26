// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/composebox_features.h` and `.cc`: the
//! feature flags of the composebox, their field trial parameters, and the
//! functions that read them.
//!
//! The constants are those of a Linux or ChromeOS desktop build: `IS_ANDROID`
//! and `IS_IOS` are off, so `ContextManagementInComposebox` is on by default.
//! The name of a feature is the C++ identifier without its leading `k`, as in
//! `base::Feature`. The constants are in SCREAMING_SNAKE_CASE, without the `k`.
//!
//! Each function that reads a feature or a parameter takes the
//! [`FeatureList`] that the caller passes, as the last argument.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `omnibox::kContextManagementInComposebox`. If enabled, this feature enables
/// an updated tab context management UI.
pub const CONTEXT_MANAGEMENT_IN_COMPOSEBOX: Feature = Feature {
    name: "ContextManagementInComposebox",
    enabled_by_default: true,
};

/// `omnibox::kTabFaviconChipsToCoins`. If enabled, this feature gates the
/// functionality of removing the existing tab chips from the composebox and
/// adding favicon coins next to the "+" button.
pub const TAB_FAVICON_CHIPS_TO_COINS: Feature = Feature {
    name: "TabFaviconChipsToCoins",
    enabled_by_default: true,
};

/// `omnibox::kContextManagementInOmnibox`. Gates context menu and favicon coins
/// for omnibox.
pub const CONTEXT_MANAGEMENT_IN_OMNIBOX: Feature = Feature {
    name: "ContextManagementInOmnibox",
    enabled_by_default: true,
};

/// `omnibox::kContextMenuAnimationLimiting`. If enabled, the impressions of the
/// context menu animation will be capped.
pub const CONTEXT_MENU_ANIMATION_LIMITING: Feature = Feature {
    name: "ContextMenuAnimationLimiting",
    enabled_by_default: true,
};

/// `omnibox::kComposeboxSkillsContextualTasks`. If enabled, skills are enabled
/// in the composebox/searchbox for Contextual Tasks.
pub const COMPOSEBOX_SKILLS_CONTEXTUAL_TASKS: Feature = Feature {
    name: "ComposeboxSkillsContextualTasks",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxSkillsNtp`. If enabled, skills are enabled in the
/// composebox/searchbox for NTP.
pub const COMPOSEBOX_SKILLS_NTP: Feature = Feature {
    name: "ComposeboxSkillsNtp",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxSkillsOmniboxEverywhere`. If enabled, skills are
/// enabled in the composebox/searchbox for Omnibox Everywhere.
pub const COMPOSEBOX_SKILLS_OMNIBOX_EVERYWHERE: Feature = Feature {
    name: "ComposeboxSkillsOmniboxEverywhere",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxSkillsOmniboxPopup`. If enabled, skills are enabled in
/// the composebox/searchbox for Omnibox Popup.
pub const COMPOSEBOX_SKILLS_OMNIBOX_POPUP: Feature = Feature {
    name: "ComposeboxSkillsOmniboxPopup",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxRichImageSuggestionsRealbox`. If enabled, richer
/// suggestions (e.g. image grids) for tools such as Create Image will be shown
/// in the Realbox Composebox.
pub const COMPOSEBOX_RICH_IMAGE_SUGGESTIONS_REALBOX: Feature = Feature {
    name: "ComposeboxRichImageSuggestionsRealbox",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxRichImageSuggestionsOmnibox`. If enabled, richer
/// suggestions (e.g. image grids) for tools such as Create Image will be shown
/// in the Omnibox Composebox.
pub const COMPOSEBOX_RICH_IMAGE_SUGGESTIONS_OMNIBOX: Feature = Feature {
    name: "ComposeboxRichImageSuggestionsOmnibox",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxPersistentAimButtonRealbox`. If enabled, persists the
/// AIM button in the Realbox Composebox.
pub const COMPOSEBOX_PERSISTENT_AIM_BUTTON_REALBOX: Feature = Feature {
    name: "ComposeboxPersistentAimButtonRealbox",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxPersistentAimButtonOmnibox`. If enabled, persists the
/// AIM button in the Omnibox Composebox.
pub const COMPOSEBOX_PERSISTENT_AIM_BUTTON_OMNIBOX: Feature = Feature {
    name: "ComposeboxPersistentAimButtonOmnibox",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxPersistentAimButtonWithX`. If enabled, shows an X icon
/// on the persistent AIM button. Only effective if the persistent AIM button is
/// also enabled for the surface.
pub const COMPOSEBOX_PERSISTENT_AIM_BUTTON_WITH_X: Feature = Feature {
    name: "ComposeboxPersistentAimButtonWithX",
    enabled_by_default: false,
};

/// `omnibox::kDynamicAimFulfillmentRealbox`. If enabled, dynamically routes
/// Realbox Composebox queries between SRP and AIM based on active tools, models,
/// and inputs.
pub const DYNAMIC_AIM_FULFILLMENT_REALBOX: Feature = Feature {
    name: "DynamicAimFulfillmentRealbox",
    enabled_by_default: false,
};

/// `omnibox::kDynamicAimFulfillmentOmnibox`. If enabled, dynamically routes
/// Omnibox Composebox queries between SRP and AIM based on active tools, models,
/// and inputs.
pub const DYNAMIC_AIM_FULFILLMENT_OMNIBOX: Feature = Feature {
    name: "DynamicAimFulfillmentOmnibox",
    enabled_by_default: false,
};

/// `omnibox::kDynamicAimFulfillmentAndroidOmnibox`. If enabled, dynamically
/// routes Android Omnibox Composebox queries between SRP and AIM.
pub const DYNAMIC_AIM_FULFILLMENT_ANDROID_OMNIBOX: Feature = Feature {
    name: "DynamicAimFulfillmentAndroidOmnibox",
    enabled_by_default: false,
};

/// `omnibox::kDynamicAimFulfillment`. The main switch for dynamic AIM
/// fulfillment, and the settings all surfaces share. A surface uses dynamic AIM
/// fulfillment only if this feature and that surface's feature are both enabled.
pub const DYNAMIC_AIM_FULFILLMENT: Feature = Feature {
    name: "DynamicAimFulfillment",
    enabled_by_default: false,
};

/// `omnibox::kDynamicAimFulfillmentSrpInputMode`: which attached inputs may go
/// to the Search results page. The values are "none", "single_image",
/// "multi_image", "any_combination_images_files",
/// "any_combination_images_files_tabs", "any_combination_images_files_drive" or
/// "any_combination_all_types".
pub const DYNAMIC_AIM_FULFILLMENT_SRP_INPUT_MODE: FeatureParam<&'static str> = FeatureParam {
    feature: &DYNAMIC_AIM_FULFILLMENT,
    name: "srp_input_mode",
    default: "single_image",
};

/// `omnibox::kDynamicAimFulfillmentUseServerInputRules`: whether to use the mode
/// sent by the server, when present, instead of `srp_input_mode`.
pub const DYNAMIC_AIM_FULFILLMENT_USE_SERVER_INPUT_RULES: FeatureParam<bool> = FeatureParam {
    feature: &DYNAMIC_AIM_FULFILLMENT,
    name: "use_server_input_rules",
    default: true,
};

/// `omnibox::kComposeboxRealboxOutsideClick`. If enabled, clicking outside the
/// Realbox Composebox closes the suggestions dropdown and restores page
/// interaction while keeping the Composebox open.
pub const COMPOSEBOX_REALBOX_OUTSIDE_CLICK: Feature = Feature {
    name: "ComposeboxRealboxOutsideClick",
    enabled_by_default: false,
};

/// `omnibox::kSuggestRequestSendsMultifileCgiParam`. If enabled, suggest
/// requests for multifile inputs will include the cinpts CGI param.
pub const SUGGEST_REQUEST_SENDS_MULTIFILE_CGI_PARAM: Feature = Feature {
    name: "SuggestRequestSendsMultifileCgiParam",
    enabled_by_default: true,
};

/// `omnibox::kComposeboxPersonalizedHintText`. If enabled, personalizes the
/// composebox placeholder hint text with the user's given name when browser and
/// AIM identities match.
pub const COMPOSEBOX_PERSONALIZED_HINT_TEXT: Feature = Feature {
    name: "ComposeboxPersonalizedHintText",
    enabled_by_default: false,
};

/// `omnibox::kComposeboxImageFileSizeLimit`. If enabled, enforces a separate
/// maximum file size limit (default 20 MiB) on image uploads in the Composebox.
pub const COMPOSEBOX_IMAGE_FILE_SIZE_LIMIT: Feature = Feature {
    name: "ComposeboxImageFileSizeLimit",
    enabled_by_default: true,
};

/// `omnibox::kComposeboxImageMaxSizeBytes`: the maximum file size in bytes for
/// image uploads when `ComposeboxImageFileSizeLimit` is enabled. The default is
/// 20 MiB.
pub const COMPOSEBOX_IMAGE_MAX_SIZE_BYTES: FeatureParam<i32> = FeatureParam {
    feature: &COMPOSEBOX_IMAGE_FILE_SIZE_LIMIT,
    name: "max_image_size_bytes",
    default: 20 * 1024 * 1024,
};

/// `omnibox::kComposeboxLimitAllImages`. If true, `COMPOSEBOX_IMAGE_MAX_SIZE_BYTES`
/// applies to all image uploads (Option B). If false, it applies only to
/// HEIC/HEIF uploads while other image types fall back to the general
/// attachment size limit (Option A).
pub const COMPOSEBOX_LIMIT_ALL_IMAGES: FeatureParam<bool> = FeatureParam {
    feature: &COMPOSEBOX_IMAGE_FILE_SIZE_LIMIT,
    name: "limit_all_images",
    default: true,
};

/// `omnibox::kComposeboxContextMenuTooltips`. If enabled, tooltips will be shown
/// in the composebox context menu.
pub const COMPOSEBOX_CONTEXT_MENU_TOOLTIPS: Feature = Feature {
    name: "ComposeboxContextMenuTooltips",
    enabled_by_default: true,
};

/// `omnibox::kContextMenuAnimationDailyLimit`: the daily limit for the context
/// menu animation.
pub const CONTEXT_MENU_ANIMATION_DAILY_LIMIT: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXT_MENU_ANIMATION_LIMITING,
    name: "ContextMenuAnimationDailyLimit",
    default: 5,
};

/// `omnibox::kContextMenuAnimationLifetimeLimit`: the lifetime limit for the
/// context menu animation.
pub const CONTEXT_MENU_ANIMATION_LIFETIME_LIMIT: FeatureParam<i32> = FeatureParam {
    feature: &CONTEXT_MENU_ANIMATION_LIMITING,
    name: "ContextMenuAnimationLifetimeLimit",
    default: 20,
};

/// `omnibox::kKeepMenuOpenOnTabSelectForRealbox`. If enabled, the composebox
/// context menu will stay open on selection for realbox.
pub const KEEP_MENU_OPEN_ON_TAB_SELECT_FOR_REALBOX: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXT_MANAGEMENT_IN_COMPOSEBOX,
    name: "KeepMenuOpenOnTabSelectForRealboxComposebox",
    default: false,
};

/// `omnibox::kContextManagementInComposeboxEnableTabDeselection`. If enabled,
/// previously-submitted tabs can be deselected in the composebox context menu.
pub const CONTEXT_MANAGEMENT_IN_COMPOSEBOX_ENABLE_TAB_DESELECTION: FeatureParam<bool> =
    FeatureParam {
        feature: &CONTEXT_MANAGEMENT_IN_COMPOSEBOX,
        name: "enable_tab_deselection",
        default: true,
    };

/// `omnibox::kContextManagementInComposeboxSingleTabMenuItem`. If enabled, the
/// current or recent tab is shown as a standalone menu item at the top of the
/// composebox context menu.
pub const CONTEXT_MANAGEMENT_IN_COMPOSEBOX_SINGLE_TAB_MENU_ITEM: FeatureParam<bool> =
    FeatureParam {
        feature: &CONTEXT_MANAGEMENT_IN_COMPOSEBOX,
        name: "enable_single_tab_menu_item",
        default: true,
    };

/// `omnibox::kContextManagementInComposeboxTabsHeader`. If false, hides the
/// "Tabs" header above the single tab menu item in the composebox context menu.
pub const CONTEXT_MANAGEMENT_IN_COMPOSEBOX_TABS_HEADER: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXT_MANAGEMENT_IN_COMPOSEBOX,
    name: "enable_tabs_header",
    default: true,
};

/// `omnibox::kContextManagementInComposeboxTabStateUnification`. If enabled, tab
/// context state in the composebox is driven by the backend session handle.
pub const CONTEXT_MANAGEMENT_IN_COMPOSEBOX_TAB_STATE_UNIFICATION: FeatureParam<bool> =
    FeatureParam {
        feature: &CONTEXT_MANAGEMENT_IN_COMPOSEBOX,
        name: "enable_tab_state_unification",
        default: true,
    };

/// `omnibox::kContextManagementInComposeboxTabChips`. If enabled, tabs added to
/// the composebox show as tab chips instead of favicon coins.
pub const CONTEXT_MANAGEMENT_IN_COMPOSEBOX_TAB_CHIPS: FeatureParam<bool> = FeatureParam {
    feature: &CONTEXT_MANAGEMENT_IN_COMPOSEBOX,
    name: "enable_tab_chips",
    default: false,
};

/// `omnibox::IsDynamicAimFulfillmentEnabledForRealbox`: whether dynamic AIM
/// fulfillment is enabled for the Realbox Composebox.
pub fn is_dynamic_aim_fulfillment_enabled_for_realbox(features: &FeatureList) -> bool {
    features.is_enabled(&DYNAMIC_AIM_FULFILLMENT)
        && features.is_enabled(&DYNAMIC_AIM_FULFILLMENT_REALBOX)
}

/// `omnibox::IsDynamicAimFulfillmentEnabledForOmnibox`: whether dynamic AIM
/// fulfillment is enabled for the Omnibox Composebox.
pub fn is_dynamic_aim_fulfillment_enabled_for_omnibox(features: &FeatureList) -> bool {
    features.is_enabled(&DYNAMIC_AIM_FULFILLMENT)
        && features.is_enabled(&DYNAMIC_AIM_FULFILLMENT_OMNIBOX)
}

/// `omnibox::IsDynamicAimFulfillmentEnabledForAndroidOmnibox`: whether dynamic
/// AIM fulfillment is enabled for the Android Omnibox Composebox.
pub fn is_dynamic_aim_fulfillment_enabled_for_android_omnibox(features: &FeatureList) -> bool {
    features.is_enabled(&DYNAMIC_AIM_FULFILLMENT)
        && features.is_enabled(&DYNAMIC_AIM_FULFILLMENT_ANDROID_OMNIBOX)
}

/// `omnibox::IsTabDeselectionInComposeboxEnabled`. Requires the parent feature
/// and the parameter to be on.
pub fn is_tab_deselection_in_composebox_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CONTEXT_MANAGEMENT_IN_COMPOSEBOX)
        && CONTEXT_MANAGEMENT_IN_COMPOSEBOX_ENABLE_TAB_DESELECTION.get(features)
}

/// `omnibox::IsContextMenuTooltipsInComposeboxEnabled`.
pub fn is_context_menu_tooltips_in_composebox_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&COMPOSEBOX_CONTEXT_MENU_TOOLTIPS)
}

/// `omnibox::IsSingleTabMenuItemInComposeboxEnabled`. Requires the parent
/// feature and the parameter to be on.
pub fn is_single_tab_menu_item_in_composebox_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CONTEXT_MANAGEMENT_IN_COMPOSEBOX)
        && CONTEXT_MANAGEMENT_IN_COMPOSEBOX_SINGLE_TAB_MENU_ITEM.get(features)
}

/// `omnibox::IsTabStateUnificationInComposeboxEnabled`. Requires the parent
/// feature and the parameter to be on.
pub fn is_tab_state_unification_in_composebox_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CONTEXT_MANAGEMENT_IN_COMPOSEBOX)
        && CONTEXT_MANAGEMENT_IN_COMPOSEBOX_TAB_STATE_UNIFICATION.get(features)
}

/// `omnibox::IsTabChipsInComposeboxEnabled`. Requires the parent feature and
/// the parameter to be on.
pub fn is_tab_chips_in_composebox_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&CONTEXT_MANAGEMENT_IN_COMPOSEBOX)
        && CONTEXT_MANAGEMENT_IN_COMPOSEBOX_TAB_CHIPS.get(features)
}

/// `omnibox::IsComposeboxHeifMimeType`: whether `mime_type` is `image/heic` or
/// `image/heif`, compared without regard to ASCII case.
pub fn is_composebox_heif_mime_type(mime_type: &[u8]) -> bool {
    mime_type.eq_ignore_ascii_case(b"image/heic") || mime_type.eq_ignore_ascii_case(b"image/heif")
}

/// `omnibox::ShouldUseComposeboxImageFileSizeLimit`: whether the image file
/// size limit applies to a file with `mime_type`, or when `is_image` is true.
pub fn should_use_composebox_image_file_size_limit(
    mime_type: &[u8],
    is_image: bool,
    features: &FeatureList,
) -> bool {
    if !features.is_enabled(&COMPOSEBOX_IMAGE_FILE_SIZE_LIMIT)
        || COMPOSEBOX_IMAGE_MAX_SIZE_BYTES.get(features) <= 0
    {
        return false;
    }
    if COMPOSEBOX_LIMIT_ALL_IMAGES.get(features) {
        return is_image || starts_with_image_prefix(mime_type);
    }
    is_composebox_heif_mime_type(mime_type)
}

/// `base::StartsWith(mime_type, "image/", INSENSITIVE_ASCII)`.
fn starts_with_image_prefix(mime_type: &[u8]) -> bool {
    mime_type
        .get(..b"image/".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"image/"))
}

/// `omnibox::GetComposeboxMaxFileSizeBytes`: the largest file size in bytes that
/// is allowed for a file with `mime_type`, or when `is_image` is true, given
/// `max_attachment_size` for general attachments.
pub fn get_composebox_max_file_size_bytes(
    mime_type: &[u8],
    is_image: bool,
    max_attachment_size: u64,
    features: &FeatureList,
) -> u64 {
    if !should_use_composebox_image_file_size_limit(mime_type, is_image, features) {
        return max_attachment_size;
    }
    // The limit is positive here, since `should_use...` returned true.
    let image_limit = COMPOSEBOX_IMAGE_MAX_SIZE_BYTES.get(features);
    max_attachment_size.min(u64::try_from(image_limit).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_aim_fulfillment_off_by_default() {
        let features = FeatureList::default();
        assert!(!is_dynamic_aim_fulfillment_enabled_for_realbox(&features));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_omnibox(&features));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_android_omnibox(
            &features
        ));
    }

    #[test]
    fn dynamic_aim_fulfillment_needs_main_switch() {
        let mut features = FeatureList::default();
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_REALBOX, true);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_OMNIBOX, true);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_ANDROID_OMNIBOX, true);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT, false);
        assert!(!is_dynamic_aim_fulfillment_enabled_for_realbox(&features));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_omnibox(&features));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_android_omnibox(
            &features
        ));
    }

    #[test]
    fn dynamic_aim_fulfillment_needs_surface_feature() {
        let mut features = FeatureList::default();
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT, true);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_REALBOX, true);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_OMNIBOX, false);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_ANDROID_OMNIBOX, false);
        assert!(is_dynamic_aim_fulfillment_enabled_for_realbox(&features));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_omnibox(&features));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_android_omnibox(
            &features
        ));
    }

    #[test]
    fn dynamic_aim_fulfillment_android_omnibox() {
        let mut features = FeatureList::default();
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT, true);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_ANDROID_OMNIBOX, true);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_REALBOX, false);
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT_OMNIBOX, false);
        assert!(is_dynamic_aim_fulfillment_enabled_for_android_omnibox(
            &features
        ));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_realbox(&features));
        assert!(!is_dynamic_aim_fulfillment_enabled_for_omnibox(&features));
    }

    #[test]
    fn dynamic_aim_fulfillment_param_defaults() {
        let mut features = FeatureList::default();
        features.set_enabled(&DYNAMIC_AIM_FULFILLMENT, true);
        assert_eq!(
            DYNAMIC_AIM_FULFILLMENT_SRP_INPUT_MODE.get_string(&features),
            "single_image"
        );
        assert!(DYNAMIC_AIM_FULFILLMENT_USE_SERVER_INPUT_RULES.get(&features));
    }

    #[test]
    fn image_file_size_limit_helpers_default_and_fallback() {
        let attachment_max: u64 = 100 * 1024 * 1024;
        let default_image_max: u64 = 20 * 1024 * 1024;
        let features = FeatureList::default();

        assert!(is_composebox_heif_mime_type(b"image/heic"));
        assert!(is_composebox_heif_mime_type(b"IMAGE/HEIF"));
        assert!(!is_composebox_heif_mime_type(b"image/png"));

        // Default (enabled, limit_all_images=true): all image/* MIME types
        // (including unsupported ones like image/gif) use 20 MiB; PDFs keep
        // 100 MiB.
        assert_eq!(
            get_composebox_max_file_size_bytes(b"image/png", false, attachment_max, &features),
            default_image_max
        );
        assert_eq!(
            get_composebox_max_file_size_bytes(b"image/gif", false, attachment_max, &features),
            default_image_max
        );
        assert_eq!(
            get_composebox_max_file_size_bytes(b"image/heic", false, attachment_max, &features),
            default_image_max
        );
        assert_eq!(
            get_composebox_max_file_size_bytes(
                b"application/pdf",
                false,
                attachment_max,
                &features
            ),
            attachment_max
        );

        // Fallback (limit_all_images=false): only HEIC/HEIF is capped at 20 MiB.
        let mut fallback = FeatureList::default();
        fallback.set_enabled(&COMPOSEBOX_IMAGE_FILE_SIZE_LIMIT, true);
        fallback.set_param(
            &COMPOSEBOX_IMAGE_FILE_SIZE_LIMIT,
            "limit_all_images",
            "false",
        );
        assert_eq!(
            get_composebox_max_file_size_bytes(b"image/heic", true, attachment_max, &fallback),
            default_image_max
        );
        assert_eq!(
            get_composebox_max_file_size_bytes(b"image/png", true, attachment_max, &fallback),
            attachment_max
        );
    }

    #[test]
    fn tab_chips_require_param() {
        let mut features = FeatureList::default();
        features.set_enabled(&CONTEXT_MANAGEMENT_IN_COMPOSEBOX, true);
        assert!(!is_tab_chips_in_composebox_enabled(&features));

        let mut with_param = FeatureList::default();
        with_param.set_enabled(&CONTEXT_MANAGEMENT_IN_COMPOSEBOX, true);
        with_param.set_param(
            &CONTEXT_MANAGEMENT_IN_COMPOSEBOX,
            "enable_tab_chips",
            "true",
        );
        assert!(is_tab_chips_in_composebox_enabled(&with_param));
    }
}
