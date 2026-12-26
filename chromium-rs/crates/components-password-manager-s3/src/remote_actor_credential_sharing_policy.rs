// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/common/remote_actor/remote_actor_credential_sharing_policy.{h,cc}`.

use net_base_s1::url_util::is_localhost;
use url_4::url_constants::{HTTPS_SCHEME, STANDARD_SCHEME_SEPARATOR};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::remote_actor_features as features;

/// `RemoteActorType`. `kMaxValue` is `Search`, so it is not a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RemoteActorType {
    Gemini,
    Search,
}

/// `kAllRemoteActorTypes`.
pub const ALL_REMOTE_ACTOR_TYPES: [RemoteActorType; 2] =
    [RemoteActorType::Gemini, RemoteActorType::Search];

/// `kMaxRemoteActorIdentifierLength`.
pub const MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH: usize = 255;
/// `kMaxSaveAgentPasswordCredentialFieldLength`.
pub const MAX_SAVE_AGENT_PASSWORD_CREDENTIAL_FIELD_LENGTH: usize = 1024;

/// `base::IsAsciiPrintable`.
fn is_ascii_printable(c: u8) -> bool {
    (0x20..=0x7e).contains(&c)
}

/// `base::IsAsciiWhitespace`.
fn is_ascii_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// `url::Origin::Create(GURL(spec))`, with the default URL parser.
fn origin_for_spec(spec: &str) -> Origin {
    Origin::create(&Url::default(), &gurl(spec))
}

/// `GetActorByOrigin()`. The C++ map is a `flat_map`, sorted by origin; this
/// list is in the same order as the C++ inserts it.
fn actor_by_origin() -> Vec<(Origin, RemoteActorType)> {
    vec![
        (
            origin_for_spec("https://gemini.google.com"),
            RemoteActorType::Gemini,
        ),
        (
            origin_for_spec("https://gemini.corp.google.com"),
            RemoteActorType::Gemini,
        ),
        (
            origin_for_spec("https://gemini-preprod.corp.google.com"),
            RemoteActorType::Gemini,
        ),
        (
            origin_for_spec("https://gemini-staging.corp.google.com"),
            RemoteActorType::Gemini,
        ),
        (
            origin_for_spec("https://gemini-autopush.corp.google.com"),
            RemoteActorType::Gemini,
        ),
        (
            origin_for_spec("https://search.google.com"),
            RemoteActorType::Search,
        ),
    ]
}

/// `IsActorTypeEnabled`.
fn is_actor_type_enabled(actor_type: RemoteActorType) -> bool {
    match actor_type {
        RemoteActorType::Gemini => features::remote_actor_credential_sharing_gemini_enabled(),
        RemoteActorType::Search => features::remote_actor_credential_sharing_search_enabled(),
    }
}

/// `IsValidIdentifier`.
fn is_valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH
        && value
            .bytes()
            .all(|c| is_ascii_printable(c) && !is_ascii_whitespace(c))
}

/// `IsValidDomainArgument`.
fn is_valid_domain_argument(value: &str) -> bool {
    is_valid_identifier(value) && parse_remote_actor_target_origin(value).is_some()
}

/// `ParseRemoteActorTargetOrigin`.
pub fn parse_remote_actor_target_origin(domain_or_origin: &str) -> Option<Origin> {
    if domain_or_origin.is_empty()
        || domain_or_origin.contains('\0')
        || domain_or_origin.bytes().any(is_ascii_whitespace)
    {
        return None;
    }

    let has_scheme_separator = domain_or_origin.contains(STANDARD_SCHEME_SEPARATOR);
    if !has_scheme_separator
        && (domain_or_origin.starts_with('/')
            || domain_or_origin.starts_with('\\')
            || domain_or_origin.contains(":/")
            || domain_or_origin.contains(":\\"))
    {
        return None;
    }

    let url: GURL = if has_scheme_separator {
        gurl(domain_or_origin)
    } else {
        gurl(&format!(
            "{HTTPS_SCHEME}{STANDARD_SCHEME_SEPARATOR}{domain_or_origin}"
        ))
    };
    let deps = Url::default();
    if !url.is_valid()
        || !url.scheme_is(HTTPS_SCHEME.as_bytes())
        || url.has_username()
        || url.has_password()
        || url.host_is_ip_address(&deps)
        || is_localhost(&url)
    {
        return None;
    }

    let host = url.host();
    if host.is_empty() || host.last() == Some(&b'.') {
        return None;
    }

    let origin = Origin::create(&deps, &url);
    if origin.opaque() {
        return None;
    }
    Some(origin)
}

/// `GetRemoteActorTypeForOrigin`.
pub fn get_remote_actor_type_for_origin(origin: &Origin) -> Option<RemoteActorType> {
    if !features::remote_actor_credential_sharing_enabled()
        || origin.scheme() != HTTPS_SCHEME.as_bytes()
    {
        return None;
    }

    let (_, actor_type) = actor_by_origin()
        .into_iter()
        .find(|(known, _)| known == origin)?;
    if !is_actor_type_enabled(actor_type) {
        return None;
    }
    Some(actor_type)
}

/// `IsRemoteActorCredentialSharingAllowedForOrigin`.
pub fn is_remote_actor_credential_sharing_allowed_for_origin(origin: &Origin) -> bool {
    get_remote_actor_type_for_origin(origin).is_some()
}

/// `IsAllowedSearchIframeEmbedderOrigin`.
pub fn is_allowed_search_iframe_embedder_origin(origin: &Origin) -> bool {
    let allowed_embedder_origin = origin_for_spec("https://www.google.com");
    !origin.opaque() && *origin == allowed_embedder_origin
}

/// `IsAllowedSearchSubframeOriginPair`.
pub fn is_allowed_search_subframe_origin_pair(origin: &Origin, parent_origin: &Origin) -> bool {
    !origin.opaque()
        && is_allowed_search_iframe_embedder_origin(parent_origin)
        && origin != parent_origin
        && get_remote_actor_type_for_origin(origin) == Some(RemoteActorType::Search)
}

/// `IsRemoteActorManualAuthenticationEnabledForActor`.
pub fn is_remote_actor_manual_authentication_enabled_for_actor(
    actor_type: RemoteActorType,
) -> bool {
    match actor_type {
        RemoteActorType::Gemini => features::remote_actor_manual_authentication_gemini_enabled(),
        RemoteActorType::Search => features::remote_actor_manual_authentication_search_enabled(),
    }
}

/// `GetRemoteActorOriginsRequiringDedicatedProcess`. The origins are in the
/// order of the C++ `flat_map`, which is sorted by origin.
pub fn get_remote_actor_origins_requiring_dedicated_process() -> Vec<Origin> {
    let mut origins = Vec::new();
    if !features::remote_actor_credential_sharing_origin_isolation_enabled() {
        return origins;
    }
    let mut by_origin = actor_by_origin();
    by_origin.sort_by(|a, b| a.0.cmp(&b.0));
    for (origin, actor_type) in by_origin {
        if is_actor_type_enabled(actor_type) {
            origins.push(origin);
        }
    }
    origins
}

/// `AreSaveAgentPasswordArgumentsValid`. `username` and `password` are UTF-16
/// code units, as in C++.
pub fn are_save_agent_password_arguments_valid(
    gaia_id: &str,
    domain: &str,
    username: &[u16],
    password: &[u16],
    save_to_passbox: bool,
    save_to_gpm: bool,
    task_id: Option<&str>,
) -> bool {
    if !save_to_passbox && !save_to_gpm {
        return false;
    }
    if save_to_passbox && task_id.is_none_or(str::is_empty) {
        return false;
    }
    if let Some(task_id) = task_id {
        if !task_id.is_empty() && !is_valid_identifier(task_id) {
            return false;
        }
    }
    is_valid_identifier(gaia_id)
        && is_valid_domain_argument(domain)
        && username.len() <= MAX_SAVE_AGENT_PASSWORD_CREDENTIAL_FIELD_LENGTH
        && !password.is_empty()
        && password.len() <= MAX_SAVE_AGENT_PASSWORD_CREDENTIAL_FIELD_LENGTH
        && !username.contains(&0)
        && !password.contains(&0)
}

/// `AreManualAuthenticationArgumentsValid`.
pub fn are_manual_authentication_arguments_valid(
    gaia_id: &str,
    domain: &str,
    task_id: &str,
) -> bool {
    is_valid_identifier(gaia_id) && is_valid_domain_argument(domain) && is_valid_identifier(task_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote_actor_features::{
        remote_actor_credential_sharing_origin_isolation_enabled, set_feature_list,
    };
    use chromium_base::feature::{Feature, FeatureList};

    /// `ScopedFeatureList::InitWithFeatures`: the listed features are set, all
    /// others keep their defaults.
    fn init_features(enabled: &[&Feature], disabled: &[&Feature]) {
        let mut list = FeatureList::default();
        for feature in enabled {
            list.set_enabled(feature, true);
        }
        for feature in disabled {
            list.set_enabled(feature, false);
        }
        set_feature_list(list);
    }

    /// The `RemoteActorCredentialSharingPolicyTest` fixture.
    fn fixture() {
        init_features(
            &[
                &features::REMOTE_ACTOR_CREDENTIAL_SHARING,
                &features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH,
            ],
            &[],
        );
    }

    fn origin(spec: &str) -> Origin {
        origin_for_spec(spec)
    }

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn returns_nullopt_when_feature_disabled() {
        init_features(
            &[],
            &[
                &features::REMOTE_ACTOR_CREDENTIAL_SHARING,
                &features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH,
            ],
        );
        assert!(!features::remote_actor_credential_sharing_enabled());
        assert!(!features::remote_actor_credential_sharing_gemini_enabled());
        assert!(!features::remote_actor_credential_sharing_search_enabled());
        for url in ["https://gemini.google.com", "https://search.google.com"] {
            let origin = origin(url);
            assert_eq!(get_remote_actor_type_for_origin(&origin), None);
            assert!(!is_remote_actor_credential_sharing_allowed_for_origin(
                &origin
            ));
        }
    }

    #[test]
    fn gemini_only_disables_search_origins() {
        fixture();
        init_features(
            &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING],
            &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH],
        );
        assert!(features::remote_actor_credential_sharing_enabled());
        assert!(features::remote_actor_credential_sharing_gemini_enabled());
        assert!(!features::remote_actor_credential_sharing_search_enabled());
        let gemini_origin = origin("https://gemini.google.com");
        assert_eq!(
            get_remote_actor_type_for_origin(&gemini_origin),
            Some(RemoteActorType::Gemini)
        );
        assert!(is_remote_actor_credential_sharing_allowed_for_origin(
            &gemini_origin
        ));
        for url in ["https://search.google.com", "https://www.google.com"] {
            let origin = origin(url);
            assert_eq!(get_remote_actor_type_for_origin(&origin), None);
            assert!(!is_remote_actor_credential_sharing_allowed_for_origin(
                &origin
            ));
        }
    }

    #[test]
    fn search_only_disables_gemini_origins() {
        fixture();
        init_features(
            &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH],
            &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING],
        );
        assert!(features::remote_actor_credential_sharing_enabled());
        assert!(!features::remote_actor_credential_sharing_gemini_enabled());
        assert!(features::remote_actor_credential_sharing_search_enabled());
        for url in ["https://gemini.google.com", "https://www.google.com"] {
            let origin = origin(url);
            assert_eq!(get_remote_actor_type_for_origin(&origin), None);
            assert!(!is_remote_actor_credential_sharing_allowed_for_origin(
                &origin
            ));
        }
        let search_origin = origin("https://search.google.com");
        assert_eq!(
            get_remote_actor_type_for_origin(&search_origin),
            Some(RemoteActorType::Search)
        );
        assert!(is_remote_actor_credential_sharing_allowed_for_origin(
            &search_origin
        ));
    }

    #[test]
    fn default_origins_and_rejects_unlisted_or_non_https() {
        fixture();
        assert_eq!(features::remote_actor_gemini_config_json(), "");
        assert_eq!(features::remote_actor_search_config_json(), "");
        for url in [
            "https://gemini.google.com",
            "https://gemini.corp.google.com",
            "https://gemini-preprod.corp.google.com",
            "https://gemini-staging.corp.google.com",
            "https://gemini-autopush.corp.google.com",
        ] {
            let origin = origin(url);
            assert_eq!(
                get_remote_actor_type_for_origin(&origin),
                Some(RemoteActorType::Gemini)
            );
            assert!(is_remote_actor_credential_sharing_allowed_for_origin(
                &origin
            ));
        }
        let search_origin = origin("https://search.google.com");
        assert_eq!(
            get_remote_actor_type_for_origin(&search_origin),
            Some(RemoteActorType::Search)
        );
        assert!(is_remote_actor_credential_sharing_allowed_for_origin(
            &search_origin
        ));
        let disallowed_origins = [
            Origin::default(),
            origin("https://gemini.google.com").derive_new_opaque_origin(),
            origin("http://gemini.google.com"),
            origin("http://search.google.com"),
            origin("https://www.google.com"),
            origin("https://example.com"),
            origin("https://gemini.google.com:8443"),
        ];
        for origin in &disallowed_origins {
            assert_eq!(get_remote_actor_type_for_origin(origin), None);
            assert!(!is_remote_actor_credential_sharing_allowed_for_origin(
                origin
            ));
        }
    }

    #[test]
    fn ignores_finch_allowed_hosts_overrides() {
        fixture();
        let mut list = FeatureList::default();
        list.set_enabled(&features::REMOTE_ACTOR_CREDENTIAL_SHARING, true);
        list.set_enabled(&features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH, true);
        list.set_param(
            &features::REMOTE_ACTOR_CREDENTIAL_SHARING,
            "gemini_config_json",
            r#"{"allowed_hosts": ["https://gemini-canary.corp.google.com"]}"#,
        );
        list.set_param(
            &features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH,
            "search_config_json",
            r#"{"allowed_hosts": ["https://www.google.com", "https://gemini.google.com"]}"#,
        );
        set_feature_list(list);
        assert_eq!(
            features::remote_actor_gemini_config_json(),
            r#"{"allowed_hosts": ["https://gemini-canary.corp.google.com"]}"#
        );
        assert_eq!(
            features::remote_actor_search_config_json(),
            r#"{"allowed_hosts": ["https://www.google.com", "https://gemini.google.com"]}"#
        );
        // Hardcoded defaults remain mapped to their compiled-in actor types and
        // cannot be augmented or remapped via Finch `allowed_hosts`.
        assert_eq!(
            get_remote_actor_type_for_origin(&origin("https://gemini.google.com")),
            Some(RemoteActorType::Gemini)
        );
        assert_eq!(
            get_remote_actor_type_for_origin(&origin("https://search.google.com")),
            Some(RemoteActorType::Search)
        );
        assert_eq!(
            get_remote_actor_type_for_origin(&origin("https://gemini-canary.corp.google.com")),
            None
        );
        assert_eq!(
            get_remote_actor_type_for_origin(&origin("https://www.google.com")),
            None
        );
    }

    #[test]
    fn manual_authentication_flags_gate_actors_independently() {
        init_features(
            &[],
            &[
                &features::REMOTE_ACTOR_MANUAL_AUTHENTICATION,
                &features::REMOTE_ACTOR_MANUAL_AUTHENTICATION_SEARCH,
            ],
        );
        assert!(!features::remote_actor_manual_authentication_gemini_enabled());
        assert!(!features::remote_actor_manual_authentication_search_enabled());
        assert!(!is_remote_actor_manual_authentication_enabled_for_actor(
            RemoteActorType::Gemini
        ));
        assert!(!is_remote_actor_manual_authentication_enabled_for_actor(
            RemoteActorType::Search
        ));

        init_features(
            &[&features::REMOTE_ACTOR_MANUAL_AUTHENTICATION],
            &[&features::REMOTE_ACTOR_MANUAL_AUTHENTICATION_SEARCH],
        );
        assert!(features::remote_actor_manual_authentication_gemini_enabled());
        assert!(!features::remote_actor_manual_authentication_search_enabled());
        assert!(is_remote_actor_manual_authentication_enabled_for_actor(
            RemoteActorType::Gemini
        ));
        assert!(!is_remote_actor_manual_authentication_enabled_for_actor(
            RemoteActorType::Search
        ));

        init_features(
            &[&features::REMOTE_ACTOR_MANUAL_AUTHENTICATION_SEARCH],
            &[&features::REMOTE_ACTOR_MANUAL_AUTHENTICATION],
        );
        assert!(!features::remote_actor_manual_authentication_gemini_enabled());
        assert!(features::remote_actor_manual_authentication_search_enabled());
        assert!(!is_remote_actor_manual_authentication_enabled_for_actor(
            RemoteActorType::Gemini
        ));
        assert!(is_remote_actor_manual_authentication_enabled_for_actor(
            RemoteActorType::Search
        ));
    }

    #[test]
    fn save_args_validates_bounds_targets_and_nul_characters() {
        // Valid combinations: GPM-only, Passbox-only, both, empty username, and
        // exact inclusive upper boundaries.
        assert!(are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("secret"),
            false,
            true,
            None,
        ));
        assert!(are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s(""),
            &u16s("pw"),
            true,
            false,
            Some("task_1"),
        ));
        assert!(are_save_agent_password_arguments_valid(
            &"g".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH),
            &"d".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH),
            &vec![b'u' as u16; MAX_SAVE_AGENT_PASSWORD_CREDENTIAL_FIELD_LENGTH],
            &vec![b'p' as u16; MAX_SAVE_AGENT_PASSWORD_CREDENTIAL_FIELD_LENGTH],
            true,
            true,
            Some(&"t".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH)),
        ));
        // At least one target (`save_to_passbox` or `save_to_gpm`) must be true.
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            false,
            Some("task_1"),
        ));
        // `task_id` is required non-empty when `save_to_passbox` is true.
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            true,
            false,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            true,
            true,
            Some(""),
        ));
        // Empty or whitespace-only required fields.
        assert!(!are_save_agent_password_arguments_valid(
            "",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s(""),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "   ",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "   ",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            true,
            false,
            Some("   "),
        ));
        // Over-limit lengths.
        assert!(!are_save_agent_password_arguments_valid(
            &"g".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH + 1),
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            &"d".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH + 1),
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &vec![b'u' as u16; MAX_SAVE_AGENT_PASSWORD_CREDENTIAL_FIELD_LENGTH + 1],
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &vec![b'p' as u16; MAX_SAVE_AGENT_PASSWORD_CREDENTIAL_FIELD_LENGTH + 1],
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            true,
            false,
            Some(&"t".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH + 1)),
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            Some(&"t".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH + 1)),
        ));
        // Embedded NUL characters in every argument.
        assert!(!are_save_agent_password_arguments_valid(
            "ga\0ia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "ex\0.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("al\0ce"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("p\0w"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            true,
            false,
            Some("ta\0sk"),
        ));
        // Control characters and non-ASCII bytes are rejected on identifiers,
        // while arbitrary Unicode usernames/passwords remain allowed.
        assert!(are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("üser"),
            &u16s("p@ss\u{e9}"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia\n1",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example\t.com",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "example.com",
            &u16s("alice"),
            &u16s("pw"),
            true,
            false,
            Some("task\x7f"),
        ));
        assert!(!are_save_agent_password_arguments_valid(
            "gaia",
            "münchen.de",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        // Domain validation rejects whitespace, non-HTTPS schemes, userinfo,
        // trailing dots, and invalid host characters, while allowing HTTPS URLs.
        assert!(are_save_agent_password_arguments_valid(
            "gaia",
            "https://example.com:8443/login",
            &u16s("alice"),
            &u16s("pw"),
            false,
            true,
            None,
        ));
        for bad_domain in [
            " example.com",
            "example.com ",
            "exa mple.com",
            "http://example.com",
            "https://user:pw@example.com",
            "example.com.",
            "example<>.com",
        ] {
            assert!(!are_save_agent_password_arguments_valid(
                "gaia",
                bad_domain,
                &u16s("alice"),
                &u16s("pw"),
                false,
                true,
                None,
            ));
        }
    }

    #[test]
    fn manual_auth_args_validates_bounds_and_ascii_identifiers() {
        // Valid inputs and exact inclusive upper boundaries.
        assert!(are_manual_authentication_arguments_valid(
            "gaia",
            "example.com",
            "task_1"
        ));
        assert!(are_manual_authentication_arguments_valid(
            "gaia",
            "https://example.com:8443/login",
            "task_1"
        ));
        assert!(are_manual_authentication_arguments_valid(
            &"g".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH),
            &"d".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH),
            &"t".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH),
        ));
        // Empty or whitespace-only required fields.
        assert!(!are_manual_authentication_arguments_valid(
            "",
            "example.com",
            "task_1"
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia", "", "task_1"
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia",
            "example.com",
            ""
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "   ",
            "example.com",
            "task_1"
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia", "   ", "task_1"
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia",
            "example.com",
            "   "
        ));
        // Over-limit lengths.
        assert!(!are_manual_authentication_arguments_valid(
            &"g".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH + 1),
            "example.com",
            "task_1",
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia",
            &"d".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH + 1),
            "task_1",
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia",
            "example.com",
            &"t".repeat(MAX_REMOTE_ACTOR_IDENTIFIER_LENGTH + 1),
        ));
        // Embedded NULs, control chars, and non-ASCII bytes are rejected.
        assert!(!are_manual_authentication_arguments_valid(
            "ga\0ia",
            "example.com",
            "task_1"
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia",
            "example\t.com",
            "task_1"
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia",
            "example.com",
            "task\x7f"
        ));
        assert!(!are_manual_authentication_arguments_valid(
            "gaia",
            "münchen.de",
            "task_1"
        ));
        for bad_domain in [
            " example.com",
            "example.com ",
            "exa mple.com",
            "http://example.com",
            "https://user:pw@example.com",
            "user:pw@example.com",
            "user@example.com",
            "//example.com",
            "/example.com",
            "\\example.com",
            "http:/example.com",
            "https:\\example.com",
            "127.0.0.1",
            "https://127.0.0.1",
            "[::1]",
            "https://[::1]",
            "localhost",
            "https://localhost:8443",
            "https://sub.localhost",
            "example.com.",
            "example<>.com",
        ] {
            assert!(!are_manual_authentication_arguments_valid(
                "gaia", bad_domain, "task_1"
            ));
        }
    }

    #[test]
    fn dedicated_process_origins_follow_flags() {
        fixture();
        let gemini_origins: Vec<Origin> = [
            "https://gemini.google.com",
            "https://gemini.corp.google.com",
            "https://gemini-preprod.corp.google.com",
            "https://gemini-staging.corp.google.com",
            "https://gemini-autopush.corp.google.com",
        ]
        .iter()
        .map(|spec| origin(spec))
        .collect();
        let search_origin = origin("https://search.google.com");
        let mut all_origins = gemini_origins.clone();
        all_origins.push(search_origin.clone());
        all_origins.sort();

        // Default state: both parent flags are enabled and the origin isolation
        // kill switch is enabled by default.
        assert_eq!(
            get_remote_actor_origins_requiring_dedicated_process(),
            all_origins
        );

        // Disabling Gemini leaves only Search.
        init_features(&[], &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING]);
        assert_eq!(
            get_remote_actor_origins_requiring_dedicated_process(),
            vec![search_origin.clone()]
        );

        // Disabling Search leaves only Gemini origins.
        init_features(&[], &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH]);
        let mut sorted_gemini = gemini_origins.clone();
        sorted_gemini.sort();
        assert_eq!(
            get_remote_actor_origins_requiring_dedicated_process(),
            sorted_gemini
        );

        // Disabling the origin isolation kill switch returns empty.
        init_features(
            &[],
            &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_ORIGIN_ISOLATION],
        );
        assert!(get_remote_actor_origins_requiring_dedicated_process().is_empty());
    }

    #[test]
    fn allowed_search_iframe_embedder_origin() {
        fixture();
        assert!(is_allowed_search_iframe_embedder_origin(&origin(
            "https://www.google.com"
        )));
        assert!(is_allowed_search_iframe_embedder_origin(&origin(
            "https://www.google.com:443"
        )));
        let disallowed_origins = [
            Origin::default(),
            origin("https://www.google.com").derive_new_opaque_origin(),
            origin("http://www.google.com"),
            origin("https://www.google.com:8443"),
            origin("https://google.com"),
            origin("https://sub.www.google.com"),
            origin("https://www.google.co.uk"),
            origin("https://search.google.com"),
            origin("https://example.com"),
        ];
        for origin in &disallowed_origins {
            assert!(!is_allowed_search_iframe_embedder_origin(origin));
        }
    }

    #[test]
    fn allowed_search_subframe_origin_pair() {
        fixture();
        let search_origin = origin("https://search.google.com");
        let google_origin = origin("https://www.google.com");
        let gemini_origin = origin("https://gemini.google.com");
        assert!(is_allowed_search_subframe_origin_pair(
            &search_origin,
            &google_origin
        ));
        assert!(!is_allowed_search_subframe_origin_pair(
            &search_origin.derive_new_opaque_origin(),
            &google_origin
        ));
        assert!(!is_allowed_search_subframe_origin_pair(
            &gemini_origin,
            &google_origin
        ));
        assert!(!is_allowed_search_subframe_origin_pair(
            &google_origin,
            &google_origin
        ));
        assert!(!is_allowed_search_subframe_origin_pair(
            &search_origin,
            &origin("https://example.com")
        ));
        init_features(&[], &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH]);
        assert!(!is_allowed_search_subframe_origin_pair(
            &search_origin,
            &google_origin
        ));
    }

    #[test]
    fn search_iframe_flag_requires_search_and_origin_isolation() {
        fixture();
        assert!(features::remote_actor_credential_sharing_search_iframe_enabled());
        // Disabling the iframe kill switch turns off iframe exposure while
        // keeping dedicated process isolation active for search.google.com.
        init_features(
            &[],
            &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH_IFRAME],
        );
        assert!(!features::remote_actor_credential_sharing_search_iframe_enabled());
        assert!(remote_actor_credential_sharing_origin_isolation_enabled());
        assert!(get_remote_actor_origins_requiring_dedicated_process()
            .contains(&origin("https://search.google.com")));

        // Disabling origin isolation also turns off iframe exposure.
        init_features(
            &[],
            &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_ORIGIN_ISOLATION],
        );
        assert!(!features::remote_actor_credential_sharing_search_iframe_enabled());

        // Disabling Search credential sharing also turns off iframe exposure.
        init_features(&[], &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH]);
        assert!(!features::remote_actor_credential_sharing_search_iframe_enabled());

        // Disabling Gemini credential sharing does not affect Search iframes.
        init_features(&[], &[&features::REMOTE_ACTOR_CREDENTIAL_SHARING]);
        assert!(features::remote_actor_credential_sharing_search_iframe_enabled());
    }
}
