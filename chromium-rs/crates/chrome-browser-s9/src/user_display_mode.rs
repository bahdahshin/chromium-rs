// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Functions of `chrome/browser/web_applications/user_display_mode.h`: conversion
//! between the mojom and the sync `UserDisplayMode`, and the choice of the
//! platform-specific field of `WebAppSpecifics`.
//!
//! The C++ chooses the ChromeOS field or the default field with
//! `BUILDFLAG(IS_CHROMEOS)`. Here each function has a `_for_platform` variant
//! that takes the platform as an argument, so both sides are ported. The
//! functions without the suffix use the Linux side, which is what this port
//! builds for.

use chromium_proto::components::sync::protocol::web_app_specifics::{
    WebAppSpecifics, WebAppSpecifics_UserDisplayMode,
};

/// `web_app::mojom::UserDisplayMode`, from
/// `chrome/browser/web_applications/mojom/user_display_mode.mojom`. No crate
/// provides the generated type, so the three values are written here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UserDisplayMode {
    /// The user prefers that the web app open in a browser context, like a tab.
    Browser = 0,
    /// The user prefers the web app open in a standalone window experience.
    Standalone = 1,
    /// The user wants the web app to open in a standalone window experience with
    /// tabs.
    Tabbed = 2,
}

/// `ToWebAppSpecificsUserDisplayMode`: the sync value of a mojom value.
pub fn to_web_app_specifics_user_display_mode(
    user_display_mode: UserDisplayMode,
) -> WebAppSpecifics_UserDisplayMode {
    match user_display_mode {
        UserDisplayMode::Browser => WebAppSpecifics_UserDisplayMode::BROWSER,
        UserDisplayMode::Tabbed => WebAppSpecifics_UserDisplayMode::TABBED,
        UserDisplayMode::Standalone => WebAppSpecifics_UserDisplayMode::STANDALONE,
    }
}

/// `ToMojomUserDisplayMode`: the mojom value of a sync value. Unknown values and
/// `UNSPECIFIED` become `Standalone`.
pub fn to_mojom_user_display_mode(
    display_mode: WebAppSpecifics_UserDisplayMode,
) -> UserDisplayMode {
    match display_mode {
        WebAppSpecifics_UserDisplayMode::BROWSER => UserDisplayMode::Browser,
        WebAppSpecifics_UserDisplayMode::TABBED => UserDisplayMode::Tabbed,
        // Default to standalone for STANDALONE, UNSPECIFIED and values this
        // version does not know.
        _ => UserDisplayMode::Standalone,
    }
}

/// `ResolvePlatformSpecificUserDisplayMode` for a platform. The platform field
/// is used if it is set, else the default field, else `STANDALONE`. The ChromeOS
/// field is read only on ChromeOS.
pub fn resolve_platform_specific_user_display_mode_for_platform(
    sync_proto: &WebAppSpecifics,
    is_chromeos: bool,
) -> WebAppSpecifics_UserDisplayMode {
    let resolved_default_udm = if sync_proto.has_user_display_mode_default() {
        sync_proto.user_display_mode_default()
    } else {
        WebAppSpecifics_UserDisplayMode::STANDALONE
    };
    if is_chromeos {
        if sync_proto.has_user_display_mode_cros() {
            sync_proto.user_display_mode_cros()
        } else {
            resolved_default_udm
        }
    } else {
        resolved_default_udm
    }
}

/// `ResolvePlatformSpecificUserDisplayMode`, for the Linux side.
pub fn resolve_platform_specific_user_display_mode(
    sync_proto: &WebAppSpecifics,
) -> WebAppSpecifics_UserDisplayMode {
    resolve_platform_specific_user_display_mode_for_platform(sync_proto, false)
}

/// `SetPlatformSpecificUserDisplayMode` for a platform: sets the ChromeOS field on
/// ChromeOS, else the default field.
pub fn set_platform_specific_user_display_mode_for_platform(
    user_display_mode: WebAppSpecifics_UserDisplayMode,
    sync_proto: &mut WebAppSpecifics,
    is_chromeos: bool,
) {
    if is_chromeos {
        sync_proto.user_display_mode_cros = Some(user_display_mode);
    } else {
        sync_proto.user_display_mode_default = Some(user_display_mode);
    }
}

/// `SetPlatformSpecificUserDisplayMode`, for the Linux side.
pub fn set_platform_specific_user_display_mode(
    user_display_mode: WebAppSpecifics_UserDisplayMode,
    sync_proto: &mut WebAppSpecifics,
) {
    set_platform_specific_user_display_mode_for_platform(user_display_mode, sync_proto, false);
}

/// `HasCurrentPlatformUserDisplayMode` for a platform: whether the field of that
/// platform is set.
pub fn has_current_platform_user_display_mode_for_platform(
    sync_proto: &WebAppSpecifics,
    is_chromeos: bool,
) -> bool {
    if is_chromeos {
        sync_proto.has_user_display_mode_cros()
    } else {
        sync_proto.has_user_display_mode_default()
    }
}

/// `HasCurrentPlatformUserDisplayMode`, for the Linux side.
pub fn has_current_platform_user_display_mode(sync_proto: &WebAppSpecifics) -> bool {
    has_current_platform_user_display_mode_for_platform(sync_proto, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mojom_values_convert_to_the_sync_values() {
        assert_eq!(
            to_web_app_specifics_user_display_mode(UserDisplayMode::Browser),
            WebAppSpecifics_UserDisplayMode::BROWSER
        );
        assert_eq!(
            to_web_app_specifics_user_display_mode(UserDisplayMode::Tabbed),
            WebAppSpecifics_UserDisplayMode::TABBED
        );
        assert_eq!(
            to_web_app_specifics_user_display_mode(UserDisplayMode::Standalone),
            WebAppSpecifics_UserDisplayMode::STANDALONE
        );
    }

    #[test]
    fn sync_values_convert_to_mojom_values() {
        assert_eq!(
            to_mojom_user_display_mode(WebAppSpecifics_UserDisplayMode::BROWSER),
            UserDisplayMode::Browser
        );
        assert_eq!(
            to_mojom_user_display_mode(WebAppSpecifics_UserDisplayMode::TABBED),
            UserDisplayMode::Tabbed
        );
        assert_eq!(
            to_mojom_user_display_mode(WebAppSpecifics_UserDisplayMode::STANDALONE),
            UserDisplayMode::Standalone
        );
        assert_eq!(
            to_mojom_user_display_mode(WebAppSpecifics_UserDisplayMode::UNSPECIFIED),
            UserDisplayMode::Standalone
        );
        assert_eq!(
            to_mojom_user_display_mode(WebAppSpecifics_UserDisplayMode(99)),
            UserDisplayMode::Standalone
        );
    }

    #[test]
    fn every_mojom_value_round_trips() {
        for mode in [
            UserDisplayMode::Browser,
            UserDisplayMode::Standalone,
            UserDisplayMode::Tabbed,
        ] {
            assert_eq!(
                to_mojom_user_display_mode(to_web_app_specifics_user_display_mode(mode)),
                mode
            );
        }
    }

    #[test]
    fn resolve_falls_back_to_default_then_standalone() {
        let mut proto = WebAppSpecifics::default();
        assert_eq!(
            resolve_platform_specific_user_display_mode(&proto),
            WebAppSpecifics_UserDisplayMode::STANDALONE
        );
        proto.user_display_mode_default = Some(WebAppSpecifics_UserDisplayMode::BROWSER);
        assert_eq!(
            resolve_platform_specific_user_display_mode(&proto),
            WebAppSpecifics_UserDisplayMode::BROWSER
        );
        // The ChromeOS field is not read on the Linux side.
        proto.user_display_mode_cros = Some(WebAppSpecifics_UserDisplayMode::TABBED);
        assert_eq!(
            resolve_platform_specific_user_display_mode(&proto),
            WebAppSpecifics_UserDisplayMode::BROWSER
        );
        assert_eq!(
            resolve_platform_specific_user_display_mode_for_platform(&proto, true),
            WebAppSpecifics_UserDisplayMode::TABBED
        );
    }

    #[test]
    fn resolve_on_chromeos_without_the_cros_field_uses_the_default() {
        let proto = WebAppSpecifics {
            user_display_mode_default: Some(WebAppSpecifics_UserDisplayMode::TABBED),
            ..Default::default()
        };
        assert_eq!(
            resolve_platform_specific_user_display_mode_for_platform(&proto, true),
            WebAppSpecifics_UserDisplayMode::TABBED
        );
    }

    #[test]
    fn set_writes_the_field_of_the_platform() {
        let mut linux = WebAppSpecifics::default();
        set_platform_specific_user_display_mode(
            WebAppSpecifics_UserDisplayMode::BROWSER,
            &mut linux,
        );
        assert_eq!(
            linux.user_display_mode_default,
            Some(WebAppSpecifics_UserDisplayMode::BROWSER)
        );
        assert_eq!(linux.user_display_mode_cros, None);

        let mut chromeos = WebAppSpecifics::default();
        set_platform_specific_user_display_mode_for_platform(
            WebAppSpecifics_UserDisplayMode::TABBED,
            &mut chromeos,
            true,
        );
        assert_eq!(
            chromeos.user_display_mode_cros,
            Some(WebAppSpecifics_UserDisplayMode::TABBED)
        );
        assert_eq!(chromeos.user_display_mode_default, None);
    }

    #[test]
    fn has_checks_the_field_of_the_platform() {
        let mut proto = WebAppSpecifics::default();
        assert!(!has_current_platform_user_display_mode(&proto));
        proto.user_display_mode_cros = Some(WebAppSpecifics_UserDisplayMode::TABBED);
        assert!(!has_current_platform_user_display_mode(&proto));
        assert!(has_current_platform_user_display_mode_for_platform(
            &proto, true
        ));
        proto.user_display_mode_default = Some(WebAppSpecifics_UserDisplayMode::UNSPECIFIED);
        assert!(has_current_platform_user_display_mode(&proto));
    }
}
