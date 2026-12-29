// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `url/gurl.h` and `url/gurl.cc`: the `GURL` class, a parsed and canonical URL.
//!
//! Parsing and canonicalization call the parser, which is not ported yet, so
//! every constructor and every method that needs them takes a
//! [`UrlFunctions`] value. The parser helpers that `gurl.cc` uses from
//! `url_parse.cc` are trait methods too.
//!
//! The spec is kept as bytes, as the C++ `std::string` is. Methods that return
//! `std::string` return `Vec<u8>`, and those that return `std::string_view`
//! return `&[u8]`.

use std::cmp::Ordering;
use std::fmt;
use std::hash::Hash;
use std::hash::Hasher;
use std::sync::OnceLock;

use url_4::component::Component;
use url_s1::canon_internal::CanonChar;
use url_s1::parsed::ComponentExt;
use url_s1::parsed::Parsed;
use url_s1::parsed::PORT_UNSPECIFIED;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::Replacements;

use crate::url_canon_stdstring::StdStringCanonOutput;
use crate::url_util::domain_is;
use crate::url_util::is_referrer_scheme;
use crate::url_util::is_standard;
use crate::url_util::UrlFunctions;

/// The part of `perfetto::TracedValue` that [`GURL::write_into_trace`] uses.
/// The caller supplies the trace value.
pub trait TracedValue {
    /// Writes `value` as a string, and consumes the trace value.
    fn write_string(self, value: &str);
}

/// A URL: `GURL` in C++. It is valid when the spec was canonicalized without
/// error. An invalid URL keeps the best spec that was produced.
#[derive(Clone, Debug, Default)]
pub struct GURL {
    spec: Vec<u8>,
    is_valid: bool,
    is_http_or_https: bool,
    parsed: Parsed,
    inner_url: Option<Box<GURL>>,
}

/// The `Replacements` of a [`GURL`]: `GURL::Replacements` in C++.
impl GURL {
    /// `GURL(std::string_view canonical_spec, const url::Parsed& parsed,
    /// bool is_valid)`: a URL from a spec that is already canonical.
    pub fn from_canonical<D: UrlFunctions>(
        deps: &D,
        canonical_spec: &[u8],
        parsed: &Parsed,
        is_valid: bool,
    ) -> GURL {
        let mut url = GURL {
            spec: canonical_spec.to_vec(),
            is_valid,
            is_http_or_https: false,
            parsed: parsed.clone(),
            inner_url: None,
        };
        url.initialize_from_canonical_spec(deps);
        url
    }

    /// `GURL(std::string_view url_string)`: canonicalizes `url`, trimming the
    /// path end.
    pub fn from_bytes<D: UrlFunctions>(deps: &D, url: &[u8]) -> GURL {
        GURL::init_canonical(deps, url, true)
    }

    /// `GURL(std::u16string_view url_string)`.
    pub fn from_utf16<D: UrlFunctions>(deps: &D, url: &[u16]) -> GURL {
        GURL::init_canonical(deps, url, true)
    }

    /// `GURL(const std::string&, RETAIN_TRAILING_PATH_WHITEPACE)`: canonicalizes
    /// `url` without trimming the path end.
    pub fn from_bytes_retain_trailing_path_whitespace<D: UrlFunctions>(
        deps: &D,
        url: &[u8],
    ) -> GURL {
        GURL::init_canonical(deps, url, false)
    }

    /// `InitCanonical`: canonicalizes `input`, and fills in the inner URL of a
    /// filesystem URL.
    fn init_canonical<D: UrlFunctions, T: CanonChar>(
        deps: &D,
        input: &[T],
        trim_path_end: bool,
    ) -> GURL {
        let mut spec = Vec::new();
        let mut parsed = Parsed::default();
        let is_valid;
        {
            let mut output = StdStringCanonOutput::new(&mut spec);
            is_valid = url_util_canonicalize(deps, input, trim_path_end, &mut output, &mut parsed);
            output.complete(); // Must be done before using the string.
        }
        let mut url = GURL {
            spec,
            is_valid,
            is_http_or_https: false,
            parsed,
            inner_url: None,
        };
        if is_valid && url.scheme_is_file_system() {
            url.inner_url = url.make_inner_url(deps);
        }
        url.is_http_or_https = url.scheme_is_http_or_https_internal();
        url
    }

    /// `InitializeFromCanonicalSpec`: sets the inner URL and the HTTP flag.
    fn initialize_from_canonical_spec<D: UrlFunctions>(&mut self, deps: &D) {
        if self.is_valid && self.scheme_is_file_system() {
            self.inner_url = self.make_inner_url(deps);
        }
        self.is_http_or_https = self.scheme_is_http_or_https_internal();
    }

    /// The inner URL of a filesystem URL, from the parsed inner components.
    /// The C++ code dereferences the inner parse, which must exist here.
    fn make_inner_url<D: UrlFunctions>(&self, deps: &D) -> Option<Box<GURL>> {
        let inner = self.parsed.inner_parsed()?.clone();
        let view = self.parsed_spec_view(deps);
        Some(Box::new(GURL::from_canonical(deps, view, &inner, true)))
    }

    /// `spec()`: the canonical spec. For an invalid URL that is not empty, the
    /// C++ code logs and returns an empty string, and so does this.
    pub fn spec(&self) -> &[u8] {
        if self.is_valid || self.spec.is_empty() {
            &self.spec
        } else {
            &[]
        }
    }

    /// `possibly_invalid_spec()`: the spec, even when the URL is not valid.
    pub fn possibly_invalid_spec(&self) -> &[u8] {
        &self.spec
    }

    /// `parsed_for_possibly_invalid_spec()`.
    pub fn parsed_for_possibly_invalid_spec(&self) -> &Parsed {
        &self.parsed
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        self.is_valid
    }

    /// `is_empty()`: whether the spec is empty.
    pub fn is_empty(&self) -> bool {
        self.spec.is_empty()
    }

    /// `inner_url()`: the URL inside a filesystem URL.
    pub fn inner_url(&self) -> Option<&GURL> {
        self.inner_url.as_deref()
    }

    /// `Resolve(std::string_view relative)`: resolves `relative` against this
    /// URL. Returns an invalid URL when this one is invalid or the resolution fails.
    pub fn resolve<D: UrlFunctions, T: CanonChar>(&self, deps: &D, relative: &[T]) -> GURL {
        if !self.is_valid {
            return GURL::default();
        }
        let mut result = GURL::default();
        let mut output = StdStringCanonOutput::new(&mut result.spec);
        let ok = crate::url_util::resolve_relative(
            deps,
            &self.spec,
            &self.parsed,
            relative,
            None,
            &mut output,
            &mut result.parsed,
        );
        if !ok {
            return GURL::default();
        }
        output.complete();
        result.is_valid = true;
        if result.scheme_is_file_system() {
            result.inner_url = result.make_inner_url(deps);
        }
        result.is_http_or_https = result.scheme_is_http_or_https_internal();
        result
    }

    /// `ReplaceComponents`: replaces parts of this URL with `replacements`.
    pub fn replace_components<D: UrlFunctions, T: crate::url_util::ReplaceUnit>(
        &self,
        deps: &D,
        replacements: &Replacements<'_, T>,
    ) -> GURL {
        let mut result = GURL::default();
        if !self.is_valid {
            return GURL::default();
        }
        let mut output = StdStringCanonOutput::new(&mut result.spec);
        result.is_valid = crate::url_util::replace_components(
            deps,
            &self.spec,
            &self.parsed,
            replacements,
            None,
            &mut output,
            &mut result.parsed,
        );
        output.complete();
        result.process_file_system_url_after_replace_components(deps);
        result.is_http_or_https = result.scheme_is_http_or_https_internal();
        result
    }

    /// `ProcessFileSystemURLAfterReplaceComponents`.
    fn process_file_system_url_after_replace_components<D: UrlFunctions>(&mut self, deps: &D) {
        if !self.is_valid {
            return;
        }
        if self.scheme_is_file_system() {
            self.inner_url = self.make_inner_url(deps);
        }
    }

    /// `DeprecatedGetOriginAsURL`: the origin of a standard URL, as a URL.
    pub fn deprecated_get_origin_as_url<D: UrlFunctions>(&self, deps: &D) -> GURL {
        if !self.is_valid || !self.is_standard() {
            return GURL::default();
        }
        if self.scheme_is_file_system() {
            if let Some(inner) = self.inner_url.as_deref() {
                return inner.deprecated_get_origin_as_url(deps);
            }
        }
        let mut replacements = Replacements::<u8>::default();
        replacements.clear_username();
        replacements.clear_password();
        replacements.clear_path();
        replacements.clear_query();
        replacements.clear_ref();
        self.replace_components(deps, &replacements)
    }

    /// `GetAsReferrer`: this URL without its fragment and credentials, when its
    /// scheme can be a referrer.
    pub fn get_as_referrer<D: UrlFunctions>(&self, deps: &D) -> GURL {
        if !self.is_valid() || !is_referrer_scheme(self.parsed.scheme.maybe_as_view_on(&self.spec))
        {
            return GURL::default();
        }
        if !self.has_ref() && !self.has_username() && !self.has_password() {
            return self.clone();
        }
        let mut replacements = Replacements::<u8>::default();
        replacements.clear_ref();
        replacements.clear_username();
        replacements.clear_password();
        self.replace_components(deps, &replacements)
    }

    /// `GetWithEmptyPath`: this URL with the path set to `/`.
    pub fn get_with_empty_path(&self) -> GURL {
        if !self.is_valid || !self.is_standard() {
            return GURL::default();
        }
        let mut other = self.clone();
        if other.parsed.path.len == 0 {
            return other;
        }
        other.parsed.query.reset();
        other.parsed.r#ref.reset();
        let begin = usize::try_from(other.parsed.path.begin).unwrap_or(0);
        if let Some(slot) = other.spec.get_mut(begin) {
            *slot = b'/';
        }
        other.parsed.path.len = 1;
        other.spec.truncate(begin + 1);
        other
    }

    /// `GetWithoutFilename`: this URL resolved against `.`.
    pub fn get_without_filename<D: UrlFunctions>(&self, deps: &D) -> GURL {
        self.resolve(deps, b".")
    }

    /// `GetWithoutRef`: this URL without its fragment.
    pub fn get_without_ref<D: UrlFunctions>(&self, deps: &D) -> GURL {
        if !self.has_ref() {
            return self.clone();
        }
        let mut replacements = Replacements::<u8>::default();
        replacements.clear_ref();
        self.replace_components(deps, &replacements)
    }

    /// `IsStandard`: whether the scheme is a standard one.
    pub fn is_standard(&self) -> bool {
        is_standard(self.parsed.scheme.maybe_as_view_on(&self.spec))
    }

    /// `IsAboutBlank`.
    pub fn is_about_blank(&self) -> bool {
        self.is_about_url(b"blank")
    }

    /// `IsAboutSrcdoc`.
    pub fn is_about_srcdoc(&self) -> bool {
        self.is_about_url(b"srcdoc")
    }

    /// `IsAboutUrl`.
    fn is_about_url(&self, allowed_path: &[u8]) -> bool {
        let has_wrong_components =
            self.has_host() || self.has_username() || self.has_password() || self.has_port();
        self.scheme_is(b"about")
            && !has_wrong_components
            && Self::is_about_path(self.path(), allowed_path)
    }

    /// `IsAboutPath`: whether `actual_path` is `allowed_path`, or that with a
    /// trailing `/`.
    pub fn is_about_path(actual_path: &[u8], allowed_path: &[u8]) -> bool {
        actual_path == allowed_path
            || (actual_path.len() == allowed_path.len() + 1
                && actual_path.last() == Some(&b'/')
                && actual_path.starts_with(allowed_path))
    }

    /// `SchemeIs`: whether the scheme is `lower_ascii_scheme`. The argument must be
    /// lower case ASCII.
    pub fn scheme_is(&self, lower_ascii_scheme: &[u8]) -> bool {
        self.scheme() == lower_ascii_scheme
    }

    /// `SchemeIsFile`.
    pub fn scheme_is_file(&self) -> bool {
        self.scheme_is(b"file")
    }

    /// `SchemeIsFileSystem`.
    pub fn scheme_is_file_system(&self) -> bool {
        self.scheme_is(b"filesystem")
    }

    /// `SchemeIsBlob`.
    pub fn scheme_is_blob(&self) -> bool {
        self.scheme_is(b"blob")
    }

    /// `SchemeIsHTTPOrHTTPS`. The C++ code can cache this result, behind a
    /// feature; the result is the same either way.
    pub fn scheme_is_http_or_https(&self) -> bool {
        self.is_http_or_https
    }

    /// `SchemeIsHTTPOrHTTPSInternal`.
    fn scheme_is_http_or_https_internal(&self) -> bool {
        self.scheme_is(b"https") || self.scheme_is(b"http")
    }

    /// `SchemeIsWSOrWSS`.
    pub fn scheme_is_ws_or_wss(&self) -> bool {
        self.scheme_is(b"ws") || self.scheme_is(b"wss")
    }

    /// `SchemeIsCryptographic`: whether this URL's scheme is `https` or `wss`.
    pub fn scheme_is_cryptographic(&self) -> bool {
        self.has_scheme() && Self::scheme_is_cryptographic_str(self.scheme())
    }

    /// `SchemeIsCryptographic(lower_ascii_scheme)`.
    pub fn scheme_is_cryptographic_str(lower_ascii_scheme: &[u8]) -> bool {
        lower_ascii_scheme == b"https" || lower_ascii_scheme == b"wss"
    }

    /// `SchemeIsLocal`.
    pub fn scheme_is_local(&self) -> bool {
        self.scheme_is(b"about")
            || self.scheme_is(b"blob")
            || self.scheme_is(b"data")
            || self.scheme_is(b"filesystem")
    }

    /// `GetContent`: the content of a non-standard URL, as text.
    pub fn get_content<D: UrlFunctions>(&self, deps: &D) -> Vec<u8> {
        self.get_content_piece(deps).to_vec()
    }

    /// `GetContentPiece`.
    pub fn get_content_piece<D: UrlFunctions>(&self, deps: &D) -> &[u8] {
        if !self.is_valid {
            return &[];
        }
        let mut content_component = deps.parsed_get_content(&self.parsed);
        if !self.scheme_is(b"javascript") && self.parsed.r#ref.is_valid() {
            content_component.len = content_component
                .len
                .wrapping_sub(self.parsed.r#ref.len.wrapping_add(1));
        }
        self.component_string_view(&content_component)
    }

    /// `HostIsIPAddress`.
    pub fn host_is_ip_address<D: UrlFunctions>(&self, deps: &D) -> bool {
        self.is_valid && crate::url_util::host_is_ip_address(deps, self.host())
    }

    /// `has_scheme()`.
    pub fn has_scheme(&self) -> bool {
        self.parsed.scheme.is_valid()
    }

    /// `GetScheme()`.
    pub fn get_scheme(&self) -> Vec<u8> {
        self.component_string(&self.parsed.scheme)
    }

    /// `scheme()`.
    pub fn scheme(&self) -> &[u8] {
        self.component_string_view(&self.parsed.scheme)
    }

    /// `has_username()`.
    pub fn has_username(&self) -> bool {
        self.parsed.username.is_valid()
    }

    /// `GetUsername()`.
    pub fn get_username(&self) -> Vec<u8> {
        self.component_string(&self.parsed.username)
    }

    /// `username()`.
    pub fn username(&self) -> &[u8] {
        self.component_string_view(&self.parsed.username)
    }

    /// `has_password()`.
    pub fn has_password(&self) -> bool {
        self.parsed.password.is_valid()
    }

    /// `GetPassword()`.
    pub fn get_password(&self) -> Vec<u8> {
        self.component_string(&self.parsed.password)
    }

    /// `password()`.
    pub fn password(&self) -> &[u8] {
        self.component_string_view(&self.parsed.password)
    }

    /// `has_host()`.
    pub fn has_host(&self) -> bool {
        self.parsed.host.is_nonempty()
    }

    /// `GetHost()`.
    pub fn get_host(&self) -> Vec<u8> {
        self.component_string(&self.parsed.host)
    }

    /// `host()`.
    pub fn host(&self) -> &[u8] {
        self.component_string_view(&self.parsed.host)
    }

    /// `has_port()`.
    pub fn has_port(&self) -> bool {
        self.parsed.port.is_valid()
    }

    /// `GetPort()`.
    pub fn get_port(&self) -> Vec<u8> {
        self.component_string(&self.parsed.port)
    }

    /// `port()`.
    pub fn port(&self) -> &[u8] {
        self.component_string_view(&self.parsed.port)
    }

    /// `has_path()`.
    pub fn has_path(&self) -> bool {
        self.parsed.path.is_valid()
    }

    /// `GetPath()`.
    pub fn get_path(&self) -> Vec<u8> {
        self.component_string(&self.parsed.path)
    }

    /// `path()`.
    pub fn path(&self) -> &[u8] {
        self.component_string_view(&self.parsed.path)
    }

    /// `has_query()`.
    pub fn has_query(&self) -> bool {
        self.parsed.query.is_valid()
    }

    /// `GetQuery()`.
    pub fn get_query(&self) -> Vec<u8> {
        self.component_string(&self.parsed.query)
    }

    /// `query()`.
    pub fn query(&self) -> &[u8] {
        self.component_string_view(&self.parsed.query)
    }

    /// `has_ref()`.
    pub fn has_ref(&self) -> bool {
        self.parsed.r#ref.is_valid()
    }

    /// `GetRef()`.
    pub fn get_ref(&self) -> Vec<u8> {
        self.component_string(&self.parsed.r#ref)
    }

    /// `ref()`.
    pub fn r#ref(&self) -> &[u8] {
        self.component_string_view(&self.parsed.r#ref)
    }

    /// `IntPort()`: the port as a number, or `PORT_UNSPECIFIED`.
    pub fn int_port(&self) -> i32 {
        if self.parsed.port.is_nonempty() {
            return url_s1::parsed::parse_port(&self.spec, &self.parsed.port);
        }
        PORT_UNSPECIFIED
    }

    /// `EffectiveIntPort()`: the port, or the default port of a standard scheme.
    pub fn effective_int_port<D: UrlFunctions>(&self, deps: &D) -> i32 {
        let int_port = self.int_port();
        if int_port == PORT_UNSPECIFIED && self.is_standard() {
            return deps.default_port_for_scheme(self.scheme());
        }
        int_port
    }

    /// `ExtractFileName()`: the file name at the end of the path.
    pub fn extract_file_name<D: UrlFunctions>(&self, deps: &D) -> Vec<u8> {
        let mut file_component = Component::default();
        deps.extract_file_name(&self.spec, &self.parsed.path, &mut file_component);
        self.component_string(&file_component)
    }

    /// `PathForRequestPiece()`: the path, with the query and not the fragment.
    pub fn path_for_request_piece(&self) -> &[u8] {
        let path = self.parsed.path;
        if self.parsed.r#ref.is_valid() {
            let len = self
                .parsed
                .r#ref
                .begin
                .wrapping_sub(path.begin)
                .wrapping_sub(1);
            return self.spec_slice(path.begin, len);
        }
        let mut path_len = path.len;
        if self.parsed.query.is_valid() {
            path_len = self.parsed.query.end().wrapping_sub(path.begin);
        }
        self.spec_slice(path.begin, path_len)
    }

    /// `PathForRequest()`.
    pub fn path_for_request(&self) -> Vec<u8> {
        self.path_for_request_piece().to_vec()
    }

    /// `HostNoBracketsPiece()`: the host without the brackets of an IPv6 address.
    pub fn host_no_brackets_piece(&self) -> &[u8] {
        let mut h = self.parsed.host;
        if h.len >= 2 {
            let begin = usize::try_from(h.begin).unwrap_or(usize::MAX);
            let last = usize::try_from(h.end() - 1).unwrap_or(usize::MAX);
            if self.spec.get(begin) == Some(&b'[') && self.spec.get(last) == Some(&b']') {
                h.begin += 1;
                h.len -= 2;
            }
        }
        self.component_string_view(&h)
    }

    /// `HostNoBrackets()`.
    pub fn host_no_brackets(&self) -> Vec<u8> {
        self.host_no_brackets_piece().to_vec()
    }

    /// `DomainIs`: whether the host is `canonical_domain` or a subdomain of it.
    /// For a filesystem URL, the inner URL is checked.
    pub fn domain_is(&self, canonical_domain: &[u8]) -> bool {
        if !self.is_valid {
            return false;
        }
        if let Some(inner) = self.inner_url.as_deref() {
            if self.scheme_is_file_system() {
                return inner.domain_is(canonical_domain);
            }
        }
        domain_is(self.host(), canonical_domain)
    }

    /// `EqualsIgnoringRef`: whether the two URLs are the same, without the fragment.
    pub fn equals_ignoring_ref<D: UrlFunctions>(&self, deps: &D, other: &GURL) -> bool {
        let ref_position = deps.parsed_count_characters_before_ref(&self.parsed);
        let ref_position_other = deps.parsed_count_characters_before_ref(&other.parsed);
        let mine = self.spec.get(..usize::try_from(ref_position).unwrap_or(0));
        let theirs = other
            .spec
            .get(..usize::try_from(ref_position_other).unwrap_or(0));
        mine == theirs
    }

    /// `Swap`.
    pub fn swap(&mut self, other: &mut GURL) {
        std::mem::swap(self, other);
    }

    /// `EmptyGURL()`: a shared empty URL.
    pub fn empty_gurl() -> &'static GURL {
        static EMPTY: OnceLock<GURL> = OnceLock::new();
        EMPTY.get_or_init(GURL::default)
    }

    /// `EstimateMemoryUsage()`: the bytes held by the spec and the inner URL.
    pub fn estimate_memory_usage(&self) -> usize {
        self.spec.capacity()
            + self
                .inner_url
                .as_deref()
                .map_or(0, GURL::estimate_memory_usage)
            + if self.parsed.inner_parsed().is_some() {
                std::mem::size_of::<Parsed>()
            } else {
                0
            }
    }

    /// `WriteIntoTrace`: writes the possibly invalid spec into a trace value.
    pub fn write_into_trace(&self, context: impl TracedValue) {
        context.write_string(&String::from_utf8_lossy(&self.spec));
    }

    /// `ParsedSpecView`: the spec, up to the length that the parse covers.
    fn parsed_spec_view<D: UrlFunctions>(&self, deps: &D) -> &[u8] {
        let len = usize::try_from(deps.parsed_length(&self.parsed)).unwrap_or(0);
        self.spec.get(..len).unwrap_or(&self.spec)
    }

    /// `ComponentString`: the text of a component, as an owned string.
    fn component_string(&self, comp: &Component) -> Vec<u8> {
        self.component_string_view(comp).to_vec()
    }

    /// `ComponentStringView`: the text of a component. An empty component gives
    /// an empty string.
    fn component_string_view(&self, comp: &Component) -> &[u8] {
        if comp.is_empty() {
            return &[];
        }
        comp.as_view_on(&self.spec).unwrap_or(&[])
    }

    /// A slice of the spec from `begin` for `len` bytes, empty when out of range.
    fn spec_slice(&self, begin: i32, len: i32) -> &[u8] {
        let begin = usize::try_from(begin).unwrap_or(usize::MAX);
        let len = usize::try_from(len).unwrap_or(0);
        begin
            .checked_add(len)
            .and_then(|end| self.spec.get(begin..end))
            .unwrap_or(&[])
    }
}

/// `url::Canonicalize` for `init_canonical`, with the same arguments.
fn url_util_canonicalize<D: UrlFunctions, T: CanonChar>(
    deps: &D,
    input: &[T],
    trim_path_end: bool,
    output: &mut CanonOutput,
    parsed: &mut Parsed,
) -> bool {
    crate::url_util::canonicalize(deps, input, trim_path_end, None, output, parsed)
}

impl PartialEq for GURL {
    /// `operator==(const GURL&, const GURL&)`: compares the spec, even when the
    /// URL is not valid.
    fn eq(&self, other: &GURL) -> bool {
        self.spec == other.spec
    }
}

impl Eq for GURL {}

impl PartialEq<[u8]> for GURL {
    /// `operator==(const GURL& x, std::string_view spec)`.
    fn eq(&self, spec: &[u8]) -> bool {
        self.spec == spec
    }
}

impl PartialOrd for GURL {
    fn partial_cmp(&self, other: &GURL) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for GURL {
    /// `operator<=>`: compares the specs.
    fn cmp(&self, other: &GURL) -> Ordering {
        self.spec.cmp(&other.spec)
    }
}

impl Hash for GURL {
    /// `AbslHashValue`: hashes the spec.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.spec.hash(state);
    }
}

impl fmt::Display for GURL {
    /// `operator<<`: writes the possibly invalid spec.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", String::from_utf8_lossy(&self.spec))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_url_is_invalid_and_empty() {
        let url = GURL::default();
        assert!(!url.is_valid());
        assert!(url.is_empty());
        assert_eq!(url.spec(), b"");
        assert!(!url.has_scheme());
        assert_eq!(url.int_port(), PORT_UNSPECIFIED);
    }

    #[test]
    fn about_paths_allow_one_trailing_slash() {
        assert!(GURL::is_about_path(b"blank", b"blank"));
        assert!(GURL::is_about_path(b"blank/", b"blank"));
        assert!(!GURL::is_about_path(b"blank//", b"blank"));
        assert!(!GURL::is_about_path(b"blankx", b"blank"));
    }

    #[test]
    fn cryptographic_schemes_are_https_and_wss() {
        assert!(GURL::scheme_is_cryptographic_str(b"https"));
        assert!(GURL::scheme_is_cryptographic_str(b"wss"));
        assert!(!GURL::scheme_is_cryptographic_str(b"http"));
    }

    #[test]
    fn comparison_uses_the_spec() {
        let a = GURL::default();
        let b = GURL::default();
        assert_eq!(a, b);
        assert!(a.possibly_invalid_spec().is_empty());
        assert_eq!(a.cmp(&b), Ordering::Equal);
        assert_eq!(a.to_string(), "");
    }

    #[test]
    fn empty_url_is_shared() {
        assert!(GURL::empty_gurl().is_empty());
        assert!(!GURL::empty_gurl().is_valid());
    }
}
