// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/well_known_change_password/well_known_change_password_util.h`
//! and `.cc`: the `/.well-known/change-password` URL and its helpers.

use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// `kWellKnownChangePasswordPath`.
pub const WELL_KNOWN_CHANGE_PASSWORD_PATH: &str = "/.well-known/change-password";

/// `kWellKnownNotExistingResourcePath`.
pub const WELL_KNOWN_NOT_EXISTING_RESOURCE_PATH: &str =
    "/.well-known/resource-that-should-not-exist-whose-status-code-should-not-be-200";

/// `WellKnownChangePasswordResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WellKnownChangePasswordResult {
    /// `kFallbackToOriginUrl`.
    FallbackToOriginUrl = 0,
    /// `kFallbackToOverrideUrl`.
    FallbackToOverrideUrl = 1,
    /// `kUsedWellKnownChangePassword`.
    UsedWellKnownChangePassword = 2,
}

impl WellKnownChangePasswordResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UsedWellKnownChangePassword;
}

/// `IsWellKnownChangePasswordUrl(url, scheme_is_http_or_https)`. With
/// `None`, the scheme of `url` decides.
pub fn is_well_known_change_password_url(
    url: &GURL,
    scheme_is_http_or_https: Option<bool>,
) -> bool {
    if !url.is_valid() {
        return false;
    }
    if !scheme_is_http_or_https.unwrap_or_else(|| url.scheme_is_http_or_https()) {
        return false;
    }
    if !url.has_path() {
        return false;
    }
    let mut path = url.path_for_request_piece();
    // Remove one trailing slash, if there is one.
    if let Some(stripped) = path.strip_suffix(b"/") {
        path = stripped;
    }
    path == WELL_KNOWN_CHANGE_PASSWORD_PATH.as_bytes()
}

/// `CreateChangePasswordUrl(url)`: the origin of `url` with the well-known
/// path. `None` for an invalid URL or a scheme other than http and https.
pub fn create_change_password_url(url: &GURL) -> Option<GURL> {
    if !url.is_valid() || !url.scheme_is_http_or_https() {
        return None;
    }
    let deps = Url::default();
    let mut replacements = Replacements::<u8>::default();
    replacements.set_path_str(WELL_KNOWN_CHANGE_PASSWORD_PATH.as_bytes());
    Some(
        url.deprecated_get_origin_as_url(&deps)
            .replace_components(&deps, &replacements),
    )
}

/// `CreateWellKnownNonExistingResourceURL(url)`: `url` with the path of a
/// well-known resource that must not exist.
pub fn create_well_known_non_existing_resource_url(url: &GURL) -> GURL {
    let deps = Url::default();
    let mut replacement = Replacements::<u8>::default();
    replacement.set_path_str(WELL_KNOWN_NOT_EXISTING_RESOURCE_PATH.as_bytes());
    url.replace_components(&deps, &replacement)
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn is_well_known_change_password_url_test() {
        assert!(is_well_known_change_password_url(
            &gurl("https://google.com/.well-known/change-password"),
            None
        ));
        assert!(is_well_known_change_password_url(
            &gurl("https://google.com/.well-known/change-password/"),
            None
        ));
        assert!(!is_well_known_change_password_url(
            &gurl("https://google.com/.well-known/time"),
            None
        ));
        assert!(!is_well_known_change_password_url(
            &gurl("https://google.com/foo"),
            None
        ));
        assert!(!is_well_known_change_password_url(
            &gurl("chrome://settings/"),
            None
        ));
        assert!(!is_well_known_change_password_url(
            &gurl("mailto:?subject=test"),
            None
        ));
    }

    #[test]
    fn is_well_known_change_password_url_scheme_override_test() {
        // With the scheme given by the caller, the URL's own scheme is ignored.
        assert!(is_well_known_change_password_url(
            &gurl("chrome://settings/.well-known/change-password"),
            Some(true)
        ));
        assert!(!is_well_known_change_password_url(
            &gurl("https://google.com/.well-known/change-password"),
            Some(false)
        ));
    }

    #[test]
    fn create_change_password_url_test() {
        assert_eq!(
            create_change_password_url(&gurl("https://example.com/some-path")),
            Some(gurl("https://example.com/.well-known/change-password"))
        );
        assert_eq!(
            create_change_password_url(&gurl("http://example.com/some-path")),
            Some(gurl("http://example.com/.well-known/change-password"))
        );
        assert_eq!(create_change_password_url(&gurl("chrome://flags/")), None);
        assert_eq!(
            create_change_password_url(&gurl("ftp://example.com/")),
            None
        );
        assert_eq!(
            create_change_password_url(&gurl("file:///etc/passwd")),
            None
        );
        assert_eq!(
            create_change_password_url(&gurl("javascript:alert(1)")),
            None
        );
        assert_eq!(
            create_change_password_url(&gurl("filesystem:https://example.com/temporary/foo")),
            None
        );
        assert_eq!(
            create_change_password_url(&gurl("blob:https://example.com/uuid")),
            None
        );
        assert_eq!(create_change_password_url(&gurl("invalid")), None);
        assert_eq!(create_change_password_url(&GURL::default()), None);
    }

    #[test]
    fn create_well_known_non_existing_resource_url_test() {
        assert_eq!(
            create_well_known_non_existing_resource_url(&gurl("https://google.com")),
            gurl(
                "https://google.com/.well-known/\
                 resource-that-should-not-exist-whose-status-code-should-not-be-200"
            )
        );
        assert_eq!(
            create_well_known_non_existing_resource_url(&gurl("https://foo.google.com/bar")),
            gurl(
                "https://foo.google.com/.well-known/\
                 resource-that-should-not-exist-whose-status-code-should-not-be-200"
            )
        );
    }
}
