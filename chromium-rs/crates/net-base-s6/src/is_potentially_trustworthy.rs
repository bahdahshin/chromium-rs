// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/is_potentially_trustworthy.h` and
//! `net/base/is_potentially_trustworthy.cc`.
//!
//! The checks of the W3C secure-contexts specification, and the allowlist of
//! origins that are treated as trustworthy, from the command line and from an
//! auxiliary source such as the policy.
//!
//! The C++ reads the URL parser, IDNA, the public suffix list and the process
//! command line from globals. Here they come in as [`TrustworthyDeps`] and as
//! a process-wide [`CommandLine`] that the embedder sets with
//! [`set_process_command_line`]. The allowlist itself is process-wide, as in
//! C++: [`SecureOriginAllowlist::get_instance`] returns one object for the
//! process.

use chromium_base::command_line::CommandLine;
use chromium_base::strings::match_pattern;
use chromium_base::strings::trim_ascii_whitespace;
use net_base_s1::ip_address::IPAddress;
use net_base_s1::registry_controlled_domain::{
    permissive_get_host_registry, PrivateRegistryFilter, SuffixSet, UnknownRegistryFilter,
};
use net_base_s1::url_util::is_localhost;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use third_party_api::icu::Idna;
use url_s1::url_canon::CanonOutput;
use url_s2::gurl::GURL;
use url_s2::url_util::{get_local_schemes, get_secure_schemes, UrlFunctions};
use url_s3::origin::Origin;
use url_s3::scheme_host_port::SchemeHostPort;
use url_s3::url_canon_host::canonicalize_host_substring;

/// `switches::kUnsafelyTreatInsecureOriginAsSecure`, from
/// `services/network/public/cpp/network_switches.cc`.
const UNSAFELY_TREAT_INSECURE_ORIGIN_AS_SECURE: &str = "unsafely-treat-insecure-origin-as-secure";

/// The functions of the URL and registry code that this module calls.
pub trait TrustworthyDeps: UrlFunctions {
    /// The IDNA mapping, which the host canonicalizers use.
    fn idna(&self) -> &dyn Idna;

    /// The public suffix list, the `graph` of the registry lookups.
    fn suffix_set(&self) -> &dyn SuffixSet;
}

/// `base::CommandLine::ForCurrentProcess()`: the command line that the
/// allowlist reads once, on first use. It is empty until
/// [`set_process_command_line`] sets it.
fn process_command_line() -> &'static Mutex<CommandLine> {
    static PROCESS: OnceLock<Mutex<CommandLine>> = OnceLock::new();
    PROCESS.get_or_init(|| Mutex::new(CommandLine::from_argv(std::iter::empty::<&str>())))
}

/// Sets the process command line that the secure origin allowlist reads.
/// It must be set before the first use of [`SecureOriginAllowlist`], which
/// reads it once, as the C++ does.
pub fn set_process_command_line(command_line: CommandLine) {
    *lock(process_command_line()) = command_line;
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns whether `hostname_pattern` can match a raw IPv4 address, such as
/// `"1.2.3.4"`. This is a best-effort test. It excludes `"0x1.0x2.0x3.0x4"`,
/// which GURL maps to `1.2.3.4`. It can wrongly return true for extra zeros,
/// as in `"*.2.3.00"`.
fn pattern_can_match_ipv4_host(hostname_pattern: &str) -> bool {
    let components: Vec<&str> = hostname_pattern.split('.').collect();
    // If there are more than 4, it can't match an IPv4 IP.
    if components.len() > 4 {
        return false;
    }
    // Components that are exactly "*" become 0. The others stay, and are
    // rejected when the result is parsed.
    let mut pieces: Vec<&str> = components
        .iter()
        .map(|component| if *component == "*" { "0" } else { *component })
        .collect();
    // A wildcard can match several components, so pad to four.
    while pieces.len() < 4 {
        pieces.push("0");
    }
    let wildcards_replaced = pieces.join(".");
    let mut ip_address = IPAddress::default();
    ip_address.assign_from_ip_literal(&wildcards_replaced) && ip_address.is_ipv4()
}

/// Returns whether `hostname_pattern` is a wildcard pattern that is a valid
/// hostname, with wildcards only beyond the eTLD+1: `"*.foo.com"` is valid,
/// `"*.com"` is not.
fn is_valid_wildcard_pattern<D: TrustworthyDeps>(deps: &D, hostname_pattern: &str) -> bool {
    // base::ReplaceChars: true if any wildcard was replaced. "z" does not map
    // to a hex digit, so IPv4 patterns are left for the test below.
    if !hostname_pattern.contains('*') {
        return false;
    }
    let wildcards_replaced = hostname_pattern.replace('*', "z");
    // A SchemeHostPort with a dummy scheme and port checks that the hostname
    // is valid.
    let url_text = format!("http://{wildcards_replaced}:80");
    let url = GURL::from_bytes(deps, url_text.as_bytes());
    let scheme_host_port = SchemeHostPort::from_gurl(deps, &url);
    if !scheme_host_port.is_valid() {
        // IPv4 has to be checked separately: "http://z.0.0.1/" is invalid,
        // but "http://0.0.0.1/" is valid.
        if !pattern_can_match_ipv4_host(hostname_pattern) {
            return false;
        }
    }
    // Wildcards may only appear beyond the eTLD+1. The C++ `.value()` CHECKs
    // that the registry is there; here a missing answer rejects the pattern.
    let Some(registry) = permissive_get_host_registry(
        deps.idna(),
        deps.suffix_set(),
        hostname_pattern,
        UnknownRegistryFilter::IncludeUnknownRegistries,
        PrivateRegistryFilter::IncludePrivateRegistries,
    ) else {
        return false;
    };
    // If there is no registrar portion, the pattern is invalid.
    if registry.is_empty() {
        return false;
    }
    // If the registrar portion contains a wildcard, the pattern is invalid.
    if registry.contains('*') {
        return false;
    }
    // The host before the registrar is the pattern without its suffix.
    let Some(host_before_registrar) =
        hostname_pattern.get(..hostname_pattern.len() - registry.len())
    else {
        return false;
    };
    let components: Vec<&str> = host_before_registrar
        .split('.')
        .filter(|component| !component.is_empty())
        .collect();
    // There must be a component before the registrar, and it must not hold a
    // wildcard.
    let Some(last) = components.last() else {
        return false;
    };
    if last.contains('*') {
        return false;
    }
    // A wildcard must be a whole component, and there are no adjacent ones.
    components
        .iter()
        .all(|component| !component.contains('*') || *component == "*")
}

/// Canonicalizes each component of `hostname_pattern`. Wildcard components,
/// and components that fail canonicalization, are kept as they are. For
/// example, `"TeSt.*.%46oo.com"` becomes `"test.*.foo.com"`.
fn canonicalize_pattern_components<D: TrustworthyDeps>(deps: &D, hostname_pattern: &str) -> String {
    let bytes = hostname_pattern.as_bytes();
    let mut output = CanonOutput::new();
    let mut current = 0;
    while current < bytes.len() {
        let begin = current;
        // Advance to the next "." or the end.
        let rest = bytes.get(begin..).unwrap_or(&[]);
        current = rest
            .iter()
            .position(|&byte| byte == b'.')
            .map_or(bytes.len(), |offset| begin + offset);
        let hostname = bytes.get(begin..current).unwrap_or(&[]);
        if hostname == b"*" || !canonicalize_host_substring(deps.idna(), hostname, &mut output) {
            // Failed to canonicalize this component; append it as it is.
            output.append(hostname);
        }
        if current < bytes.len() {
            output.push_back(b'.');
        }
        // Skip the dot, as the C++ for loop does.
        current += 1;
    }
    // The output is ASCII, or the bytes of the input between ASCII dots, so
    // it is valid UTF-8.
    String::from_utf8(output.view().to_vec()).unwrap_or_default()
}

/// Canonicalizes an allowlist of origins and wildcard patterns. Inputs that
/// fail are dropped, and appended to `rejected_patterns` if it is given.
fn canonicalize_allowlist<D: TrustworthyDeps>(
    deps: &D,
    origins_and_patterns_list: &[String],
    rejected_patterns: Option<&mut Vec<String>>,
) -> Vec<String> {
    let mut rejected_patterns = rejected_patterns;
    let mut result = Vec::new();
    for origin_or_pattern in origins_and_patterns_list {
        if origin_or_pattern.contains('*') {
            if is_valid_wildcard_pattern(deps, origin_or_pattern) {
                let canonicalized_pattern =
                    canonicalize_pattern_components(deps, origin_or_pattern);
                if !canonicalized_pattern.is_empty() {
                    result.push(canonicalized_pattern);
                    continue;
                }
            }
            // The C++ LOG(ERROR) is left out.
            if let Some(rejected) = rejected_patterns.as_mut() {
                rejected.push(origin_or_pattern.clone());
            }
            continue;
        }
        // Opaque origins are dropped, since they are unequal to any other.
        let url = GURL::from_bytes(deps, origin_or_pattern.as_bytes());
        let origin = Origin::create(deps, &url);
        if origin.opaque() {
            if let Some(rejected) = rejected_patterns.as_mut() {
                rejected.push(origin_or_pattern.clone());
            }
            continue;
        }
        // The serialization of a tuple origin is ASCII.
        result.push(String::from_utf8(origin.serialize()).unwrap_or_default());
    }
    result
}

/// Splits a comma-separated list, trims each entry, and canonicalizes it.
fn parse_secure_origin_allowlist<D: TrustworthyDeps>(
    deps: &D,
    origins_str: &str,
    rejected_patterns: Option<&mut Vec<String>>,
) -> Vec<String> {
    // base::SplitString of an empty string gives an empty vector.
    if origins_str.is_empty() {
        return Vec::new();
    }
    let origins: Vec<String> = origins_str
        .split(',')
        .map(|origin| trim_ascii_whitespace(origin).to_string())
        .collect();
    canonicalize_allowlist(deps, &origins, rejected_patterns)
}

/// Parses the `--unsafely-treat-insecure-origin-as-secure` switch of
/// `command_line`, and adds the ChromeOS entry for the Crostini container.
fn parse_secure_origin_allowlist_from_cmdline<D: TrustworthyDeps>(
    deps: &D,
    command_line: &CommandLine,
) -> Vec<String> {
    // The value is a comma-separated list of origins or origin patterns.
    let origins_str = if command_line.has_switch(UNSAFELY_TREAT_INSECURE_ORIGIN_AS_SECURE) {
        command_line.switch_value(UNSAFELY_TREAT_INSECURE_ORIGIN_AS_SECURE)
    } else {
        ""
    };
    let mut origin_patterns = parse_secure_origin_allowlist(deps, origins_str, None);
    // ChromeOS: the default VM and container are reached by the hostname
    // penguin.linux.test, whose port is not known, so a wildcard is used.
    origin_patterns.push("*.linux.test".to_string());
    origin_patterns
}

/// Returns whether `origin` matches an entry of `allowlist`: either the
/// serialized origin is an entry, or the host matches a wildcard pattern.
fn is_allowlisted(allowlist: &[String], origin: &Origin) -> bool {
    let serialized = origin.serialize();
    if allowlist
        .iter()
        .any(|entry| entry.as_bytes() == serialized.as_slice())
    {
        return true;
    }
    allowlist
        .iter()
        .any(|origin_or_pattern| match_pattern(origin.host(), origin_or_pattern))
}

/// Returns whether `scheme` is one that the user agent considers
/// authenticated: a secure or a local scheme.
fn is_scheme_considered_authenticated(scheme: &[u8]) -> bool {
    get_secure_schemes()
        .iter()
        .any(|secure| secure.as_bytes() == scheme)
        || get_local_schemes()
            .iter()
            .any(|local| local.as_bytes() == scheme)
}

/// `net::IsOriginPotentiallyTrustworthy`: the test of
/// <https://w3c.github.io/webappsec-secure-contexts/#potentially-trustworthy-origin>.
pub fn is_origin_potentially_trustworthy<D: TrustworthyDeps>(deps: &D, origin: &Origin) -> bool {
    // 1. An opaque origin is not trustworthy.
    if origin.opaque() {
        return false;
    }
    let scheme = origin.scheme();
    // 3. The https and wss schemes are trustworthy. This is GURL's
    // SchemeIsCryptographic.
    if GURL::scheme_is_cryptographic_str(scheme) {
        return true;
    }
    // 4 and 5. The host is localhost, or 127.0.0.0/8 or ::1.
    if is_localhost(&origin.get_url(deps)) {
        return true;
    }
    // 6. The file scheme is trustworthy.
    if scheme == b"file" {
        return true;
    }
    // 7. An authenticated scheme is trustworthy.
    if is_scheme_considered_authenticated(scheme) {
        return true;
    }
    // 8. An origin that is configured as trustworthy is.
    if SecureOriginAllowlist::get_instance().is_origin_allowlisted(deps, origin) {
        return true;
    }
    // 9. Otherwise it is not.
    false
}

/// `net::IsUrlPotentiallyTrustworthy`: the test of
/// <https://w3c.github.io/webappsec-secure-contexts/#potentially-trustworthy-url>.
pub fn is_url_potentially_trustworthy<D: TrustworthyDeps>(deps: &D, url: &GURL) -> bool {
    // 1. about:blank and about:srcdoc are trustworthy.
    if url.is_about_blank() || url.is_about_srcdoc() {
        return true;
    }
    // 2. The data scheme is trustworthy.
    if url.scheme_is(b"data") {
        return true;
    }
    // 3. Otherwise the origin decides. An authenticated scheme is trustworthy
    // even if it gives an opaque origin.
    let origin = Origin::create(deps, url);
    if origin.opaque() && is_scheme_considered_authenticated(url.scheme()) {
        return true;
    }
    is_origin_potentially_trustworthy(deps, &origin)
}

#[derive(Default)]
struct AllowlistState {
    cmdline_allowlist: Vec<String>,
    has_cmdline_been_parsed: bool,
    auxiliary_allowlist: Vec<String>,
}

/// `net::SecureOriginAllowlist`: the origins and hostname patterns that are
/// treated as trustworthy. The entries come from the command line and from
/// [`SecureOriginAllowlist::set_auxiliary_allowlist`]. The methods are safe to
/// call from any thread.
pub struct SecureOriginAllowlist {
    state: Mutex<AllowlistState>,
}

impl SecureOriginAllowlist {
    fn new() -> Self {
        SecureOriginAllowlist {
            state: Mutex::new(AllowlistState::default()),
        }
    }

    /// `GetInstance()`: the one allowlist of the process.
    pub fn get_instance() -> &'static SecureOriginAllowlist {
        static INSTANCE: OnceLock<SecureOriginAllowlist> = OnceLock::new();
        INSTANCE.get_or_init(SecureOriginAllowlist::new)
    }

    /// Reads the command line once, as `ParseCmdlineIfNeeded` does.
    fn parse_cmdline_if_needed<D: TrustworthyDeps>(state: &mut AllowlistState, deps: &D) {
        if !state.has_cmdline_been_parsed {
            let command_line = lock(process_command_line());
            state.cmdline_allowlist =
                parse_secure_origin_allowlist_from_cmdline(deps, &command_line);
            state.has_cmdline_been_parsed = true;
        }
    }

    /// `IsOriginAllowlisted`: whether `origin` matches the allowlist.
    pub fn is_origin_allowlisted<D: TrustworthyDeps>(&self, deps: &D, origin: &Origin) -> bool {
        let mut state = lock(&self.state);
        Self::parse_cmdline_if_needed(&mut state, deps);
        is_allowlisted(&state.cmdline_allowlist, origin)
            || is_allowlisted(&state.auxiliary_allowlist, origin)
    }

    /// `GetCurrentAllowlist`: the command-line entries, then the auxiliary
    /// entries.
    pub fn get_current_allowlist<D: TrustworthyDeps>(&self, deps: &D) -> Vec<String> {
        let mut state = lock(&self.state);
        Self::parse_cmdline_if_needed(&mut state, deps);
        let mut result = state.cmdline_allowlist.clone();
        result.extend(state.auxiliary_allowlist.iter().cloned());
        result
    }

    /// `SetAuxiliaryAllowlist`: replaces the auxiliary entries, such as those
    /// from the policy. Entries that are not valid are appended to
    /// `rejected_patterns`.
    pub fn set_auxiliary_allowlist<D: TrustworthyDeps>(
        &self,
        deps: &D,
        auxiliary_allowlist: &str,
        rejected_patterns: Option<&mut Vec<String>>,
    ) {
        let parsed_list =
            parse_secure_origin_allowlist(deps, auxiliary_allowlist, rejected_patterns);
        lock(&self.state).auxiliary_allowlist = parsed_list;
    }

    /// `ResetForTesting`: empties the allowlist. The command line is read
    /// again on the next use.
    pub fn reset_for_testing(&self) {
        let mut state = lock(&self.state);
        state.cmdline_allowlist.clear();
        state.has_cmdline_been_parsed = false;
        state.auxiliary_allowlist.clear();
    }

    /// `CanonicalizeAllowlistForTesting`.
    pub fn canonicalize_allowlist_for_testing<D: TrustworthyDeps>(
        deps: &D,
        allowlist: &[String],
        rejected_patterns: Option<&mut Vec<String>>,
    ) -> Vec<String> {
        canonicalize_allowlist(deps, allowlist, rejected_patterns)
    }
}
