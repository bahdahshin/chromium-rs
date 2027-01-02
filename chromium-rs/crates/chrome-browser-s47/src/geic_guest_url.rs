// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/gemini_enterprise/geic_guest_url.h` and `.cc`:
//! the validated Gemini Enterprise guest URL of the side panel, its sources
//! (switch, policy, Finch), the canonicalization of landing URLs, and the
//! classification of the web client.
//!
//! The RE2 patterns of the C++ are written as small matchers that accept the
//! same strings.

use net_base_s1::url_util::{append_or_replace_query_parameter, get_value_for_key_in_query};
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

use crate::geic_url_allowlist::{
    gurl_from_bytes, host_of, is_allowed_gemini_enterprise_host,
    is_allowed_gemini_enterprise_pre_production_host, matches_host_pattern,
    parse_pre_production_workforce_auth_portal_url, parse_workforce_auth_portal_url, path_of,
    WorkforceAuthPortalInfo, WORKFORCE_PROVIDER_QUERY_PARAM,
};

const SIDE_PANEL_PATH: &str = "/side-panel";
const WORK_MOUNT_SEGMENT: &str = "work";
const GEMINI_ENTERPRISE_MOUNT_SEGMENT: &str = "gemini-enterprise";
const USER_MOUNT_SEGMENT: &str = "u";
const HOME_CID_MARKER: &str = "/home/cid/";

/// The URL functions of the ported `url` crates, with the default IDNA setting.
fn deps() -> Url<'static> {
    Url::default()
}

/// Identifies which Gemini Enterprise web client is loaded in the side panel,
/// classified from the configured guest URL path shape and bare `/side-panel`
/// host (or from the committed navigation URL when the configured guest URL is
/// a bare root `/`).
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
///
/// `LINT.IfChange(GeicGuestClientType)`, `enums.xml:GeicGuestClientType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum GeicGuestClientType {
    /// Reserved default value; never emitted.
    Unspecified = 0,
    Classic = 1,
    GeminiAgent = 2,
    /// Valid configured GE guest URL whose path/host matches neither client.
    Unrecognized = 3,
}

impl GeicGuestClientType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Unrecognized;
}

/// Configuration source that produced a [`GeicGuestUrl`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestUrlSource {
    Switch,
    Policy,
    Finch,
}

/// Reason a guest URL source did not produce a usable [`GeicGuestUrl`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestUrlError {
    /// The source is not set.
    Unset,
    /// The source is set, but to an unparsable or disallowed URL.
    Invalid,
}

/// Returns true if `path` is a canonical Gemini Enterprise side-panel path
/// (`/side-panel` or `<prefix>/side-panel`).
pub fn is_side_panel_path(path: &str) -> bool {
    path.ends_with(SIDE_PANEL_PATH)
}

/// Returns true if `host` is a single-label pre-production enterprise host such
/// as `enterprise-autopush.gemini.google.com`.
fn is_pre_production_enterprise_google_com_host(host: &str) -> bool {
    matches_host_pattern(host, "enterprise-", ".gemini.google.com")
}

/// Returns the client type for bare `/side-panel` from `host`. Root catch-all
/// enterprise hosts (`enterprise.gemini.{google.com,cloud.google}`,
/// `enterprise-<env>.gemini.google.com`, and `gemini.cloud.google`) serve Gemini
/// Agent at bare `/side-panel`; `gemini.google.com` routes away from GE Classic;
/// remaining hosts default to GE Classic.
fn get_bare_side_panel_client_type(host: &str) -> GeicGuestClientType {
    match host {
        "enterprise.gemini.cloud.google"
        | "enterprise.gemini.google.com"
        | "gemini.cloud.google" => GeicGuestClientType::GeminiAgent,
        "gemini.google.com" => GeicGuestClientType::Unrecognized,
        _ if is_pre_production_enterprise_google_com_host(host) => GeicGuestClientType::GeminiAgent,
        _ => GeicGuestClientType::Classic,
    }
}

/// Returns true for a segment of one or more ASCII digits.
fn is_all_digits(segment: &str) -> bool {
    !segment.is_empty() && segment.bytes().all(|c| c.is_ascii_digit())
}

/// Matches the rest of `/[work|gemini-enterprise][/u/<n>][/<location>]/cid/<cid>`
/// after the `/cid/` segment, given the segments before it. `stage` is the
/// optional part that is next: 0 for the mount, 1 for the user, 2 for the
/// location.
fn cid_prefix_segments_match(segments: &[&str], stage: u8) -> bool {
    match stage {
        0 => {
            let mount_consumed = match segments.first() {
                Some(&WORK_MOUNT_SEGMENT) | Some(&GEMINI_ENTERPRISE_MOUNT_SEGMENT) => segments
                    .get(1..)
                    .is_some_and(|rest| cid_prefix_segments_match(rest, 1)),
                _ => false,
            };
            mount_consumed || cid_prefix_segments_match(segments, 1)
        }
        1 => {
            let user_consumed = match segments {
                [USER_MOUNT_SEGMENT, number, rest @ ..] if is_all_digits(number) => {
                    cid_prefix_segments_match(rest, 2)
                }
                _ => false,
            };
            user_consumed || cid_prefix_segments_match(segments, 2)
        }
        _ => match segments {
            [] => true,
            [segment] => !segment.is_empty(),
            _ => false,
        },
    }
}

/// Matches the whole string against `^(?:/work|/gemini-enterprise)?(?:/u/\d+)?(?:/[^/]+)?/cid/[^/]+$`.
fn matches_gemini_agent_cid_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let segments: Vec<&str> = rest.split('/').collect();
    let Some((&last, before_last)) = segments.split_last() else {
        return false;
    };
    let Some((&cid, prefix)) = before_last.split_last() else {
        return false;
    };
    cid == "cid" && !last.is_empty() && cid_prefix_segments_match(prefix, 0)
}

/// Removes one trailing slash, unless the path is `/`.
fn strip_single_trailing_slash(path: &str) -> &str {
    if path.len() > 1 {
        path.strip_suffix('/').unwrap_or(path)
    } else {
        path
    }
}

/// Returns true if `prefix` is a Gemini Agent side-panel prefix: a CID-scoped
/// route, or a mount-scoped route without a CID.
fn is_gemini_agent_side_panel_prefix(prefix: &str) -> bool {
    if !prefix.starts_with('/') {
        return false;
    }

    // CID-scoped Gemini Agent routes: `<prefix>/cid/<cid>/side-panel` (e.g.
    // `/gemini-enterprise/cid/<cid>/side-panel`, `/work/cid/<cid>/side-panel`,
    // `/cid/<cid>/side-panel`, `/work/us/cid/<cid>/side-panel`).
    if matches_gemini_agent_cid_path(prefix) {
        return true;
    }

    // Mount-scoped Gemini Agent routes without a CID: `/work/side-panel`,
    // `/work/u/<n>/side-panel`, `/u/<n>/side-panel`, and `/gemini-enterprise/...`
    // equivalents. Require at least an optional mount prefix or a `u/<digits>`
    // segment, with no empty or trailing segments.
    let segments: Vec<&str> = prefix[1..].split('/').collect();
    let mut index = 0;
    let mut has_mount = false;
    if matches!(
        segments.first(),
        Some(&WORK_MOUNT_SEGMENT) | Some(&GEMINI_ENTERPRISE_MOUNT_SEGMENT)
    ) {
        has_mount = true;
        index = 1;
    }
    let mut has_user = false;
    if let Some([USER_MOUNT_SEGMENT, number]) = segments.get(index..) {
        if is_all_digits(number) {
            has_user = true;
            index = segments.len();
        }
    }
    (has_mount || has_user) && index == segments.len()
}

/// Classifies `url` from its path shape and host: `ClassifyGuestClientUrl`.
fn classify_guest_client_url(url: &GURL) -> GeicGuestClientType {
    if !url.is_valid() || !url.scheme_is_http_or_https() {
        return GeicGuestClientType::Unrecognized;
    }

    let path = strip_single_trailing_slash(path_of(url));

    if path == SIDE_PANEL_PATH {
        return get_bare_side_panel_client_type(host_of(url));
    }

    let Some(prefix) = path.strip_suffix(SIDE_PANEL_PATH) else {
        return GeicGuestClientType::Unrecognized;
    };

    if is_gemini_agent_side_panel_prefix(prefix) {
        GeicGuestClientType::GeminiAgent
    } else {
        GeicGuestClientType::Unrecognized
    }
}

/// A guest URL that has been unwrapped from a Workforce Auth Portal URL, if any.
struct UnwrappedGuestUrl {
    url: GURL,
    workforce_provider: String,
}

impl UnwrappedGuestUrl {
    fn plain(url: GURL) -> Self {
        Self {
            url,
            workforce_provider: String::new(),
        }
    }
}

/// Guest URLs must use HTTPS and must not contain embedded credentials.
fn is_secure_guest_url(url: &GURL) -> bool {
    url.is_valid() && url.scheme_is(b"https") && !url.has_username() && !url.has_password()
}

/// Policy guest URLs must use a production Gemini Enterprise host.
fn is_valid_policy_guest_url(url: &GURL) -> bool {
    is_secure_guest_url(url) && is_allowed_gemini_enterprise_host(url)
}

/// Finch guest URLs may also use a pre-production or internal corp Gemini
/// Enterprise host.
fn is_valid_finch_guest_url(url: &GURL) -> bool {
    is_secure_guest_url(url)
        && (is_allowed_gemini_enterprise_host(url)
            || is_allowed_gemini_enterprise_pre_production_host(url))
}

fn to_unwrapped_guest_url(
    parsed: Result<WorkforceAuthPortalInfo, crate::geic_url_allowlist::WorkforceAuthPortalUrlError>,
) -> Option<UnwrappedGuestUrl> {
    parsed.ok().map(|info| UnwrappedGuestUrl {
        url: info.inner_url,
        workforce_provider: info.workforce_provider,
    })
}

/// Policy guest URLs must use a production Gemini Enterprise host or a
/// production BYOID Auth Portal URL wrapping one.
fn unwrap_policy_guest_url(url: &GURL) -> Option<UnwrappedGuestUrl> {
    if is_valid_policy_guest_url(url) {
        return Some(UnwrappedGuestUrl::plain(url.clone()));
    }
    to_unwrapped_guest_url(parse_workforce_auth_portal_url(url))
}

/// Finch guest URLs may also use a pre-production Gemini Enterprise host or a
/// pre-production BYOID Auth Portal URL wrapping one.
fn unwrap_finch_guest_url(url: &GURL) -> Option<UnwrappedGuestUrl> {
    if let Some(policy_url) = unwrap_policy_guest_url(url) {
        return Some(policy_url);
    }
    if is_valid_finch_guest_url(url) {
        return Some(UnwrappedGuestUrl::plain(url.clone()));
    }
    to_unwrapped_guest_url(parse_pre_production_workforce_auth_portal_url(url))
}

/// Replaces the path of `url` with `path`, keeping the query and the fragment.
fn replace_path(url: &GURL, path: &str) -> GURL {
    let mut replacements = Replacements::<u8>::default();
    replacements.set_path_str(path.as_bytes());
    url.replace_components(&deps(), &replacements)
}

fn finalize_guest_url(unwrapped: &UnwrappedGuestUrl) -> GURL {
    let mut guest_url = canonicalize_guest_url(&unwrapped.url);
    if !unwrapped.workforce_provider.is_empty() {
        guest_url = append_or_replace_query_parameter(
            &deps(),
            &guest_url,
            WORKFORCE_PROVIDER_QUERY_PARAM,
            Some(&unwrapped.workforce_provider),
        );
    }
    guest_url
}

/// Returns the default mount path prefix (`""` or `"work"`) for identity-routed
/// enterprise hosts whose bare mount root serves the side panel, or `None` for
/// hosts that use classic paths or arbitrary custom hosts.
fn get_default_enterprise_mount(host: &str) -> Option<&'static str> {
    if matches!(
        host,
        "enterprise.gemini.cloud.google" | "enterprise.gemini.google.com"
    ) || is_pre_production_enterprise_google_com_host(host)
    {
        return Some("");
    }

    match host {
        "gemini-autopush.corp.cloud.google"
        | "gemini-autopush.corp.google.com"
        | "gemini-preprod.corp.cloud.google"
        | "gemini-preprod.corp.google.com"
        | "gemini-staging.corp.cloud.google"
        | "gemini-staging.corp.google.com"
        | "gemini.cloud.google"
        | "gemini.google.com" => Some("work"),
        _ => None,
    }
}

/// Finds the first `/cid/<id>` segment with a non-empty `<id>`, and returns the
/// path up to the end of that id: `^(.*?/cid/[^/]+)` in C++.
fn find_cid_prefix(path: &str) -> Option<&str> {
    let bytes = path.as_bytes();
    for start in 0..bytes.len() {
        if bytes
            .get(start..)
            .is_some_and(|rest| rest.starts_with(b"/cid/"))
        {
            let id_start = start + "/cid/".len();
            let id_len = bytes
                .get(id_start..)
                .map_or(0, |rest| rest.iter().take_while(|&&c| c != b'/').count());
            if id_len > 0 {
                return path.get(..id_start + id_len);
            }
        }
    }
    None
}

/// Returns the Skills page path of a guest URL, as bytes: `GetGeicSkillsPath`.
/// `config_id` is the unescaped `configId` parameter, which may be empty.
fn get_geic_skills_path(url: &GURL, config_id: &[u8]) -> Vec<u8> {
    // Transforms `/side-panel?configId=<configId>` into
    // `/home/cid/<configId>/r/skills`.
    if !config_id.is_empty() {
        return [b"/home/cid/".as_slice(), config_id, b"/r/skills".as_slice()].concat();
    }

    let path = path_of(url);

    // Transforms `<prefix>/cid/<configId>/side-panel` into
    // `<prefix>/cid/<configId>/customize/skills` (Gemini at Work URLs).
    if let Some(cid_prefix) = find_cid_prefix(path) {
        return format!("{cid_prefix}/customize/skills").into_bytes();
    }

    // Default mount path prefix for identity-routed enterprise hosts. Note that
    // `gemini.cloud.google` uses `""` for Skills fallback compatibility while its
    // enterprise guest mount is `/work`.
    let host = host_of(url);
    let mut default_mount = get_default_enterprise_mount(host);
    if host == "gemini.cloud.google" {
        default_mount = Some("");
    }
    // Transforms any other path into `/r/skills`.
    let Some(default_mount) = default_mount else {
        return b"/r/skills".to_vec();
    };

    // Transforms a Gemini at Work path without a cid, e.g.
    // `/work/u/1/side-panel`, into its mount root, e.g. `/work/u/1`. The server
    // redirects the mount root to the user's instance.
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut index = 0;
    let mount_prefix = if segments.first() == Some(&WORK_MOUNT_SEGMENT) {
        index = 1;
        WORK_MOUNT_SEGMENT
    } else {
        default_mount
    };
    let mut mount: Vec<&str> = Vec::new();
    if !mount_prefix.is_empty() {
        mount.push(mount_prefix);
    }
    if let Some(pair @ [USER_MOUNT_SEGMENT, _]) = segments.get(index..index + 2) {
        mount.extend_from_slice(pair);
    }
    format!("/{}", mount.join("/")).into_bytes()
}

/// Removes the query parameters that do not identify the GE instance.
fn remove_ignored_guest_url_key_query_params(mut url: GURL) -> GURL {
    // Query params that don't identify the GE instance.
    const IGNORED_QUERY_PARAMS: [&str; 3] = [
        "hl",                           // UI locale.
        WORKFORCE_PROVIDER_QUERY_PARAM, // BYOID provider.
        "jsmode",                       // Web app JS build.
    ];
    for param in IGNORED_QUERY_PARAMS {
        url = append_or_replace_query_parameter(&deps(), &url, param, None);
    }
    if url.query().is_empty() {
        // `append_or_replace_query_parameter` always sets a query, so drop the empty
        // "?" it leaves when no other params remain.
        let mut replacements = Replacements::<u8>::default();
        replacements.clear_query();
        url = url.replace_components(&deps(), &replacements);
    }
    url
}

/// Rewrites standalone Gemini Enterprise landing URLs (e.g.
/// `/[<location>/]home/cid/<id>` or `/[work/][.../]cid/<id>`) to their
/// side-panel equivalents and strips a trailing slash from `.../side-panel/`
/// paths; returns empty if invalid.
pub fn canonicalize_guest_url(input_url: &GURL) -> GURL {
    if !input_url.is_valid() {
        return GURL::default();
    }
    if !input_url.scheme_is_http_or_https() {
        return input_url.clone();
    }

    let path = path_of(input_url);
    if let Some(marker_pos) = path.find(HOME_CID_MARKER) {
        let mut location = "";
        let mut config_id = "";

        if marker_pos == 0 {
            config_id = &path[HOME_CID_MARKER.len()..];
        } else if marker_pos > 1 {
            // Expected path: `/<location>/home/cid/<configId>[/]`.
            let prefix = &path[1..marker_pos];
            if !prefix.contains('/') {
                location = prefix;
                config_id = &path[marker_pos + HOME_CID_MARKER.len()..];
            }
        }

        if let Some(stripped) = config_id.strip_suffix('/') {
            config_id = stripped;
        }
        if config_id.is_empty() || config_id.contains('/') {
            return input_url.clone();
        }

        let mut result = replace_path(input_url, SIDE_PANEL_PATH);
        result = append_or_replace_query_parameter(&deps(), &result, "configId", Some(config_id));
        if !location.is_empty() {
            result =
                append_or_replace_query_parameter(&deps(), &result, "location", Some(location));
        }
        return result;
    }

    // Rewrite Gemini Agent standalone landing paths to `<base>/side-panel`.
    let cid_base = strip_single_trailing_slash(path);
    if matches_gemini_agent_cid_path(cid_base) {
        return replace_path(input_url, &format!("{cid_base}{SIDE_PANEL_PATH}"));
    }

    // Strip a trailing slash from canonical `.../side-panel/` paths so that
    // `/cid/<cid>`, `/cid/<cid>/side-panel`, and `/cid/<cid>/side-panel/` share a
    // single canonical URL and FRE/storage key.
    if let Some(stripped) = path.strip_suffix("/side-panel/") {
        return replace_path(input_url, &format!("{stripped}{SIDE_PANEL_PATH}"));
    }

    // Rewrite bare mount root paths on identity-routed enterprise hosts (never
    // classic hosts such as `business.gemini.google` or consumer roots on
    // `gemini.{google.com,cloud.google}`) to `<mount>/side-panel`.
    if let Some(default_mount) = get_default_enterprise_mount(host_of(input_url)) {
        if let Some(mount_base) = match_mount_root(path, !default_mount.is_empty()) {
            return replace_path(input_url, &format!("{mount_base}{SIDE_PANEL_PATH}"));
        }
    }

    input_url.clone()
}

/// Matches `^((?:/work)?(?:/u/\d+)?)/?$`, or with `work_required`
/// `^(/work(?:/u/\d+)?)/?$`, and returns the part before the optional slash.
fn match_mount_root(path: &str, work_required: bool) -> Option<&str> {
    for with_work in [true, false] {
        if work_required && !with_work {
            continue;
        }
        let after_work = if with_work {
            match path.strip_prefix("/work") {
                Some(rest) => rest,
                None => continue,
            }
        } else {
            path
        };
        let work_len = path.len() - after_work.len();
        let (after_user, user_len) = match after_work.strip_prefix("/u/") {
            Some(rest) => {
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 {
                    (rest.get(digits..).unwrap_or(""), 3 + digits)
                } else {
                    (after_work, 0)
                }
            }
            None => (after_work, 0),
        };
        if after_user.is_empty() || after_user == "/" {
            return path.get(..work_len + user_len);
        }
    }
    None
}

impl GeicGuestUrl {
    /// Validates the `--geic-guest-url` switch value. An empty value is unset.
    /// With `allow_any_http_url`, any HTTP(S) URL is accepted, as in development.
    pub fn from_switch(spec: &str, allow_any_http_url: bool) -> Result<Self, GuestUrlError> {
        if spec.is_empty() {
            return Err(GuestUrlError::Unset);
        }
        let url = gurl_from_bytes(spec.as_bytes());
        if !url.is_valid() || url.has_username() || url.has_password() {
            return Err(GuestUrlError::Invalid);
        }
        if let Some(unwrapped) = unwrap_finch_guest_url(&url) {
            return Ok(Self::new(
                finalize_guest_url(&unwrapped),
                GuestUrlSource::Switch,
            ));
        }
        if allow_any_http_url && url.scheme_is_http_or_https() {
            return Ok(Self::new(
                canonicalize_guest_url(&url),
                GuestUrlSource::Switch,
            ));
        }
        Err(GuestUrlError::Invalid)
    }

    /// Validates the `GeminiEnterpriseUrl` policy value.
    pub fn from_policy(spec: &str) -> Result<Self, GuestUrlError> {
        if spec.is_empty() {
            return Err(GuestUrlError::Unset);
        }
        match unwrap_policy_guest_url(&gurl_from_bytes(spec.as_bytes())) {
            Some(unwrapped) => Ok(Self::new(
                finalize_guest_url(&unwrapped),
                GuestUrlSource::Policy,
            )),
            None => Err(GuestUrlError::Invalid),
        }
    }

    /// Validates the Finch parameter value.
    pub fn from_finch(spec: &str) -> Result<Self, GuestUrlError> {
        if spec.is_empty() {
            return Err(GuestUrlError::Unset);
        }
        match unwrap_finch_guest_url(&gurl_from_bytes(spec.as_bytes())) {
            Some(unwrapped) => Ok(Self::new(
                finalize_guest_url(&unwrapped),
                GuestUrlSource::Finch,
            )),
            None => Err(GuestUrlError::Invalid),
        }
    }

    /// `GeicGuestUrl(GURL url, GuestUrlSource source)`, private in C++.
    fn new(url: GURL, source: GuestUrlSource) -> Self {
        Self { url, source }
    }

    /// The canonicalized guest URL loaded in the side panel, with `idp` appended
    /// when unwrapped from a Workforce Auth Portal URL.
    pub fn url(&self) -> &GURL {
        &self.url
    }

    /// The source that produced this URL.
    pub fn source(&self) -> GuestUrlSource {
        self.source
    }

    /// Returns the Gemini Enterprise web app's Skills page URL for `url()`.
    pub fn skills_url(&self) -> GURL {
        let deps = deps();
        let mut url = self.url.clone();
        let config_id = get_value_for_key_in_query(&url, "configId").unwrap_or_default();
        url = append_or_replace_query_parameter(&deps, &url, "configId", None);
        url = append_or_replace_query_parameter(&deps, &url, "location", None);
        url = append_or_replace_query_parameter(&deps, &url, "hl", None);
        url = append_or_replace_query_parameter(&deps, &url, WORKFORCE_PROVIDER_QUERY_PARAM, None);

        let path = get_geic_skills_path(&url, &config_id);
        let mut replacements = Replacements::<u8>::default();
        replacements.set_path_str(&path);
        if url.query().is_empty() {
            replacements.clear_query();
        }
        url.replace_components(&deps, &replacements)
    }

    /// Returns the key of a Gemini Enterprise profile latched with this URL (see
    /// `glic::GlicProviderSpec::GetGuestUrlKey()`): `url()` without query params
    /// that don't identify the GE instance, e.g. `hl`. Persisted.
    pub fn get_guest_url_key(&self) -> String {
        let key = remove_ignored_guest_url_key_query_params(self.url.clone());
        String::from_utf8_lossy(key.spec()).into_owned()
    }

    /// Classifies which GEiC web client `url()` represents from its path shape
    /// and, for bare `/side-panel`, whether `url().host()` serves Gemini Agent at
    /// the root. Query parameters and CID are ignored. Never returns
    /// `Unspecified`.
    pub fn get_client_type(&self) -> GeicGuestClientType {
        classify_guest_client_url(&self.url)
    }

    /// Whether `url()` is a bare root (path `/`).
    pub fn is_bare_root(&self) -> bool {
        self.url.is_valid() && path_of(&self.url) == "/"
    }

    /// Like [`Self::get_client_type`], except when [`Self::is_bare_root`] is
    /// true, classifies `committed_url` instead (after any server redirect and
    /// navigation-throttle canonicalization). Never returns `Unspecified`.
    pub fn get_client_type_for_navigation(&self, committed_url: &GURL) -> GeicGuestClientType {
        if self.is_bare_root() {
            return classify_guest_client_url(committed_url);
        }
        self.get_client_type()
    }
}

/// A validated and canonicalized GEiC guest URL. Instances are created by the
/// per-source factories, so holders know `url()` passed its source's checks.
///
/// Two instances are equal when both `url()` and `source()` match.
#[derive(Clone, Debug, PartialEq)]
pub struct GeicGuestUrl {
    url: GURL,
    source: GuestUrlSource,
}
