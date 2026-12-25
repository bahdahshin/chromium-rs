// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/google/core/common/google_util.h` and `.cc`: helpers
//! around Google URLs.
//!
//! The C++ code reads global state: the feature list, the command line, the
//! URL parser and the public suffix list. Here they come in a [`GoogleEnv`].
//! The command-line URLs are read from the command line on each call, instead
//! of being cached in a static, so a changed command line is seen at once.
//! The C++ `CHECK`s and `DCHECK`s are not in the port.

use chromium_base::command_line::CommandLine;
use chromium_base::escape::{unescape_binary_url_component, unescape_rule};
use chromium_base::feature::{Feature, FeatureList};
use components_url_formatter_s1::url_fixer::{fixup_url, FixupEnv};
use net_base_s1::registry_controlled_domain::{
    get_canonical_host_registry, PrivateRegistryFilter, UnknownRegistryFilter,
};
use net_base_s1::url_util::{append_query_parameter, canonicalize_host};
use url_4::component::Component;
use url_parse_s1::url_parse::extract_query_key_value;
use url_s1::url_canon::CanonHostInfo;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

use crate::url_env::UrlEnv;

/// The switch that sets an alternate URL to talk to Google, from
/// `components/google/core/common/google_switches.h`.
pub const SWITCH_GOOGLE_BASE_URL: &str = "google-base-url";
/// The switch that sets an alternate suggestion URL, from
/// `google_switches.h`.
pub const SWITCH_GOOGLE_BASE_SUGGESTION_URL: &str = "google-base-suggestion-url";
/// The switch that makes the port numbers be ignored, from `google_switches.h`.
pub const SWITCH_IGNORE_GOOGLE_PORT_NUMBERS: &str = "ignore-google-port-numbers";

/// `google_util::kIsViewerGoogleSearchUrl`. Enabled by default.
pub const IS_VIEWER_GOOGLE_SEARCH_URL: Feature = Feature {
    name: "IsViewerGoogleSearchUrl",
    enabled_by_default: true,
};

/// `kGoogleHomepageURL`.
pub const GOOGLE_HOMEPAGE_URL: &str = "https://www.google.com/";
/// `kGoogleSearchPrewarmPath`.
pub const GOOGLE_SEARCH_PREWARM_PATH: &str = "/search/warmup.html";

/// The Google Search mode of a page. This corresponds to the tab (e.g. web
/// result, image results, video results, etc.) the user is on. Used in UKM
/// logging so don't remove or reorder values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GoogleSearchMode {
    /// Sentinel for uninitialized values in UKM.
    #[default]
    Unspecified = 0,
    /// The mode is not known. Either the `tbm` query parameter did not match
    /// any of the known Search modes or there was more than one `tbm` query
    /// parameter, which is not expected.
    Unknown = 1,
    Web = 2,
    Images = 3,
    News = 4,
    Shopping = 5,
    Videos = 6,
    Books = 7,
    Local = 8,
    Flights = 9,
}

impl GoogleSearchMode {
    /// `kMaxValue`.
    pub const MAX_VALUE: GoogleSearchMode = GoogleSearchMode::Flights;
}

/// `SubdomainPermission`: whether a check also accepts subdomains, or only
/// `www` and the empty subdomain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubdomainPermission {
    AllowSubdomain,
    DisallowSubdomain,
}

/// `PortPermission`: whether a check also requires the standard port for the
/// scheme, or allows any port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortPermission {
    AllowNonStandardPorts,
    DisallowNonStandardPorts,
}

/// The environment of the Google URL helpers.
#[derive(Clone, Copy)]
pub struct GoogleEnv<'a> {
    /// The parser, IDNA support and public suffix list.
    pub url: UrlEnv<'a>,
    /// The feature states, `base::FeatureList`.
    pub features: &'a FeatureList,
    /// The command line of the process.
    pub command_line: &'a CommandLine,
    /// The platform calls that `url_formatter::FixupURL` needs.
    pub fixup: &'a dyn FixupEnv,
}

/// Returns the part of `text` that `component` covers, or the empty slice.
fn component_bytes<'t>(text: &'t [u8], component: &Component) -> &'t [u8] {
    component.as_view_on(text).unwrap_or(&[])
}

/// The `Component` of all of `text`.
fn whole_component(text: &[u8]) -> Component {
    Component {
        begin: 0,
        len: i32::try_from(text.len()).unwrap_or(i32::MAX),
    }
}

/// Returns the TLD list, minus a single trailing dot if present in `host`.
fn strip_trailing_dot(host: &[u8]) -> &[u8] {
    host.strip_suffix(b".").unwrap_or(host)
}

/// Returns true if `text` ends with `suffix`, ignoring ASCII case.
fn ends_with_ignore_ascii_case(text: &[u8], suffix: &[u8]) -> bool {
    text.len() >= suffix.len() && text[text.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

/// Returns true if `path` is `/` or `/webhp`.
fn is_path_home_page_base(path: &[u8]) -> bool {
    path == b"/" || path == b"/webhp"
}

/// Returns true if `canonical_host` is `[www.]<domain_in_lower_case>.<TLD>`,
/// with a valid TLD in `allowed_tlds`. If `subdomain_permission` is
/// [`SubdomainPermission::AllowSubdomain`], it checks for the host
/// `*.<domain_in_lower_case>.<TLD>` instead.
fn is_valid_host_name(
    env: &GoogleEnv,
    canonical_host: &[u8],
    domain_in_lower_case: &str,
    subdomain_permission: SubdomainPermission,
    allowed_tlds: &[&str],
) -> bool {
    let domain = domain_in_lower_case.as_bytes();
    // Fast path to avoid searching the registry set.
    if !canonical_host
        .windows(domain.len())
        .any(|window| window == domain)
    {
        return false;
    }

    let Ok(host) = std::str::from_utf8(canonical_host) else {
        return false;
    };
    let Some(tld) = get_canonical_host_registry(
        env.url.idna(),
        env.url.suffixes(),
        host,
        UnknownRegistryFilter::ExcludeUnknownRegistries,
        PrivateRegistryFilter::ExcludePrivateRegistries,
    ) else {
        return false;
    };
    if tld.is_empty() {
        return false;
    }

    // Removes the TLD and the preceding dot.
    let Some(host_minus_tld_len) = canonical_host.len().checked_sub(tld.len() + 1) else {
        return false;
    };
    let host_minus_tld = &canonical_host[..host_minus_tld_len];

    // Remove the trailing dot from the TLD if present, as for Google domains it
    // is the same page.
    let tld = strip_trailing_dot(tld.as_bytes());
    if !allowed_tlds.iter().any(|allowed| allowed.as_bytes() == tld) {
        return false;
    }

    if host_minus_tld.eq_ignore_ascii_case(domain) {
        return true;
    }

    if subdomain_permission == SubdomainPermission::AllowSubdomain {
        let mut dot_domain = Vec::with_capacity(domain.len() + 1);
        dot_domain.push(b'.');
        dot_domain.extend_from_slice(domain);
        return ends_with_ignore_ascii_case(host_minus_tld, &dot_domain);
    }

    let mut www_domain = b"www.".to_vec();
    www_domain.extend_from_slice(domain);
    host_minus_tld.eq_ignore_ascii_case(&www_domain)
}

/// Returns true if `url` is valid, uses HTTP or HTTPS, and, unless
/// `port_permission` allows it, uses the standard port for its scheme. The
/// switch [`SWITCH_IGNORE_GOOGLE_PORT_NUMBERS`] allows any port.
fn is_valid_url(env: &GoogleEnv, url: &GURL, port_permission: PortPermission) -> bool {
    url.is_valid()
        && url.scheme_is_http_or_https()
        && (!url.has_port()
            || env
                .command_line
                .has_switch(SWITCH_IGNORE_GOOGLE_PORT_NUMBERS)
            || port_permission == PortPermission::AllowNonStandardPorts)
}

/// Returns true if `canonical_host` is a Google host, as set by the Google base
/// URL, the base suggestion URL, or the `google.<TLD>` list.
fn is_canonical_host_google_hostname(
    env: &GoogleEnv,
    canonical_host: &[u8],
    subdomain_permission: SubdomainPermission,
) -> bool {
    let base_url = command_line_google_base_url(env);
    if base_url.is_valid() && canonical_host == base_url.host() {
        return true;
    }
    let base_suggestion_url = command_line_google_base_suggestion_url(env);
    if base_suggestion_url.is_valid() && canonical_host == base_suggestion_url.host() {
        return true;
    }

    is_valid_host_name(
        env,
        canonical_host,
        "google",
        subdomain_permission,
        GOOGLE_TLDS,
    )
}

/// Returns true if `canonical_host` is a YouTube host.
fn is_canonical_host_youtube_hostname(
    env: &GoogleEnv,
    canonical_host: &[u8],
    subdomain_permission: SubdomainPermission,
) -> bool {
    is_valid_host_name(
        env,
        canonical_host,
        "youtube",
        subdomain_permission,
        YOUTUBE_TLDS,
    )
}

/// Returns true if `url` is valid, uses HTTP or HTTPS, and its host is one of
/// the Google search subdomains.
fn is_google_search_subdomain_url(env: &GoogleEnv, url: &GURL) -> bool {
    if !is_valid_url(env, url, PortPermission::DisallowNonStandardPorts) {
        return false;
    }

    let host = strip_trailing_dot(url.host());
    host == b"ipv4.google.com" || host == b"ipv6.google.com"
}

/// Reads one `key=value` pair of a `HasGoogleSearchQueryParam` style query.
/// Returns the key with its escapes removed and lower-cased.
fn lowercase_unescaped_key(text: &[u8], key: &Component) -> Vec<u8> {
    unescape_binary_url_component(component_bytes(text, key), unescape_rule::NORMAL)
        .to_ascii_lowercase()
}

/// Returns true if `str` contains a `q=`, `as_q=` or `imgurl=` query parameter
/// with a non-empty value. `str` is a query or a hash fragment, without the `?`
/// or `#`.
pub fn has_google_search_query_param(str: &[u8]) -> bool {
    let mut query = whole_component(str);
    while let Some((key, _value)) = extract_query_key_value(str, &mut query) {
        let key_str = lowercase_unescaped_key(str, &key);
        if key_str == b"q" || key_str == b"as_q" || key_str == b"imgurl" {
            return true;
        }
    }
    false
}

/// Returns the Google locale for `application_locale`. This is the same string
/// that [`append_google_locale_param`] adds to the URL, without the leading
/// `hl`.
pub fn get_google_locale(application_locale: &str) -> String {
    // Google does not recognize "nb" for Norwegian Bokmal; it uses "no".
    if application_locale == "nb" {
        "no".to_owned()
    } else {
        application_locale.to_owned()
    }
}

/// Adds the Google locale string to the URL, as in `hl=en-US`. This does not
/// check whether the parameter already exists.
pub fn append_google_locale_param(env: &GoogleEnv, url: &GURL, application_locale: &str) -> GURL {
    append_query_parameter(
        &env.url.url(),
        url,
        "hl",
        &get_google_locale(application_locale),
    )
}

/// Returns the Google country code for the Google homepage URL. Returns an
/// empty string if `google_homepage_url` has no country code.
pub fn get_google_country_code(google_homepage_url: &GURL) -> Vec<u8> {
    let google_hostname = google_homepage_url.host();
    // Known limitation, as in the C++: a host with a trailing dot, such as
    // "google.com./", is not handled, see crbug.com/720295.
    let Some(last_dot) = google_hostname.iter().rposition(|&c| c == b'.') else {
        return Vec::new();
    };
    let country_code = &google_hostname[last_dot + 1..];
    // Assume the com TLD implies the US.
    if country_code == b"com" {
        return b"us".to_vec();
    }
    // Google uses the Unicode Common Locale Data Repository (CLDR), and the CLDR
    // code for the UK is "gb".
    if country_code == b"uk" {
        return b"gb".to_vec();
    }
    // Catalonia does not have a CLDR country code, since it's a region in
    // Spain, so use Spain instead.
    if country_code == b"cat" {
        return b"es".to_vec();
    }
    country_code.to_vec()
}

/// Returns the Google search URL for the Google homepage URL: the path becomes
/// `search` and the query `q=`.
pub fn get_google_search_url(env: &GoogleEnv, google_homepage_url: &GURL) -> GURL {
    // To transform the homepage URL into the corresponding search URL, add the
    // "search" and the "q=" query string.
    let mut replacements = Replacements::new(
        google_homepage_url.spec(),
        google_homepage_url.parsed_for_possibly_invalid_spec(),
    );
    replacements.set_path_str(b"search");
    replacements.set_query_str(b"q=");
    google_homepage_url.replace_components(&env.url.url(), &replacements)
}

/// Reads the URL in the switch `switch_name`, with some fixup and checks. The
/// result has no query or ref, and is valid. Otherwise it is the empty URL.
fn fetch_command_line_url(env: &GoogleEnv, switch_name: &str) -> GURL {
    let switch_value = env.command_line.switch_value(switch_name);
    let fixed = fixup_url(env.fixup, switch_value, "");
    if !fixed.is_valid() || fixed.has_query() || fixed.has_ref() {
        GURL::default()
    } else {
        fixed
    }
}

/// Returns the Google base URL specified on the command line, if it exists.
/// This performs some fixup and sanity-checking to ensure that the resulting
/// URL is valid and has no query or ref.
pub fn command_line_google_base_url(env: &GoogleEnv) -> GURL {
    fetch_command_line_url(env, SWITCH_GOOGLE_BASE_URL)
}

/// Returns the Google base suggestion URL specified on the command line, if it
/// exists. This performs some fixup and sanity-checking to ensure that the
/// resulting URL is valid and has no query or ref.
pub fn command_line_google_base_suggestion_url(env: &GoogleEnv) -> GURL {
    fetch_command_line_url(env, SWITCH_GOOGLE_BASE_SUGGESTION_URL)
}

/// Returns true if a Google base URL was specified on the command line and
/// `url` begins with that base URL. This uses a simple string equality check.
pub fn starts_with_command_line_google_base_url(env: &GoogleEnv, url: &GURL) -> bool {
    let base_url = command_line_google_base_url(env);
    base_url.is_valid() && url.possibly_invalid_spec().starts_with(base_url.spec())
}

/// Returns true if `url` is valid with a host that is a Google domain, as
/// [`is_google_hostname`] decides.
pub fn is_google_domain_url(
    env: &GoogleEnv,
    url: &GURL,
    subdomain_permission: SubdomainPermission,
    port_permission: PortPermission,
) -> bool {
    is_valid_url(env, url, port_permission)
        && is_canonical_host_google_hostname(env, url.host(), subdomain_permission)
}

/// Returns true if `host` is `[www.]google.<TLD>` with a valid TLD. If
/// `subdomain_permission` is [`SubdomainPermission::AllowSubdomain`], it checks
/// for `*.google.<TLD>` instead. The host is canonicalized first. Does not
/// check the scheme. If the Google base URL or suggestion URL is set on the
/// command line, its host is also a Google host, whatever the permission.
pub fn is_google_hostname(
    env: &GoogleEnv,
    host: &str,
    subdomain_permission: SubdomainPermission,
) -> bool {
    let mut host_info = CanonHostInfo::default();
    let canonical_host = canonicalize_host(env.url.idna(), host, &mut host_info);
    is_canonical_host_google_hostname(env, canonical_host.as_bytes(), subdomain_permission)
}

/// Returns true if `url` represents a valid Google home page URL.
pub fn is_google_home_page_url(env: &GoogleEnv, url: &GURL) -> bool {
    // First check to see if this has a Google domain.
    if !is_google_domain_url(
        env,
        url,
        SubdomainPermission::DisallowSubdomain,
        PortPermission::DisallowNonStandardPorts,
    ) && !is_google_search_subdomain_url(env, url)
    {
        return false;
    }

    // Make sure the path is a known home page path.
    let path = url.path();
    is_path_home_page_base(path) || starts_with_ignore_ascii_case(path, b"/ig")
}

/// Returns true if `text` starts with `prefix`, ignoring ASCII case.
fn starts_with_ignore_ascii_case(text: &[u8], prefix: &[u8]) -> bool {
    text.len() >= prefix.len() && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// Returns true if `url` represents a valid Google search URL.
pub fn is_google_search_url(env: &GoogleEnv, url: &GURL) -> bool {
    // First check to see if this has a Google domain.
    if !is_google_domain_url(
        env,
        url,
        SubdomainPermission::DisallowSubdomain,
        PortPermission::DisallowNonStandardPorts,
    ) && !is_google_search_subdomain_url(env, url)
    {
        return false;
    }

    // Make sure the path is a known search path.
    let path = url.path();
    let is_home_page_base = is_path_home_page_base(path);
    let mut is_search_url = is_home_page_base || path == b"/search" || path == b"/imgres";
    if env.features.is_enabled(&IS_VIEWER_GOOGLE_SEARCH_URL) {
        is_search_url |= path == b"/viewer" || path.starts_with(b"/viewer/");
    }
    if !is_search_url {
        return false;
    }

    // Check for a query parameter in the URL parameter and hash fragment,
    // depending on the path type.
    has_google_search_query_param(url.r#ref())
        || (!is_home_page_base && has_google_search_query_param(url.query()))
}

/// Returns true if `url` represents a valid Google Search prewarm URL.
pub fn is_google_search_prewarm_url(env: &GoogleEnv, url: &GURL) -> bool {
    if !is_google_domain_url(
        env,
        url,
        SubdomainPermission::DisallowSubdomain,
        PortPermission::DisallowNonStandardPorts,
    ) && !is_google_search_subdomain_url(env, url)
    {
        return false;
    }

    ends_with_ignore_ascii_case(url.path(), GOOGLE_SEARCH_PREWARM_PATH.as_bytes())
}

/// Returns true if `url` is a valid youtube.<TLD> URL. If `port_permission` is
/// [`PortPermission::DisallowNonStandardPorts`], it also requires the standard
/// port for the scheme.
pub fn is_youtube_domain_url(
    env: &GoogleEnv,
    url: &GURL,
    subdomain_permission: SubdomainPermission,
    port_permission: PortPermission,
) -> bool {
    is_valid_url(env, url, port_permission)
        && is_canonical_host_youtube_hostname(env, url.host(), subdomain_permission)
}

/// Returns true if `url` is hosted by Google.
pub fn is_google_associated_domain_url(env: &GoogleEnv, url: &GURL) -> bool {
    if is_google_domain_url(
        env,
        url,
        SubdomainPermission::AllowSubdomain,
        PortPermission::AllowNonStandardPorts,
    ) {
        return true;
    }

    if is_youtube_domain_url(
        env,
        url,
        SubdomainPermission::AllowSubdomain,
        PortPermission::AllowNonStandardPorts,
    ) {
        return true;
    }

    // Some domains do not have international TLD extensions, so testing for
    // them is very straightforward.
    const SUFFIXES_TO_SET_HEADERS_FOR: &[&[u8]] = &[
        b".android.com",
        b".doubleclick.com",
        b".doubleclick.net",
        b".ggpht.com",
        b".googleadservices.com",
        b".googleapis.com",
        b".googlesyndication.com",
        b".googleusercontent.com",
        b".googlevideo.com",
        b".gstatic.com",
        b".litepages.googlezip.net",
        b".youtubekids.com",
        b".ytimg.com",
    ];
    let host = url.host();
    if SUFFIXES_TO_SET_HEADERS_FOR
        .iter()
        .any(|suffix| ends_with_ignore_ascii_case(host, suffix))
    {
        return true;
    }

    // Exact host names in lowercase to set headers for.
    const HOSTS_TO_SET_HEADERS_FOR: &[&[u8]] = &[b"googleweblight.com"];
    HOSTS_TO_SET_HEADERS_FOR
        .iter()
        .any(|exact| host.eq_ignore_ascii_case(exact))
}

/// Returns the list of all of Google's registrable domains, that is the
/// domains named `google.<eTLD>` that Google owns.
pub fn get_google_registrable_domains(env: &GoogleEnv) -> Vec<String> {
    let mut domains = Vec::with_capacity(GOOGLE_TLDS.len());
    for tld in GOOGLE_TLDS {
        let domain = format!("google.{tld}");

        // The Google TLD list might contain domains that are not considered to
        // be registrable domains by net::registry_controlled_domains.
        if env
            .url
            .domain_and_registry_for_host(&domain, PrivateRegistryFilter::IncludePrivateRegistries)
            != domain
        {
            continue;
        }

        domains.push(domain);
    }
    domains
}

/// Appends the `key` and `value` pair to the `async` query parameter list, in
/// the format that the Google servers use:
///
/// ```text
/// async=<other key>:<other value>,<key>:<value>
/// ```
///
/// If `url` has no `async` query parameter list, it is added. This is derived
/// from `net::AppendOrReplaceQueryParameter`, which cannot be used because it
/// escapes `:` to `%3A`, and the servers require the colon not to be escaped.
/// See <http://crbug.com/413845>.
pub fn append_to_async_query_param(env: &GoogleEnv, url: &GURL, key: &[u8], value: &[u8]) -> GURL {
    const PARAM_NAME: &[u8] = b"async";
    let mut key_value = key.to_vec();
    key_value.push(b':');
    key_value.extend_from_slice(value);

    let mut replaced = false;
    let input = url.query();
    let mut cursor = whole_component(input);
    let mut output: Vec<u8> = Vec::new();
    while let Some((key_range, value_range)) = extract_query_key_value(input, &mut cursor) {
        let input_key = component_bytes(input, &key_range);
        let start = usize::try_from(key_range.begin).unwrap_or(0);
        let end = usize::try_from(value_range.begin + value_range.len).unwrap_or(0);
        let mut key_value_pair = input.get(start..end).unwrap_or(&[]).to_vec();
        if !replaced && input_key == PARAM_NAME {
            // Only the first match is replaced.
            replaced = true;
            key_value_pair.push(b',');
            key_value_pair.extend_from_slice(&key_value);
        }
        if !output.is_empty() {
            output.push(b'&');
        }

        output.extend_from_slice(&key_value_pair);
    }
    if !replaced {
        if !output.is_empty() {
            output.push(b'&');
        }

        output.extend_from_slice(PARAM_NAME);
        output.push(b'=');
        output.extend_from_slice(&key_value);
    }
    let mut replacements = Replacements::new(url.spec(), url.parsed_for_possibly_invalid_spec());
    replacements.set_query_str(&output);
    url.replace_components(&env.url.url(), &replacements)
}

/// Returns the Google Search mode of the user. This corresponds to the tab
/// (e.g. web result, image results, video results, etc.) the user is on. It is
/// read from the `tbm` query parameter of the Search URL.
pub fn google_search_mode_from_url(url: &GURL) -> GoogleSearchMode {
    let query_str = url.query();
    let mut query = whole_component(query_str);
    let mut mode = GoogleSearchMode::Unspecified;
    while let Some((key, value)) = extract_query_key_value(query_str, &mut query) {
        if component_bytes(query_str, &key) != b"tbm" {
            continue;
        }
        if mode != GoogleSearchMode::Unspecified {
            // There is more than one tbm parameter, which is not expected.
            // Return Unknown, as the result cannot be trusted.
            return GoogleSearchMode::Unknown;
        }
        mode = match component_bytes(query_str, &value) {
            b"isch" => GoogleSearchMode::Images,
            b"web" => GoogleSearchMode::Web,
            b"nws" => GoogleSearchMode::News,
            b"shop" => GoogleSearchMode::Shopping,
            b"vid" => GoogleSearchMode::Videos,
            b"bks" => GoogleSearchMode::Books,
            b"flm" => GoogleSearchMode::Flights,
            b"lcl" => GoogleSearchMode::Local,
            _ => GoogleSearchMode::Unknown,
        };
    }
    if mode == GoogleSearchMode::Unspecified {
        // No tbm query parameter means this is the Web mode.
        mode = GoogleSearchMode::Web;
    }
    mode
}

const GOOGLE_TLDS: &[&str] = &[
    "ac", "ad", "ae", "af", "ag", "al", "am", "as", "at", "aw", "az", "ba", "be", "bf", "bg", "bi",
    "bj", "bm", "bn", "bo", "bs", "bt", "by", "ca", "cat", "cc", "cd", "cf", "cg", "ch", "ci",
    "cl", "cm", "cn", "co", "co.ao", "co.bw", "co.ck", "co.cr", "co.gy", "co.hu", "co.id", "co.il",
    "co.im", "co.in", "co.je", "co.jp", "co.ke", "co.kr", "co.ls", "co.ma", "co.mz", "co.nz",
    "co.rs", "co.th", "co.tz", "co.ug", "co.uk", "co.uz", "co.ve", "co.vi", "co.za", "co.zm",
    "co.zw", "com", "com.af", "com.ag", "com.ai", "com.ar", "com.au", "com.bd", "com.bh", "com.bi",
    "com.bn", "com.bo", "com.br", "com.by", "com.bz", "com.cn", "com.co", "com.cu", "com.cy",
    "com.do", "com.dz", "com.ec", "com.eg", "com.er", "com.et", "com.fj", "com.ge", "com.gh",
    "com.gi", "com.gp", "com.gr", "com.gt", "com.gy", "com.hk", "com.ht", "com.iq", "com.jm",
    "com.jo", "com.kh", "com.kw", "com.kz", "com.lb", "com.lv", "com.ly", "com.mm", "com.mt",
    "com.mx", "com.my", "com.na", "com.nc", "com.nf", "com.ng", "com.ni", "com.np", "com.nr",
    "com.om", "com.pa", "com.pe", "com.pg", "com.ph", "com.pk", "com.pl", "com.pr", "com.ps",
    "com.pt", "com.py", "com.qa", "com.ru", "com.sa", "com.sb", "com.sg", "com.sl", "com.sv",
    "com.tj", "com.tm", "com.tn", "com.tr", "com.tw", "com.ua", "com.uy", "com.vc", "com.ve",
    "com.vn", "cv", "cz", "de", "dj", "dk", "dm", "do", "dz", "ec", "ee", "es", "eu", "fi", "fm",
    "fr", "ga", "gd", "ge", "gf", "gg", "gl", "gm", "gp", "gr", "gw", "gy", "hk", "hn", "hr", "ht",
    "hu", "ie", "im", "in", "info", "io", "iq", "is", "it", "it.ao", "je", "jo", "jobs", "jp",
    "kg", "ki", "km", "kr", "kz", "la", "li", "lk", "lt", "lu", "lv", "ma", "md", "me", "mg", "mh",
    "mk", "ml", "mn", "mr", "ms", "mu", "mv", "mw", "mx", "ne", "ne.jp", "net", "ng", "nl", "no",
    "nr", "nu", "off.ai", "org", "pf", "ph", "pk", "pl", "pn", "ps", "pt", "qa", "re", "ro", "rs",
    "ru", "rw", "sc", "se", "sg", "sh", "si", "sk", "sl", "sm", "sn", "so", "sr", "st", "sz", "td",
    "tel", "tg", "tk", "tl", "tm", "tn", "to", "tt", "tw", "ua", "us", "uz", "vg", "vn", "vu",
    "ws", "yt",
];

const YOUTUBE_TLDS: &[&str] = &[
    "ae", "al", "am", "at", "aw", "az", "ba", "be", "bg", "bh", "bo", "by", "ca", "cat", "ch",
    "cl", "co", "co.ae", "co.at", "co.cr", "co.hu", "co.id", "co.il", "co.in", "co.jp", "co.ke",
    "co.kr", "co.ma", "co.ni", "co.nz", "co.th", "co.tz", "co.ug", "co.uk", "co.ve", "co.za",
    "co.zw", "com", "com.ar", "com.au", "com.az", "com.bd", "com.bh", "com.bo", "com.br", "com.by",
    "com.co", "com.cy", "com.do", "com.ec", "com.ee", "com.eg", "com.es", "com.gh", "com.gr",
    "com.gt", "com.hk", "com.hn", "com.hr", "com.jm", "com.jo", "com.kw", "com.lb", "com.lv",
    "com.mk", "com.mt", "com.mx", "com.my", "com.ng", "com.ni", "com.om", "com.pa", "com.pe",
    "com.ph", "com.pk", "com.pt", "com.py", "com.qa", "com.ro", "com.sa", "com.sg", "com.sv",
    "com.tn", "com.tr", "com.tw", "com.ua", "com.uy", "com.ve", "cr", "cz", "de", "ec", "ee", "es",
    "fi", "fr", "ge", "gr", "gt", "hk", "hn", "hr", "hu", "ie", "in", "iq", "is", "it", "jo", "jp",
    "kr", "kz", "la", "li", "lk", "lt", "lv", "ma", "md", "me", "mk", "mn", "mx", "my", "ng", "ni",
    "nl", "pa", "pe", "ph", "pk", "pl", "pr", "pt", "qa", "ro", "rs", "ru", "sa", "se", "sg", "si",
    "sk", "sn", "soy", "sv", "tn", "ua", "ug", "uy", "vn",
];
