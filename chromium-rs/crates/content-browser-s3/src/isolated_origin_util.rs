// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/isolated_origin_util.{h,cc}`.
//!
//! [`IsolatedOriginPattern`] holds isolated origin patterns, with the double
//! wildcard form `https://[*.]foo.com`, which isolates all the subdomains of
//! `foo.com`. [`IsolatedOriginUtil`] holds the checks that the C++ class
//! has as static functions.
//!
//! The URL functions come from the `deps` argument, which is the
//! [`TrustworthyDeps`] of the URL and registry code. The C++ uses the globals
//! of `url::` and the registry, and `network::IsOriginPotentiallyTrustworthy`.
//!
//! The `LOG(ERROR)` about an ignored port is not written: this crate has no
//! logging.

use net_base_s1::registry_controlled_domain::{
    host_has_registry_controlled_domain, PrivateRegistryFilter, UnknownRegistryFilter,
};
use net_base_s6::is_potentially_trustworthy::{is_origin_potentially_trustworthy, TrustworthyDeps};
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;
use url_s3::url_canon_stdurl::default_port_for_scheme;

/// `kAllSubdomainsWildcard`.
const ALL_SUBDOMAINS_WILDCARD: &[u8] = b"[*.]";

/// `url::kStandardSchemeSeparator`.
const STANDARD_SCHEME_SEPARATOR: &[u8] = b"://";

/// The first position of `needle` in `haystack`, as `std::string_view::find`.
fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// `IsolatedOriginPattern`: an origin that is isolated, possibly with all its
/// subdomains.
#[derive(Clone, Debug)]
pub struct IsolatedOriginPattern {
    /// The pattern as supplied at construction time, before normalisation.
    pattern: Vec<u8>,
    origin: Origin,
    isolate_all_subdomains: bool,
    is_valid: bool,
}

impl PartialEq for IsolatedOriginPattern {
    /// `operator==`. `pattern` is not compared: `foo.com` and `foo.com/`
    /// are equal, as both resolve to the same origin.
    fn eq(&self, other: &Self) -> bool {
        self.origin == other.origin
            && self.isolate_all_subdomains == other.isolate_all_subdomains
            && self.is_valid == other.is_valid
    }
}

impl Eq for IsolatedOriginPattern {}

impl IsolatedOriginPattern {
    /// `IsolatedOriginPattern(std::string_view pattern)`.
    pub fn new<D: TrustworthyDeps>(deps: &D, pattern: &[u8]) -> Self {
        let mut this = Self {
            pattern: Vec::new(),
            origin: Origin::new(),
            isolate_all_subdomains: false,
            is_valid: false,
        };
        this.parse(deps, pattern);
        this
    }

    /// `IsolatedOriginPattern(const url::Origin& origin)`: the pattern is the
    /// spec of the origin's URL.
    pub fn from_origin<D: TrustworthyDeps>(deps: &D, origin: &Origin) -> Self {
        let url = origin.get_url(deps);
        Self::new(deps, url.spec())
    }

    /// `origin()`: the origin of the pattern. It is opaque if parsing failed.
    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// `isolate_all_subdomains()`.
    pub fn isolate_all_subdomains(&self) -> bool {
        self.isolate_all_subdomains
    }

    /// `pattern()`: the pattern as it was given.
    pub fn pattern(&self) -> &[u8] {
        &self.pattern
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// `Parse`: checks that the pattern is `http` or `https` (or a host of
    /// another scheme that is valid for isolation), and builds the origin.
    /// Returns `true` on success.
    fn parse<D: TrustworthyDeps>(&mut self, deps: &D, unparsed_pattern: &[u8]) -> bool {
        self.pattern = unparsed_pattern.to_vec();
        self.origin = Origin::new();
        self.isolate_all_subdomains = false;
        self.is_valid = false;

        let Some(separator_at) = find_subslice(unparsed_pattern, STANDARD_SCHEME_SEPARATOR) else {
            return false;
        };
        if separator_at == 0 {
            return false;
        }
        // Skip over the scheme separator.
        let host_begin = separator_at + STANDARD_SCHEME_SEPARATOR.len();
        if host_begin >= unparsed_pattern.len() {
            return false;
        }
        let scheme_part = &unparsed_pattern[..host_begin];
        let host_part = &unparsed_pattern[host_begin..];

        // Empty schemes or hosts are invalid for isolation purposes.
        if host_part.is_empty() {
            return false;
        }

        let host_part = match host_part.strip_prefix(ALL_SUBDOMAINS_WILDCARD) {
            Some(rest) => {
                self.isolate_all_subdomains = true;
                rest
            }
            None => host_part,
        };

        let conformant_bytes = [scheme_part, host_part].concat();
        let conformant_url = GURL::from_bytes(deps, &conformant_bytes);
        self.origin = Origin::create(deps, &conformant_url);

        // Ports are ignored when matching isolated origins (see also
        // https://crbug.com/914511).
        let default_port = default_port_for_scheme(self.origin.scheme());
        if i32::from(self.origin.port()) != default_port {
            let mut url_bytes = self.origin.scheme().to_vec();
            url_bytes.extend_from_slice(STANDARD_SCHEME_SEPARATOR);
            url_bytes.extend_from_slice(self.origin.host());
            self.origin = Origin::create(deps, &GURL::from_bytes(deps, &url_bytes));
        }

        // Can't isolate subdomains of an IP address, must be a valid isolated
        // origin after processing.
        if (conformant_url.host_is_ip_address(deps) && self.isolate_all_subdomains)
            || !IsolatedOriginUtil::is_valid_isolated_origin(deps, &self.origin)
        {
            self.origin = Origin::new();
            self.isolate_all_subdomains = false;
            return false;
        }

        assert!(!self.is_valid || !self.origin.opaque());
        self.is_valid = true;
        true
    }
}

/// `IsolatedOriginUtil`: the static checks on origins.
pub struct IsolatedOriginUtil;

impl IsolatedOriginUtil {
    /// `DoesOriginMatchIsolatedOrigin`. Subdomains are considered to match
    /// isolated origins. Ports are not compared for a host name, and are
    /// compared for an IP address.
    pub fn does_origin_match_isolated_origin<D: UrlFunctions>(
        deps: &D,
        origin: &Origin,
        isolated_origin: &Origin,
    ) -> bool {
        // Don't match subdomains if the isolated origin is an IP address.
        if isolated_origin.get_url(deps).host_is_ip_address(deps) {
            return origin == isolated_origin;
        }
        // Compare scheme and hostname, but don't compare ports - see
        // https://crbug.com/914511.
        if origin.scheme() != isolated_origin.scheme() {
            return false;
        }
        // Subdomains of an isolated origin are considered to be in the same
        // isolated origin.
        origin.domain_is(isolated_origin.host())
    }

    /// `IsValidIsolatedOrigin`.
    pub fn is_valid_isolated_origin<D: TrustworthyDeps>(deps: &D, origin: &Origin) -> bool {
        Self::is_valid_isolated_origin_impl(deps, origin, true)
    }

    /// `IsValidOriginForOriginAgentClusterOptIn`: non-secure contexts cannot
    /// be isolated by opt-in.
    pub fn is_valid_origin_for_origin_agent_cluster_opt_in<D: TrustworthyDeps>(
        deps: &D,
        origin: &Origin,
    ) -> bool {
        Self::is_valid_isolated_origin_impl(deps, origin, false)
            && is_origin_potentially_trustworthy(deps, origin)
    }

    /// `IsValidOriginForOriginAgentClusterOptOut`.
    pub fn is_valid_origin_for_origin_agent_cluster_opt_out<D: TrustworthyDeps>(
        deps: &D,
        origin: &Origin,
    ) -> bool {
        Self::is_valid_isolated_origin_impl(deps, origin, false)
    }

    /// `IsValidIsolatedOriginImpl`. The legacy isolated origin case also
    /// needs a registry domain, and refuses a trailing dot in the host.
    fn is_valid_isolated_origin_impl<D: TrustworthyDeps>(
        deps: &D,
        origin: &Origin,
        is_legacy_isolated_origin_check: bool,
    ) -> bool {
        if origin.opaque() {
            return false;
        }

        // Isolated origins should have HTTP or HTTPS schemes. Hosts in other
        // schemes may not be compatible with subdomain matching.
        let origin_url = origin.get_url(deps);
        if !origin_url.scheme_is_http_or_https() {
            return false;
        }

        // IP addresses are allowed.
        if origin_url.host_is_ip_address(deps) {
            return true;
        }

        // Disallow hosts such as http://co.uk/, which don't have a valid
        // registry-controlled domain. This prevents subdomain matching from
        // grouping unrelated sites on a registry into the same origin.
        //
        // This is not relevant for opt-in origin isolation, which doesn't need
        // to match subdomains. (And it'd be bad to check this in that case, as
        // it prohibits http://localhost/; see https://crbug.com/1142894.)
        if is_legacy_isolated_origin_check {
            // The host of a valid origin is ASCII. Other bytes have no
            // registry, so the check fails for them.
            let Ok(host) = std::str::from_utf8(origin.host()) else {
                return false;
            };
            let has_registry_domain = host_has_registry_controlled_domain(
                deps.idna(),
                deps.suffix_set(),
                host,
                UnknownRegistryFilter::IncludeUnknownRegistries,
                PrivateRegistryFilter::IncludePrivateRegistries,
            );
            if !has_registry_domain {
                return false;
            }
        }

        // Disallow hosts with a trailing dot for legacy isolated origins, but
        // allow them for opt-in origin isolation since the spec says that they
        // represent a distinct origin:
        // https://url.spec.whatwg.org/#concept-domain.
        // Open item (alexmos): legacy isolated origins should probably support
        // trailing dots as well, but enabling this would require carefully
        // thinking about whether hosts without a trailing dot should match it.
        if is_legacy_isolated_origin_check && origin.host().last() == Some(&b'.') {
            return false;
        }

        true
    }

    /// `RemoveTrailingDotFromUrlIfNecessary`: the URL with the trailing dot of
    /// its host removed, or `None` if the host has no trailing dot.
    pub fn remove_trailing_dot_from_url_if_necessary<D: UrlFunctions>(
        deps: &D,
        url: &GURL,
    ) -> Option<GURL> {
        match url.host().split_last() {
            Some((b'.', host_without_dot)) if url.has_host() => {
                let mut replacements =
                    Replacements::new(url.spec(), url.parsed_for_possibly_invalid_spec());
                replacements.set_host_str(host_without_dot);
                Some(url.replace_components(deps, &replacements))
            }
            _ => None,
        }
    }

    /// `CreateOriginWithDefaultPortIfNecessary`: the origin with its default
    /// port. The origin must not be opaque.
    ///
    /// # Panics
    ///
    /// Panics if `origin` is opaque, as the `CHECK` of the C++ code does.
    pub fn create_origin_with_default_port_if_necessary(origin: &Origin) -> Origin {
        assert!(!origin.opaque());
        // A scheme without a default port gives -1, which is 65535 as a
        // uint16_t in the C++ code.
        let default_port = default_port_for_scheme(origin.scheme()) as u16;
        if origin.port() != default_port {
            Origin::create_from_normalized_tuple(
                origin.scheme().to_vec(),
                origin.host().to_vec(),
                default_port,
            )
        } else {
            origin.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
    use net_base_s6::is_potentially_trustworthy::TrustworthyDeps;
    use std::sync::OnceLock;
    use third_party_api::icu::Idna;
    use url_4::component::Component;
    use url_parse_s1::Url;
    use url_s1::canon_internal::CanonChar;
    use url_s1::canonicalizers::OtherCanonicalizers;
    use url_s1::parsed::Parsed;
    use url_s1::url_canon::{
        CanonHostInfo, CanonMode, CanonOutput, CharsetConverter, Replacements, SchemeType,
    };

    /// The IDNA of the tests: none, as in the default `Url`.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    static NO_IDNA: NoIdna = NoIdna;

    /// The public suffix list of the tests: none.
    fn no_suffixes() -> &'static RuleList {
        static RULES: OnceLock<RuleList> = OnceLock::new();
        RULES.get_or_init(|| RuleList::new(&[], &[]))
    }

    /// The URL functions of the tests, as in `content-browser-s2`. Every call is
    /// the call of `Url::default()`, which is the parser of `url-parse-s1`.
    struct UrlDeps;

    impl TrustworthyDeps for UrlDeps {
        fn idna(&self) -> &dyn Idna {
            &NO_IDNA
        }

        fn suffix_set(&self) -> &dyn SuffixSet {
            no_suffixes()
        }
    }

    impl OtherCanonicalizers for UrlDeps {
        fn canonicalize_path<T: CanonChar>(
            &self,
            path: Option<&[T]>,
            canon_mode: CanonMode,
            output: &mut CanonOutput,
            out_path: &mut Component,
        ) -> bool {
            Url::default().canonicalize_path(path, canon_mode, output, out_path)
        }

        fn canonicalize_file_host<T: CanonChar>(
            &self,
            spec: &[T],
            host: &Component,
            output: &mut CanonOutput,
            out_host: &mut Component,
        ) -> bool {
            Url::default().canonicalize_file_host(spec, host, output, out_host)
        }

        fn canonicalize_non_special_host<T: CanonChar>(
            &self,
            spec: &[T],
            host: &Component,
            output: &mut CanonOutput,
            out_host: &mut Component,
        ) -> bool {
            Url::default().canonicalize_non_special_host(spec, host, output, out_host)
        }

        fn canonicalize_standard_url<T: CanonChar>(
            &self,
            spec: &[T],
            parsed: &Parsed,
            scheme_type: SchemeType,
            query_converter: Option<&mut dyn CharsetConverter>,
            output: &mut CanonOutput,
            new_parsed: &mut Parsed,
        ) -> bool {
            Url::default().canonicalize_standard_url(
                spec,
                parsed,
                scheme_type,
                query_converter,
                output,
                new_parsed,
            )
        }
    }

    impl UrlFunctions for UrlDeps {
        fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool {
            UrlFunctions::extract_scheme(&Url::default(), spec, scheme)
        }

        fn parse_file_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
            Url::default().parse_file_url(spec)
        }

        fn parse_file_system_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
            Url::default().parse_file_system_url(spec)
        }

        fn parse_standard_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
            Url::default().parse_standard_url(spec)
        }

        fn parse_non_special_url_internal<T: CanonChar>(
            &self,
            spec: &[T],
            trim_path_end: bool,
        ) -> Parsed {
            Url::default().parse_non_special_url_internal(spec, trim_path_end)
        }

        fn parse_path_url<T: CanonChar>(&self, spec: &[T], trim_path_end: bool) -> Parsed {
            Url::default().parse_path_url(spec, trim_path_end)
        }

        fn is_relative_url<T: CanonChar>(
            &self,
            base_spec: &[u8],
            base_parsed: &Parsed,
            relative: &[T],
            is_base_hierarchical: bool,
            is_relative: &mut bool,
            relative_component: &mut Component,
        ) -> bool {
            UrlFunctions::is_relative_url(
                &Url::default(),
                base_spec,
                base_parsed,
                relative,
                is_base_hierarchical,
                is_relative,
                relative_component,
            )
        }
        #[allow(clippy::too_many_arguments)]
        fn resolve_relative_url<T: CanonChar>(
            &self,
            base_spec: &[u8],
            base_parsed: &Parsed,
            is_base_file: bool,
            relative: &[T],
            relative_component: Component,
            charset_converter: Option<&mut dyn CharsetConverter>,
            output: &mut CanonOutput,
            output_parsed: &mut Parsed,
        ) -> bool {
            UrlFunctions::resolve_relative_url(
                &Url::default(),
                base_spec,
                base_parsed,
                is_base_file,
                relative,
                relative_component,
                charset_converter,
                output,
                output_parsed,
            )
        }

        fn canonicalize_ip_address<T: CanonChar>(
            &self,
            host_view: &[T],
            output: &mut CanonOutput,
            host_info: &mut CanonHostInfo,
        ) {
            Url::default().canonicalize_ip_address(host_view, output, host_info)
        }

        fn parsed_length(&self, parsed: &Parsed) -> i32 {
            Url::default().parsed_length(parsed)
        }

        fn parsed_count_characters_before_ref(&self, parsed: &Parsed) -> i32 {
            Url::default().parsed_count_characters_before_ref(parsed)
        }

        fn parsed_get_content(&self, parsed: &Parsed) -> Component {
            Url::default().parsed_get_content(parsed)
        }

        fn default_port_for_scheme<T: CanonChar>(&self, scheme: &[T]) -> i32 {
            Url::default().default_port_for_scheme(scheme)
        }

        fn extract_file_name<T: CanonChar>(
            &self,
            spec: &[T],
            path: &Component,
            file_component: &mut Component,
        ) {
            Url::default().extract_file_name(spec, path, file_component)
        }
        #[allow(clippy::too_many_arguments)]
        fn replace_standard_url<T: CanonChar>(
            &self,
            base: &[u8],
            base_parsed: &Parsed,
            replacements: &Replacements<'_, T>,
            scheme_type: SchemeType,
            charset_converter: Option<&mut dyn CharsetConverter>,
            output: &mut CanonOutput,
            new_parsed: &mut Parsed,
        ) -> bool {
            Url::default().replace_standard_url(
                base,
                base_parsed,
                replacements,
                scheme_type,
                charset_converter,
                output,
                new_parsed,
            )
        }
    }

    fn gurl(text: &str) -> GURL {
        GURL::from_bytes(&UrlDeps, text.as_bytes())
    }

    fn origin_of(text: &str) -> Origin {
        Origin::create(&UrlDeps, &gurl(text))
    }

    fn pattern(text: &str) -> IsolatedOriginPattern {
        IsolatedOriginPattern::new(&UrlDeps, text.as_bytes())
    }

    #[test]
    fn plain_pattern_is_its_origin() {
        let p = pattern("https://foo.com");
        assert!(p.is_valid());
        assert!(!p.isolate_all_subdomains());
        assert_eq!(p.origin(), &origin_of("https://foo.com"));
        assert_eq!(p.pattern(), b"https://foo.com");
    }

    #[test]
    fn wildcard_pattern_isolates_all_subdomains() {
        let p = pattern("https://[*.]foo.com");
        assert!(p.is_valid());
        assert!(p.isolate_all_subdomains());
        assert_eq!(p.origin(), &origin_of("https://foo.com"));
        assert_eq!(p.pattern(), b"https://[*.]foo.com");
    }

    #[test]
    fn pattern_ignores_a_non_default_port() {
        let p = pattern("https://bar.com:8443");
        assert!(p.is_valid());
        assert_eq!(p.origin().port(), 443);
        assert_eq!(p.origin(), &origin_of("https://bar.com"));
    }

    #[test]
    fn invalid_patterns_are_refused() {
        for text in [
            "",
            "foo.com",
            "://foo.com",
            "https://",
            "https://[*.]",
            "ftp://foo.com",
        ] {
            let p = pattern(text);
            assert!(!p.is_valid(), "{text:?} must be refused");
            assert!(p.origin().opaque(), "{text:?} leaves an opaque origin");
            assert!(!p.isolate_all_subdomains(), "{text:?}");
        }
    }

    #[test]
    fn wildcard_on_an_ip_address_is_refused() {
        let wildcard = pattern("https://[*.]192.168.0.1");
        assert!(!wildcard.is_valid());
        assert!(!wildcard.isolate_all_subdomains());
        let plain = pattern("https://192.168.0.1");
        assert!(plain.is_valid());
        assert!(!plain.isolate_all_subdomains());
    }

    #[test]
    fn equality_ignores_the_pattern_text() {
        assert_eq!(pattern("https://foo.com"), pattern("https://foo.com/"));
        assert_ne!(pattern("https://foo.com"), pattern("https://[*.]foo.com"));
    }

    #[test]
    fn from_origin_uses_the_spec_of_the_origin_url() {
        let from = IsolatedOriginPattern::from_origin(&UrlDeps, &origin_of("https://foo.com"));
        assert_eq!(from.pattern(), b"https://foo.com/");
        assert_eq!(from, pattern("https://foo.com"));
    }

    #[test]
    fn legacy_check_needs_a_registry_domain() {
        assert!(IsolatedOriginUtil::is_valid_isolated_origin(
            &UrlDeps,
            &origin_of("https://foo.com")
        ));
        assert!(!IsolatedOriginUtil::is_valid_isolated_origin(
            &UrlDeps,
            &origin_of("http://localhost")
        ));
    }

    #[test]
    fn opt_in_needs_a_secure_origin_and_opt_out_does_not() {
        assert!(
            IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_in(
                &UrlDeps,
                &origin_of("https://foo.com")
            )
        );
        assert!(
            !IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_in(
                &UrlDeps,
                &origin_of("http://foo.com")
            )
        );
        assert!(
            IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_in(
                &UrlDeps,
                &origin_of("http://localhost")
            )
        );
        assert!(
            IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_out(
                &UrlDeps,
                &origin_of("http://localhost")
            )
        );
        assert!(
            IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_out(
                &UrlDeps,
                &origin_of("http://foo.com")
            )
        );
    }

    #[test]
    fn opaque_and_non_http_origins_are_never_valid() {
        let opaque = Origin::new();
        assert!(!IsolatedOriginUtil::is_valid_isolated_origin(
            &UrlDeps, &opaque
        ));
        assert!(
            !IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_in(&UrlDeps, &opaque)
        );
        assert!(
            !IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_out(
                &UrlDeps, &opaque
            )
        );
        let ftp = origin_of("ftp://foo.com");
        assert!(
            !IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_out(&UrlDeps, &ftp)
        );
    }

    #[test]
    fn ip_addresses_are_valid_isolated_origins() {
        assert!(IsolatedOriginUtil::is_valid_isolated_origin(
            &UrlDeps,
            &origin_of("https://192.168.0.1")
        ));
        assert!(
            IsolatedOriginUtil::is_valid_origin_for_origin_agent_cluster_opt_out(
                &UrlDeps,
                &origin_of("http://192.168.0.1")
            )
        );
    }

    #[test]
    fn subdomains_match_the_isolated_origin() {
        let isolated = origin_of("https://foo.com");
        assert!(IsolatedOriginUtil::does_origin_match_isolated_origin(
            &UrlDeps,
            &origin_of("https://a.foo.com"),
            &isolated
        ));
        assert!(IsolatedOriginUtil::does_origin_match_isolated_origin(
            &UrlDeps,
            &origin_of("https://foo.com:8443"),
            &isolated
        ));
        assert!(!IsolatedOriginUtil::does_origin_match_isolated_origin(
            &UrlDeps,
            &origin_of("http://a.foo.com"),
            &isolated
        ));
        assert!(!IsolatedOriginUtil::does_origin_match_isolated_origin(
            &UrlDeps,
            &origin_of("https://notfoo.com"),
            &isolated
        ));
        assert!(!IsolatedOriginUtil::does_origin_match_isolated_origin(
            &UrlDeps,
            &origin_of("https://foo.com.evil.com"),
            &isolated
        ));
    }

    #[test]
    fn an_ip_address_matches_only_itself_with_its_port() {
        let isolated = origin_of("https://192.168.0.1");
        assert!(IsolatedOriginUtil::does_origin_match_isolated_origin(
            &UrlDeps,
            &origin_of("https://192.168.0.1"),
            &isolated
        ));
        assert!(!IsolatedOriginUtil::does_origin_match_isolated_origin(
            &UrlDeps,
            &origin_of("https://192.168.0.1:444"),
            &isolated
        ));
    }

    #[test]
    fn trailing_dot_is_removed_from_the_host_only_when_present() {
        let with_dot = gurl("https://foo.com./a");
        let removed =
            IsolatedOriginUtil::remove_trailing_dot_from_url_if_necessary(&UrlDeps, &with_dot);
        assert_eq!(
            removed.map(|url| url.spec().to_vec()),
            Some(b"https://foo.com/a".to_vec())
        );
        let without = gurl("https://foo.com/a");
        assert!(
            IsolatedOriginUtil::remove_trailing_dot_from_url_if_necessary(&UrlDeps, &without)
                .is_none()
        );
    }

    #[test]
    fn default_port_replaces_a_non_default_port() {
        let with_port = origin_of("https://foo.com:8443");
        assert_eq!(
            IsolatedOriginUtil::create_origin_with_default_port_if_necessary(&with_port),
            origin_of("https://foo.com")
        );
        let default = origin_of("https://foo.com");
        assert_eq!(
            IsolatedOriginUtil::create_origin_with_default_port_if_necessary(&default),
            default
        );
    }
}
