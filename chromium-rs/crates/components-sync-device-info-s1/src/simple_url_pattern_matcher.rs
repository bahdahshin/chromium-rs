// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/url_pattern/simple_url_pattern_matcher.h` and `.cc`.
//!
//! The C++ code uses three libraries that no crate ports: `liburlpattern`
//! (pattern parser, constructor string parser and pattern matching),
//! `re2` (regular expressions) and `url_pattern_util` (the encoding callbacks
//! and the IPv6 test). They are taken as the methods of the trait
//! [`UrlPatternEngine`]. Everything else is ported: the constructor string
//! handling, the base URL rules, the default port rule, the compilation of
//! each component, and the matching against a [`GURL`].
//!
//! A test engine that implements the trait is in `test_support`, in the tests
//! of this module.

use url_s2::gurl::GURL;
use url_s2::url_util::{get_standard_schemes, is_standard};

/// The encoding callbacks of `url_pattern_util` (`ProtocolEncodeCallback`,
/// `HostnameEncodeCallback`, and so on), by the component they serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeKind {
    Protocol,
    Username,
    Password,
    Hostname,
    Ipv6Hostname,
    Port,
    /// `StandardURLPathnameEncodeCallback`.
    StandardPathname,
    /// `PathURLPathnameEncodeCallback`.
    PathPathname,
    Search,
    Hash,
}

/// `liburlpattern::Options`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub delimiter_list: &'static str,
    pub prefix_list: &'static str,
    pub sensitive: bool,
    pub strict: bool,
}

// https://urlpattern.spec.whatwg.org/#default-options
const DEFAULT_OPTIONS: Options = Options {
    delimiter_list: "",
    prefix_list: "",
    sensitive: true,
    strict: true,
};
// https://urlpattern.spec.whatwg.org/#hostname-options
const HOSTNAME_OPTIONS: Options = Options {
    delimiter_list: ".",
    prefix_list: "",
    sensitive: true,
    strict: true,
};
// https://urlpattern.spec.whatwg.org/#pathname-options
const PATHNAME_OPTIONS: Options = Options {
    delimiter_list: "/",
    prefix_list: "/",
    sensitive: true,
    strict: true,
};

/// The fields of `liburlpattern::ConstructorStringParser::Result` that the
/// matcher reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConstructorStringResult {
    pub protocol: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub hostname: Option<String>,
    pub port: Option<String>,
    pub pathname: Option<String>,
    pub search: Option<String>,
    pub hash: Option<String>,
}

/// What the matcher needs from `liburlpattern`, `re2` and `url_pattern_util`.
///
/// `Pattern` is a compiled `liburlpattern::Pattern` and `Regex` a compiled
/// `re2::RE2`. The strings are the text of the C++ strings. Errors of the
/// pattern parser are only reported as a message, since the matcher replaces
/// them with its own message.
pub trait UrlPatternEngine {
    type Pattern;
    type Regex;

    /// `liburlpattern::Parse`, with the encoding callback of `encode`.
    fn parse_pattern(
        &self,
        pattern: &str,
        encode: EncodeKind,
        options: &Options,
    ) -> Result<Self::Pattern, String>;
    /// `Pattern::HasRegexGroups`.
    fn pattern_has_regex_groups(&self, pattern: &Self::Pattern) -> bool;
    /// `Pattern::CanDirectMatch`.
    fn pattern_can_direct_match(&self, pattern: &Self::Pattern) -> bool;
    /// `Pattern::DirectMatch`.
    fn pattern_direct_match(&self, pattern: &Self::Pattern, value: &str) -> bool;
    /// `Pattern::GenerateRegexString`. ECMAScript's `[^]+?` for a segment
    /// wildcard with an empty delimiter list appears in this string.
    fn pattern_generate_regex_string(&self, pattern: &Self::Pattern) -> String;
    /// `liburlpattern::EscapePatternStringAndAppend`.
    fn escape_pattern_string(&self, input: &str) -> String;
    /// `liburlpattern::ConstructorStringParser`. `on_protocol` is called with
    /// the protocol when the parser finds one. Its error ends the parse with
    /// that message. Its boolean is `protocol matches a special scheme`.
    fn parse_constructor_string(
        &self,
        input: &str,
        on_protocol: &mut dyn FnMut(&str) -> Result<bool, String>,
    ) -> Result<ConstructorStringResult, String>;
    /// `re2::RE2`. None when the pattern does not compile (`ok()` is false).
    fn compile_regex(&self, pattern: &str) -> Option<Self::Regex>;
    /// `RE2::FullMatch`.
    fn regex_full_match(&self, regex: &Self::Regex, value: &str) -> bool;
    /// The encoding callbacks of `url_pattern_util`.
    fn encode(&self, kind: EncodeKind, value: &str) -> String;
    /// `url_pattern_util::TreatAsIPv6Hostname`.
    fn treat_as_ipv6_hostname(&self, hostname: &str) -> bool;
    /// `url::DefaultPortForScheme`. None where C++ returns `PORT_UNSPECIFIED`.
    fn default_port_for_scheme(&self, scheme: &str) -> Option<i32>;
}

/// The text of a GURL component. A canonical GURL is ASCII, since non-ASCII
/// text is percent-encoded, so no byte is replaced.
fn gurl_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The text of a GURL component for matching: None when it is not UTF-8.
fn gurl_match_text(bytes: &[u8]) -> Option<&str> {
    std::str::from_utf8(bytes).ok()
}

/// `EscapePatternString`.
fn escape_pattern_string<E: UrlPatternEngine>(engine: &E, input: &str) -> String {
    engine.escape_pattern_string(input)
}

/// Utility function to determine if a pathname is absolute or not. We do some
/// additional checking for escaped or grouped slashes.
///
/// Note: This is partially copied from
/// third_party/blink/renderer/core/url_pattern/url_pattern.cc
pub fn is_absolute_pathname(pathname: &str) -> bool {
    match pathname.as_bytes() {
        [] => false,
        [b'/', ..] => true,
        // Patterns treat escaped slashes and slashes within an explicit
        // grouping as valid leading slashes, for example "\/foo" or "{/foo}".
        // Slashes within a custom regexp group do not count.
        [b'\\' | b'{', b'/', ..] => true,
        _ => false,
    }
}

/// `ResolveRelativePathnamePattern`.
fn resolve_relative_pathname_pattern<E: UrlPatternEngine>(
    engine: &E,
    base_url: Option<&GURL>,
    pathname: &str,
) -> String {
    if let Some(base_url) = base_url {
        if base_url.is_standard() && !is_absolute_pathname(pathname) {
            let mut base_path = escape_pattern_string(engine, &gurl_text(base_url.path()));
            if let Some(slash_index) = base_path.rfind('/') {
                // Extract the baseURL path up to and including the last slash.
                // Append the relative init pathname to it.
                base_path.truncate(slash_index + 1);
                base_path.push_str(pathname);
                return base_path;
            }
        }
    }
    pathname.to_string()
}

/// `SimpleUrlPatternMatcher::PatternInit`: the eight components of a URL
/// pattern, as strings. This is `URLPatternInit` without `baseURL`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PatternInit {
    protocol: Option<String>,
    username: Option<String>,
    password: Option<String>,
    hostname: Option<String>,
    port: Option<String>,
    pathname: Option<String>,
    search: Option<String>,
    hash: Option<String>,
}

impl PatternInit {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        protocol: Option<String>,
        username: Option<String>,
        password: Option<String>,
        hostname: Option<String>,
        port: Option<String>,
        pathname: Option<String>,
        search: Option<String>,
        hash: Option<String>,
    ) -> Self {
        Self {
            protocol,
            username,
            password,
            hostname,
            port,
            pathname,
            search,
            hash,
        }
    }

    pub fn protocol(&self) -> &Option<String> {
        &self.protocol
    }
    pub fn username(&self) -> &Option<String> {
        &self.username
    }
    pub fn password(&self) -> &Option<String> {
        &self.password
    }
    pub fn hostname(&self) -> &Option<String> {
        &self.hostname
    }
    pub fn port(&self) -> &Option<String> {
        &self.port
    }
    pub fn pathname(&self) -> &Option<String> {
        &self.pathname
    }
    pub fn search(&self) -> &Option<String> {
        &self.search
    }
    pub fn hash(&self) -> &Option<String> {
        &self.hash
    }
}

/// `SimpleUrlPatternMatcher::Component`: one compiled component of a pattern.
pub struct Component<E: UrlPatternEngine> {
    pattern: E::Pattern,
    /// None if `pattern` supports direct matching.
    regex: Option<E::Regex>,
}

impl<E: UrlPatternEngine> Component<E> {
    /// Compiles a component from a pattern. None is the pattern `*`.
    /// https://urlpattern.spec.whatwg.org/#compile-a-component
    pub fn create(
        engine: &E,
        pattern: Option<&str>,
        encode: EncodeKind,
        options: &Options,
    ) -> Result<Self, String> {
        let parsed = engine
            .parse_pattern(pattern.unwrap_or("*"), encode, options)
            .map_err(|_| "Failed to parse pattern".to_string())?;
        if engine.pattern_has_regex_groups(&parsed) {
            return Err("Regexp groups are not supported".to_string());
        }
        let regex = if engine.pattern_can_direct_match(&parsed) {
            None
        } else {
            let mut regex_string = engine.pattern_generate_regex_string(&parsed);
            if options.delimiter_list.is_empty() {
                // When `delimiter_list` is empty, `liburlpattern` generates the
                // ECMAScript segment wildcard regexp `[^]+?`, which is invalid
                // in RE2: `[^]` treats `]` as a literal character inside an
                // unclosed character class. Custom regexp groups are rejected
                // above and fixed text is escaped, so `[^]+?` can only come
                // from a segment wildcard. Replace it with `.+?`, as
                // `kFullWildcardRegex` uses `.*`.
                regex_string = regex_string.replace("[^]+?", ".+?");
            }
            match engine.compile_regex(&regex_string) {
                Some(regex) => Some(regex),
                None => {
                    return Err(format!("Failed to compile pattern {regex_string}"));
                }
            }
        };
        Ok(Self {
            pattern: parsed,
            regex,
        })
    }

    /// `Match`: whether `value` matches the component. This partially
    /// implements the `match` method of URLPattern.
    ///
    /// # Panics
    ///
    /// Never, since `create` makes a regexp for every pattern that cannot
    /// match directly. The panic is the C++ `CHECK(regex_)`.
    pub fn match_value(&self, engine: &E, value: &str) -> bool {
        if engine.pattern_can_direct_match(&self.pattern) {
            return engine.pattern_direct_match(&self.pattern, value);
        }
        let regex = self.regex.as_ref().expect(
            "CHECK(regex_): create compiles a regexp when the pattern cannot match directly",
        );
        engine.regex_full_match(regex, value)
    }
}

/// `ParseConstructorString`.
fn parse_constructor_string<E: UrlPatternEngine>(
    engine: &E,
    constructor_string: &str,
    protocol_component_out: &mut Option<Component<E>>,
    protocol_matches_a_special_scheme_flag_out: &mut bool,
) -> Result<ConstructorStringResult, String> {
    let mut protocol_component: Option<Component<E>> = None;
    let mut protocol_matches_a_special_scheme_flag = false;
    let result = engine.parse_constructor_string(constructor_string, &mut |protocol_string| {
        // Spec: Let protocol component be the result of compiling a component
        // given protocol string, canonicalize a protocol, and default options.
        let component = Component::create(
            engine,
            Some(protocol_string),
            EncodeKind::Protocol,
            &DEFAULT_OPTIONS,
        )
        .map_err(|error| format!("{error} for protocol"))?;
        // Spec: If the result of running protocol component matches a special
        // scheme given protocol component is true, then set parser's protocol
        // matches a special scheme flag to true.
        protocol_matches_a_special_scheme_flag = get_standard_schemes()
            .iter()
            .any(|scheme| component.match_value(engine, scheme));
        protocol_component = Some(component);
        Ok(protocol_matches_a_special_scheme_flag)
    })?;
    if let Some(component) = protocol_component {
        *protocol_component_out = Some(component);
    }
    *protocol_matches_a_special_scheme_flag_out = protocol_matches_a_special_scheme_flag;
    Ok(result)
}

/// Compiled matcher for a URL pattern: the eight components.
pub struct SimpleUrlPatternMatcher<E: UrlPatternEngine> {
    protocol: Component<E>,
    username: Component<E>,
    password: Component<E>,
    hostname: Component<E>,
    port: Component<E>,
    pathname: Component<E>,
    search: Component<E>,
    hash: Component<E>,
}

impl<E: UrlPatternEngine> SimpleUrlPatternMatcher<E> {
    /// Creates a matcher from a constructor string and a base URL. If the
    /// constructor string is invalid or it contains a regexp group, this
    /// returns an error string. If `base_url` is None, relative patterns in
    /// `constructor_string` produce an error.
    pub fn create(
        engine: &E,
        constructor_string: &str,
        base_url: Option<&GURL>,
    ) -> Result<Box<Self>, String> {
        let mut protocol_component: Option<Component<E>> = None;
        let mut protocol_matches_a_special_scheme_flag = false;
        let pattern_init = Self::create_pattern_init(
            engine,
            constructor_string,
            base_url,
            &mut protocol_component,
            &mut protocol_matches_a_special_scheme_flag,
        )?;
        Self::create_from_pattern_init(
            engine,
            &pattern_init,
            protocol_component,
            protocol_matches_a_special_scheme_flag,
        )
    }

    /// Creates a `PatternInit` from the result of parsing a constructor string
    /// and applying `base_url` if given. Also processes the default port of
    /// the protocol. If `base_url` is None, relative or incomplete PatternInits
    /// produce an error.
    /// https://urlpattern.spec.whatwg.org/#parse-a-constructor-string
    /// https://urlpattern.spec.whatwg.org/#process-a-urlpatterninit
    ///
    /// `protocol_component_out` and `protocol_matches_a_special_scheme_flag_out`
    /// receive the Component of the protocol and the flag that the parser
    /// computes while it reads the constructor string.
    fn create_pattern_init(
        engine: &E,
        constructor_string: &str,
        base_url: Option<&GURL>,
        protocol_component_out: &mut Option<Component<E>>,
        protocol_matches_a_special_scheme_flag_out: &mut bool,
    ) -> Result<PatternInit, String> {
        if let Some(base_url) = base_url {
            if !base_url.is_valid() {
                return Err("Invalid base URL".to_string());
            }
        }

        let init = parse_constructor_string(
            engine,
            constructor_string,
            protocol_component_out,
            protocol_matches_a_special_scheme_flag_out,
        )?;

        // Spec: Let processedInit be the result of process a URLPatternInit
        // given init, "pattern", null, null, null, null, null, null, null, and
        // null. The following code runs shortcuts of the steps of "process a
        // URLPatternInit". If base_url is required to complete the
        // URLPatternInit according to the spec but is not given, an error is
        // returned.
        //
        // [protocol]
        // Note: "process a base URL string" returns the result of "escaping a
        // pattern string" when the type is "pattern".
        if init.protocol.is_none() && base_url.is_none() {
            return Err("Protocol may not be omitted".to_string());
        }
        let protocol = match (&init.protocol, base_url) {
            (Some(protocol), _) => protocol.clone(),
            (None, Some(base_url)) => escape_pattern_string(engine, &gurl_text(base_url.scheme())),
            (None, None) => return Err("Protocol may not be omitted".to_string()),
        };
        // [username] and [password]: "process username for init" and
        // "process password for init" do nothing when the type is "pattern".
        let username = init.username.clone();
        let password = init.password.clone();
        // [hostname]
        let hostname = match (&init.hostname, base_url) {
            (Some(hostname), _) => Some(hostname.clone()),
            (None, Some(base_url)) if init.protocol.is_none() => {
                Some(escape_pattern_string(engine, &gurl_text(base_url.host())))
            }
            (None, _) => None,
        };
        // [port]
        let mut port = match (&init.port, base_url) {
            (Some(port), _) => Some(port.clone()),
            (None, Some(base_url)) if init.protocol.is_none() && init.hostname.is_none() => {
                Some(gurl_text(&base_url.get_port()))
            }
            (None, _) => None,
        };
        // [pathname]
        if base_url.is_none()
            && init.pathname.is_some()
            && is_standard(Some(protocol.as_bytes()))
            && !init.pathname.as_deref().is_some_and(is_absolute_pathname)
        {
            return Err("Relative pathname not allowed".to_string());
        }
        let pathname = match &init.pathname {
            Some(pathname) => Some(resolve_relative_pathname_pattern(
                engine, base_url, pathname,
            )),
            None if init.protocol.is_some()
                || init.hostname.is_some()
                || init.port.is_some()
                || base_url.is_none() =>
            {
                None
            }
            None => {
                base_url.map(|base_url| escape_pattern_string(engine, &gurl_text(base_url.path())))
            }
        };
        // [search]
        let search = match (&init.search, base_url) {
            (Some(search), _) => Some(search.clone()),
            (None, Some(base_url))
                if init.protocol.is_none()
                    && init.hostname.is_none()
                    && init.port.is_none()
                    && init.pathname.is_none() =>
            {
                Some(escape_pattern_string(engine, &gurl_text(base_url.query())))
            }
            (None, _) => None,
        };
        // [hash]
        let hash = match (&init.hash, base_url) {
            (Some(hash), _) => Some(hash.clone()),
            (None, Some(base_url))
                if init.protocol.is_none()
                    && init.hostname.is_none()
                    && init.port.is_none()
                    && init.pathname.is_none()
                    && init.search.is_none() =>
            {
                Some(escape_pattern_string(engine, &gurl_text(base_url.r#ref())))
            }
            (None, _) => None,
        };

        // Treat the default port as an empty string pattern. This is the
        // "initialize a URLPattern" step.
        // https://urlpattern.spec.whatwg.org/#urlpattern-initialize
        if let Some(port_text) = &port {
            if let Some(default_port) = engine.default_port_for_scheme(&protocol) {
                if default_port.to_string() == *port_text {
                    port = Some(String::new());
                }
            }
        }

        Ok(PatternInit::new(
            Some(protocol),
            username,
            password,
            hostname,
            port,
            pathname,
            search,
            hash,
        ))
    }

    /// Creates a matcher from a `PatternInit`, a precomputed protocol component
    /// and the `protocol matches a special scheme` flag.
    ///
    /// # Panics
    ///
    /// If `pattern` has no protocol. `create_pattern_init` always sets one: the
    /// C++ `CHECK(pattern.protocol())`.
    fn create_from_pattern_init(
        engine: &E,
        pattern: &PatternInit,
        precomputed_protocol_component: Option<Component<E>>,
        mut protocol_matches_a_special_scheme_flag: bool,
    ) -> Result<Box<Self>, String> {
        // We run the steps of compiling components in the "initialize a
        // URLPattern" step.
        // https://urlpattern.spec.whatwg.org/#urlpattern-initialize
        //
        // We always provide base_url when creating a matcher, so the protocol is
        // set: the C++ CHECK.
        let protocol = pattern
            .protocol()
            .as_deref()
            .expect("CHECK(pattern.protocol()): the protocol is always set");
        let protocol_component = match precomputed_protocol_component {
            Some(component) => component,
            None => {
                // Spec: Set this's protocol component to the result of
                // compiling a component given processedInit["protocol"],
                // canonicalize a protocol, and default options.
                let component = Component::create(
                    engine,
                    Some(protocol),
                    EncodeKind::Protocol,
                    &DEFAULT_OPTIONS,
                )
                .map_err(|error| format!("{error} for protocol"))?;
                protocol_matches_a_special_scheme_flag = get_standard_schemes()
                    .iter()
                    .any(|scheme| component.match_value(engine, scheme));
                component
            }
        };

        // Spec: Set this's username component to the result of compiling a
        // component given processedInit["username"], canonicalize a username,
        // and default options.
        let username = Component::create(
            engine,
            pattern.username().as_deref(),
            EncodeKind::Username,
            &DEFAULT_OPTIONS,
        )
        .map_err(|error| format!("{error} for username"))?;
        // Spec: the password component, with canonicalize a password.
        let password = Component::create(
            engine,
            pattern.password().as_deref(),
            EncodeKind::Password,
            &DEFAULT_OPTIONS,
        )
        .map_err(|error| format!("{error} for password"))?;
        // Spec: the hostname component. An IPv6 address uses the IPv6
        // canonicalizer. A missing hostname is compared as the empty string.
        let hostname_text = pattern.hostname().as_deref().unwrap_or("");
        let hostname_encode = if engine.treat_as_ipv6_hostname(hostname_text) {
            EncodeKind::Ipv6Hostname
        } else {
            EncodeKind::Hostname
        };
        let hostname = Component::create(
            engine,
            pattern.hostname().as_deref(),
            hostname_encode,
            &HOSTNAME_OPTIONS,
        )
        .map_err(|error| format!("{error} for hostname"))?;
        // Spec: the port component, with canonicalize a port.
        let port = Component::create(
            engine,
            pattern.port().as_deref(),
            EncodeKind::Port,
            &DEFAULT_OPTIONS,
        )
        .map_err(|error| format!("{error} for port"))?;
        // Spec: if the protocol matches a special scheme, the pathname uses the
        // pathname options and the standard canonicalizer. Otherwise it uses the
        // opaque pathname canonicalizer and the default options.
        let (pathname_encode, pathname_options) = if protocol_matches_a_special_scheme_flag {
            (EncodeKind::StandardPathname, &PATHNAME_OPTIONS)
        } else {
            (EncodeKind::PathPathname, &DEFAULT_OPTIONS)
        };
        let pathname = Component::create(
            engine,
            pattern.pathname().as_deref(),
            pathname_encode,
            pathname_options,
        )
        .map_err(|error| format!("{error} for pathname"))?;
        // Spec: the search component, with canonicalize a search.
        let search = Component::create(
            engine,
            pattern.search().as_deref(),
            EncodeKind::Search,
            &DEFAULT_OPTIONS,
        )
        .map_err(|error| format!("{error} for search"))?;
        // Spec: the hash component, with canonicalize a hash.
        let hash = Component::create(
            engine,
            pattern.hash().as_deref(),
            EncodeKind::Hash,
            &DEFAULT_OPTIONS,
        )
        .map_err(|error| format!("{error} for hash"))?;

        Ok(Box::new(Self::new(
            protocol_component,
            username,
            password,
            hostname,
            port,
            pathname,
            search,
            hash,
        )))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        protocol: Component<E>,
        username: Component<E>,
        password: Component<E>,
        hostname: Component<E>,
        port: Component<E>,
        pathname: Component<E>,
        search: Component<E>,
        hash: Component<E>,
    ) -> Self {
        Self {
            protocol,
            username,
            password,
            hostname,
            port,
            pathname,
            search,
            hash,
        }
    }

    /// Performs the `test` method of URLPattern with a URL.
    /// https://urlpattern.spec.whatwg.org/#dom-urlpattern-test
    ///
    /// A component whose GURL text is not UTF-8 does not match.
    pub fn match_url(&self, engine: &E, url: &GURL) -> bool {
        let (
            Some(scheme),
            Some(username),
            Some(password),
            Some(host),
            Some(port),
            Some(path),
            Some(query),
            Some(reference),
        ) = (
            gurl_match_text(url.scheme()),
            gurl_match_text(url.username()),
            gurl_match_text(url.password()),
            gurl_match_text(url.host()),
            gurl_match_text(url.port()),
            gurl_match_text(url.path()),
            gurl_match_text(url.query()),
            gurl_match_text(url.r#ref()),
        )
        else {
            return false;
        };
        self.protocol.match_value(engine, scheme)
            && self.username.match_value(engine, username)
            && self.password.match_value(engine, password)
            && self.hostname.match_value(engine, host)
            && self.port.match_value(engine, port)
            && self.pathname.match_value(engine, path)
            && self.search.match_value(engine, query)
            && self.hash.match_value(engine, reference)
    }

    /// Matches only the `host` component of the pattern. Used by Connection
    /// Allowlists (https://wicg.github.io/connection-allowlists/) to decide
    /// whether host resolution for a host is allowed.
    pub fn host_only_match(&self, engine: &E, url: &GURL) -> bool {
        match gurl_match_text(url.host()) {
            Some(host) => self.hostname.match_value(engine, host),
            None => false,
        }
    }
}

#[cfg(test)]
mod absolute_pathname_tests {
    use super::*;

    #[test]
    fn empty_pathname_is_not_absolute() {
        assert!(!is_absolute_pathname(""));
    }

    #[test]
    fn leading_slash_is_absolute() {
        assert!(is_absolute_pathname("/"));
        assert!(is_absolute_pathname("/foo"));
    }

    #[test]
    fn escaped_or_grouped_slash_is_absolute() {
        assert!(is_absolute_pathname("\\/foo"));
        assert!(is_absolute_pathname("{/foo}"));
    }

    #[test]
    fn relative_pathnames_are_not_absolute() {
        assert!(!is_absolute_pathname("foo"));
        assert!(!is_absolute_pathname("foo/"));
        assert!(!is_absolute_pathname("\\"));
        assert!(!is_absolute_pathname("{"));
        assert!(!is_absolute_pathname("\\foo"));
        assert!(!is_absolute_pathname("{foo}"));
    }
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
