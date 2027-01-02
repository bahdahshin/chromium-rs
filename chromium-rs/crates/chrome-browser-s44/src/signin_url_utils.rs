// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/signin/signin_url_utils.h` and `.cc`.
//!
//! The C++ code is compiled only when `BUILDFLAG(ENABLE_DICE_SUPPORT)` is on.
//! It is on for the Linux desktop build that this crate ports, so the code is
//! not conditional here.

use chromium_base::strings::string_to_int;
use net_base_s1::url_util::{append_query_parameter, get_value_for_key_in_query};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `kStyleParamKey`.
const STYLE_PARAM_KEY: &str = "style";

/// `ProfileCustomizationStyle`. The values are the ones used in the URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileCustomizationStyle {
    /// Customization of a newly created signed-in profile.
    SignedInProfileCreation = 0,
    /// Customization of a newly created signed-out profile.
    SignedOutProfileCreation = 1,
    /// Editing of an existing profile.
    EditProfile = 2,
}

impl ProfileCustomizationStyle {
    /// The value of the entry with `value`, or `None` if there is no such entry.
    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::SignedInProfileCreation),
            1 => Some(Self::SignedOutProfileCreation),
            2 => Some(Self::EditProfile),
            _ => None,
        }
    }
}

/// `GetProfileCustomizationStyle(url)`.
///
/// The signed-in profile creation style is used if the parameter is missing.
/// A value that is not an entry of the enum also gives that style, since the
/// Rust enum cannot hold it.
pub fn get_profile_customization_style(url: &GURL) -> ProfileCustomizationStyle {
    let default = ProfileCustomizationStyle::SignedInProfileCreation;
    let Some(style_bytes) = get_value_for_key_in_query(url, STYLE_PARAM_KEY) else {
        return default;
    };
    let Ok(style_str) = std::str::from_utf8(&style_bytes) else {
        return default;
    };
    match string_to_int::<i32>(style_str) {
        Some(style_int) => ProfileCustomizationStyle::from_value(style_int).unwrap_or(default),
        None => default,
    }
}

/// `IsProfileCreationStyle(style)`.
pub fn is_profile_creation_style(style: ProfileCustomizationStyle) -> bool {
    match style {
        ProfileCustomizationStyle::SignedInProfileCreation
        | ProfileCustomizationStyle::SignedOutProfileCreation => true,
        ProfileCustomizationStyle::EditProfile => false,
    }
}

/// `AppendProfileCustomizationQueryParams(url, style)`.
pub fn append_profile_customization_query_params(
    url: &GURL,
    style: ProfileCustomizationStyle,
) -> GURL {
    append_query_parameter(
        &Url::default(),
        url,
        STYLE_PARAM_KEY,
        &(style as i32).to_string(),
    )
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::*;

    const PROFILE_CUSTOMIZATION_URL: &str = "chrome://profile-customization";
    const PROFILE_CUSTOMIZATION_HOST: &str = "profile-customization";

    #[test]
    fn parse_parameterless_profile_customization_url() {
        let url = gurl(PROFILE_CUSTOMIZATION_URL);
        assert_eq!(
            ProfileCustomizationStyle::SignedInProfileCreation,
            get_profile_customization_style(&url)
        );
    }

    #[test]
    fn get_and_parse_url() {
        // Default version.
        let mut url = append_profile_customization_query_params(
            &gurl(PROFILE_CUSTOMIZATION_URL),
            ProfileCustomizationStyle::SignedInProfileCreation,
        );
        assert!(url.is_valid());
        assert_eq!(url.get_host(), PROFILE_CUSTOMIZATION_HOST.as_bytes());
        assert_eq!(
            ProfileCustomizationStyle::SignedInProfileCreation,
            get_profile_customization_style(&url)
        );

        // Profile Creation version.
        url = append_profile_customization_query_params(
            &gurl(PROFILE_CUSTOMIZATION_URL),
            ProfileCustomizationStyle::SignedOutProfileCreation,
        );
        assert!(url.is_valid());
        assert_eq!(url.get_host(), PROFILE_CUSTOMIZATION_HOST.as_bytes());
        assert_eq!(
            ProfileCustomizationStyle::SignedOutProfileCreation,
            get_profile_customization_style(&url)
        );

        // Edit profile version.
        url = append_profile_customization_query_params(
            &gurl(PROFILE_CUSTOMIZATION_URL),
            ProfileCustomizationStyle::EditProfile,
        );
        assert!(url.is_valid());
        assert_eq!(url.get_host(), PROFILE_CUSTOMIZATION_HOST.as_bytes());
        assert_eq!(
            ProfileCustomizationStyle::EditProfile,
            get_profile_customization_style(&url)
        );
    }

    #[test]
    fn is_profile_creation_style_values() {
        assert!(is_profile_creation_style(
            ProfileCustomizationStyle::SignedInProfileCreation
        ));
        assert!(is_profile_creation_style(
            ProfileCustomizationStyle::SignedOutProfileCreation
        ));
        assert!(!is_profile_creation_style(
            ProfileCustomizationStyle::EditProfile
        ));
    }
}
