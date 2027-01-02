// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The identity providers of the extensible enterprise SSO, and the ids of
//! their platform SSO extensions.
//!
//! Port of `chrome/browser/enterprise/platform_auth/extensible_enterprise_sso_metadata.{h,cc}`.

/// `kMicrosoftIdentityProvider`.
pub const MICROSOFT_IDENTITY_PROVIDER: &str = "microsoft";
/// `kMicrosoftSsoExtensionId`.
pub const MICROSOFT_SSO_EXTENSION_ID: &str = "com.microsoft.CompanyPortalMac.ssoextension";
/// `kMicrosoftSsoTeamId`.
pub const MICROSOFT_SSO_TEAM_ID: &str = "UBF8T346G9";
/// `kOktaIdentityProvider`.
pub const OKTA_IDENTITY_PROVIDER: &str = "okta";
/// `kOktaSsoExtensionId`.
pub const OKTA_SSO_EXTENSION_ID: &str = "com.okta.mobile.auth-service-extension";
/// `kOktaSsoTeamId`.
pub const OKTA_SSO_TEAM_ID: &str = "B7F62B65BN";
/// `kPingIdentityProvider`.
pub const PING_IDENTITY_PROVIDER: &str = "ping";
/// `kPingSsoExtensionId`.
pub const PING_SSO_EXTENSION_ID: &str = "com.pingidentity.pingid.desktop.pingssoe";
/// `kPingSsoTeamId`.
pub const PING_SSO_TEAM_ID: &str = "6U3RF4C84N";

/// `SsoExtensionMetadata`: one supported identity provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SsoExtensionMetadata {
    /// The name of the identity provider. This must match with the
    /// ExtensibleEnterpriseSSOBlocklist policy definition.
    pub idp_name: &'static str,
    /// The team identifier entry from the MDM payload configuring the extension.
    pub team_id: &'static str,
    /// The extension identifier entry from the MDM payload configuring the
    /// extension.
    pub extension_id: &'static str,
}

/// `kSupportedIdPs`: sorted by `idp_name`.
static SUPPORTED_IDPS: [SsoExtensionMetadata; 3] = [
    SsoExtensionMetadata {
        idp_name: MICROSOFT_IDENTITY_PROVIDER,
        team_id: MICROSOFT_SSO_TEAM_ID,
        extension_id: MICROSOFT_SSO_EXTENSION_ID,
    },
    SsoExtensionMetadata {
        idp_name: OKTA_IDENTITY_PROVIDER,
        team_id: OKTA_SSO_TEAM_ID,
        extension_id: OKTA_SSO_EXTENSION_ID,
    },
    SsoExtensionMetadata {
        idp_name: PING_IDENTITY_PROVIDER,
        team_id: PING_SSO_TEAM_ID,
        extension_id: PING_SSO_EXTENSION_ID,
    },
];

/// `GetSupportedIdentityProviders`.
pub fn get_supported_identity_providers() -> &'static [SsoExtensionMetadata] {
    &SUPPORTED_IDPS
}

/// `FindSsoExtensionMetadata`: the provider whose team id and extension id
/// both match, or `None`.
pub fn find_sso_extension_metadata(
    team_id: &str,
    extension_id: &str,
) -> Option<&'static SsoExtensionMetadata> {
    get_supported_identity_providers()
        .iter()
        .find(|extension| team_id == extension.team_id && extension_id == extension.extension_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const UNKNOWN_ID: &str = "UNKNOWN_ID";

    #[test]
    fn finds_every_supported_idp() {
        for expected in get_supported_identity_providers() {
            let found = find_sso_extension_metadata(expected.team_id, expected.extension_id);
            assert_eq!(found.map(|f| f.idp_name), Some(expected.idp_name));
        }
    }

    #[test]
    fn finds_okta() {
        let found = find_sso_extension_metadata(OKTA_SSO_TEAM_ID, OKTA_SSO_EXTENSION_ID);
        assert_eq!(found.map(|f| f.idp_name), Some(OKTA_IDENTITY_PROVIDER));
    }

    #[test]
    fn finds_microsoft() {
        let found = find_sso_extension_metadata(MICROSOFT_SSO_TEAM_ID, MICROSOFT_SSO_EXTENSION_ID);
        assert_eq!(found.map(|f| f.idp_name), Some(MICROSOFT_IDENTITY_PROVIDER));
    }

    #[test]
    fn finds_ping() {
        let found = find_sso_extension_metadata(PING_SSO_TEAM_ID, PING_SSO_EXTENSION_ID);
        assert_eq!(found.map(|f| f.idp_name), Some(PING_IDENTITY_PROVIDER));
    }

    #[test]
    fn mismatched_ids_return_none() {
        assert!(
            find_sso_extension_metadata(OKTA_SSO_TEAM_ID, MICROSOFT_SSO_EXTENSION_ID).is_none()
        );
        assert!(
            find_sso_extension_metadata(MICROSOFT_SSO_TEAM_ID, OKTA_SSO_EXTENSION_ID).is_none()
        );
        assert!(find_sso_extension_metadata(PING_SSO_TEAM_ID, OKTA_SSO_EXTENSION_ID).is_none());
        assert!(find_sso_extension_metadata(OKTA_SSO_TEAM_ID, PING_SSO_EXTENSION_ID).is_none());
        assert!(
            find_sso_extension_metadata(PING_SSO_TEAM_ID, MICROSOFT_SSO_EXTENSION_ID).is_none()
        );
        assert!(
            find_sso_extension_metadata(MICROSOFT_SSO_TEAM_ID, PING_SSO_EXTENSION_ID).is_none()
        );
    }

    #[test]
    fn unknown_ids_return_none() {
        assert!(find_sso_extension_metadata(UNKNOWN_ID, OKTA_SSO_EXTENSION_ID).is_none());
        assert!(find_sso_extension_metadata(OKTA_SSO_TEAM_ID, UNKNOWN_ID).is_none());
        assert!(find_sso_extension_metadata(UNKNOWN_ID, UNKNOWN_ID).is_none());
    }

    #[test]
    fn supported_idps_are_the_three_names() {
        let expected: BTreeSet<&str> = [
            MICROSOFT_IDENTITY_PROVIDER,
            OKTA_IDENTITY_PROVIDER,
            PING_IDENTITY_PROVIDER,
        ]
        .into_iter()
        .collect();
        let actual: BTreeSet<&str> = get_supported_identity_providers()
            .iter()
            .map(|data| data.idp_name)
            .collect();
        assert_eq!(expected, actual);
        assert_eq!(expected.len(), get_supported_identity_providers().len());
    }

    #[test]
    fn supported_idps_are_sorted_and_unique() {
        for pair in get_supported_identity_providers().windows(2) {
            assert!(pair[0].idp_name < pair[1].idp_name);
        }
    }
}
