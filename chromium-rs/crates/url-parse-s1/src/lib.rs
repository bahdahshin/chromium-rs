// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `url/third_party/mozilla/url_parse.h` and `url_parse.cc`, joined to
//! the canonicalizers in the other `url` crates.
//!
//! Those crates take the parser as a parameter. [`Url`] is that parser, so a URL
//! is made with `GURL::from_bytes(&Url::default(), b"https://example.com/")`, or
//! shorter with [`gurl`]. Host names outside ASCII also need
//! [`Url::with_idna`], since ICU is not ported.
//!
//! ## Tests ported
//! - `url/url_parse_unittest.cc` in `tests/url_parse_unittest.rs`, except the
//!   Windows-only cases in its `#ifdef WIN32` branch.
//! - `url/url_util_unittest.cc` in `tests/url_util_unittest.rs`, except
//!   `TestCanonicalizeWindowsPathWithLeadingNUL`, which is Windows-only.
//! - `url/scheme_host_port_unittest.cc` in
//!   `tests/scheme_host_port_unittest.rs`, except its `FUZZ_TEST_F` cases,
//!   which need the fuzzing domains of `url/fuzz_test_utils.h`.
//!
//! ## Tests not ported
//! - `url/gurl_unittest.cc`, `url/url_canon_unittest.cc` and
//!   `url/origin_unittest.cc`. These are not in `tests/` yet.
//!
//! ## Differences from the C++
//! - `operator<<` for `Component` and `Parsed` is `Debug`, in another format.
//! - An index outside the text reads as no character. C++ stops the program.
//! - The scheme_host_port tests use a stand-in for ICU that maps only the name
//!   "☃.net" to "xn--n3h.net". Other non-ASCII host names are invalid there.

pub mod url_parse;

use third_party_api::icu::Idna;
use ui_gfx_s5::url_canon_path;
use ui_gfx_s5::url_canon_relative::{self, RelativeDeps};
use ui_gfx_s5::url_parse_file::{self, ParseDeps};
use url_4::component::Component;
use url_s1::canon_internal::{CanonChar, ReplacementUnits, Units};
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::Parsed;
use url_s1::url_canon::{
    CanonHostInfo, CanonMode, CanonOutput, CharsetConverter, Replacements, SchemeType,
};
pub use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::{url_canon_host, url_canon_ip, url_canon_stdurl};

use url_parse::ComponentType;

/// Parses and canonicalizes URLs with the ported code. The default has no IDNA
/// support: a host that is not ASCII is not valid.
#[derive(Clone, Copy, Default)]
pub struct Url<'a> {
    idna: Option<&'a dyn Idna>,
}

struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

impl<'a> Url<'a> {
    pub fn with_idna(idna: &'a dyn Idna) -> Self {
        Self { idna: Some(idna) }
    }

    fn idna(&self) -> &dyn Idna {
        self.idna.unwrap_or(&NoIdna)
    }
}

/// `GURL(spec)`, without IDNA support.
pub fn gurl(spec: &str) -> GURL {
    GURL::from_bytes(&Url::default(), spec.as_bytes())
}

/// `ParseFileUrl`.
pub fn parse_file_url<T: CanonChar>(url: &[T]) -> Parsed {
    url_parse_file::parse_file_url(&Url::default(), url)
}

/// Calls a function that needs to know the type of the text.
macro_rules! with_units {
    ($text:expr, $name:ident => $call:expr) => {
        match T::units($text) {
            Units::Utf8($name) => $call,
            Units::Utf16($name) => $call,
        }
    };
}

impl ParseDeps for Url<'_> {
    fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool {
        url_parse::extract_scheme(spec, scheme)
    }
    fn parse_path_internal<T: CanonChar>(
        &self,
        spec: &[T],
        path: Component,
        out_path: &mut Component,
        out_query: &mut Component,
        out_ref: &mut Component,
    ) {
        [*out_path, *out_query, *out_ref] = url_parse::parse_path_internal(spec, &path);
    }
}

impl RelativeDeps for Url<'_> {
    fn parse_after_special_scheme<T: CanonChar>(&self, spec: &[T], begin: usize, out: &mut Parsed) {
        url_parse::parse_after_special_scheme(spec, begin, out);
    }
    fn parse_after_non_special_scheme<T: CanonChar>(
        &self,
        spec: &[T],
        begin: usize,
        out: &mut Parsed,
    ) {
        url_parse::parse_after_non_special_scheme(spec, begin, out);
    }
    fn parsed_count_characters_before_path(&self, parsed: &Parsed) -> i32 {
        url_parse::count_characters_before(parsed, ComponentType::Path, false)
    }
    fn parsed_length(&self, parsed: &Parsed) -> i32 {
        url_parse::length(parsed)
    }
}

impl OtherCanonicalizers for Url<'_> {
    fn canonicalize_path<T: CanonChar>(
        &self,
        path: Option<&[T]>,
        canon_mode: CanonMode,
        output: &mut CanonOutput,
        out_path: &mut Component,
    ) -> bool {
        url_canon_path::canonicalize_path(path, canon_mode, output, out_path)
    }
    fn canonicalize_file_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool {
        with_units!(spec, spec => {
            url_canon_host::canonicalize_file_host(self.idna(), spec, host, output, out_host)
        })
    }
    fn canonicalize_non_special_host<T: CanonChar>(
        &self,
        spec: &[T],
        host: &Component,
        output: &mut CanonOutput,
        out_host: &mut Component,
    ) -> bool {
        with_units!(spec, spec => {
            url_canon_host::canonicalize_non_special_host(self.idna(), spec, host, output, out_host)
        })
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
        with_units!(spec, spec => url_canon_stdurl::canonicalize_standard_url(
            self.idna(),
            self,
            spec,
            parsed,
            scheme_type,
            query_converter,
            output,
            new_parsed,
        ))
    }
}

impl UrlFunctions for Url<'_> {
    fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool {
        url_parse::extract_scheme(spec, scheme)
    }
    fn parse_file_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        parse_file_url(spec)
    }
    fn parse_file_system_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        url_parse::parse_file_system_url(spec)
    }
    fn parse_standard_url<T: CanonChar>(&self, spec: &[T]) -> Parsed {
        url_parse::parse_standard_url(spec)
    }
    fn parse_non_special_url_internal<T: CanonChar>(
        &self,
        spec: &[T],
        trim_path_end: bool,
    ) -> Parsed {
        url_parse::parse_non_special_url_internal(spec, trim_path_end)
    }
    fn parse_path_url<T: CanonChar>(&self, spec: &[T], trim_path_end: bool) -> Parsed {
        url_parse::parse_path_url(spec, trim_path_end)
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
        url_canon_relative::is_relative_url(
            self,
            base_spec,
            base_parsed,
            relative,
            is_base_hierarchical,
            is_relative,
            relative_component,
        )
    }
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
        with_units!(relative, relative => url_canon_relative::resolve_relative_url(
            self.idna(),
            self,
            base_spec,
            base_parsed,
            is_base_file,
            relative,
            &relative_component,
            charset_converter,
            output,
            output_parsed,
        ))
    }
    fn canonicalize_ip_address<T: CanonChar>(
        &self,
        host_view: &[T],
        output: &mut CanonOutput,
        host_info: &mut CanonHostInfo,
    ) {
        url_canon_ip::canonicalize_ip_address(host_view, output, host_info);
    }
    fn parsed_length(&self, parsed: &Parsed) -> i32 {
        url_parse::length(parsed)
    }
    fn parsed_count_characters_before_ref(&self, parsed: &Parsed) -> i32 {
        url_parse::count_characters_before(parsed, ComponentType::Ref, true)
    }
    fn parsed_get_content(&self, parsed: &Parsed) -> Component {
        url_parse::get_content(parsed)
    }
    fn default_port_for_scheme<T: CanonChar>(&self, scheme: &[T]) -> i32 {
        url_canon_stdurl::default_port_for_scheme(scheme)
    }
    fn extract_file_name<T: CanonChar>(
        &self,
        spec: &[T],
        path: &Component,
        file_component: &mut Component,
    ) {
        *file_component = url_parse::extract_file_name(spec, path);
    }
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
        macro_rules! replace {
            ($replacements:expr) => {
                url_canon_stdurl::replace_standard_url(
                    self.idna(),
                    self,
                    base,
                    base_parsed,
                    $replacements,
                    scheme_type,
                    charset_converter,
                    output,
                    new_parsed,
                )
            };
        }
        match T::replacement_units(replacements) {
            ReplacementUnits::Utf8(replacements) => replace!(replacements),
            ReplacementUnits::Utf16(replacements) => replace!(replacements),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn canonical_urls() {
        for (input, expected) in [
            ("http://www.google.com", "http://www.google.com/"),
            (
                "  HTTPS://User:Pw@EXAMPLE.com:443/a/../b?q#r ",
                "https://User:Pw@example.com/b?q#r",
            ),
            ("http:\\\\a.com\\b\\c", "http://a.com/b/c"),
            ("http://0x7f.1/", "http://127.0.0.1/"),
            ("http://[::0:1]:8080/", "http://[::1]:8080/"),
            ("file:///a/../x", "file:///x"),
            (
                "filesystem:http://a.com:80/temporary/x?q",
                "filesystem:http://a.com/temporary/x?q",
            ),
            ("about:blank", "about:blank"),
            ("javascript:alert(1)", "javascript:alert(1)"),
            ("mailto:a@b.c?subject=x", "mailto:a@b.c?subject=x"),
            ("git://Host/../p", "git://Host/p"),
        ] {
            let url = gurl(input);
            assert!(url.is_valid(), "{input}");
            assert_eq!(expected, text(url.spec()));
        }
        for bad in [
            "",
            "http://",
            "http://a<b/",
            "http://a.com:99999/",
            "http://ä.com/",
            "x",
        ] {
            assert!(!gurl(bad).is_valid(), "{bad}");
        }
    }

    #[test]
    fn utf16_gives_the_same() {
        let units: Vec<u16> = "http://A.com/ü?ü#ü".encode_utf16().collect();
        let url = GURL::from_utf16(&Url::default(), &units);
        assert_eq!("http://a.com/%C3%BC?%C3%BC#%C3%BC", text(url.spec()));
    }

    #[test]
    fn relative_urls() {
        let base = gurl("http://a.com/b/c/d;p?q");
        for (relative, expected) in [
            ("g", "http://a.com/b/c/g"),
            ("../g", "http://a.com/b/g"),
            ("//h", "http://h/"),
            ("?y", "http://a.com/b/c/d;p?y"),
            ("#s", "http://a.com/b/c/d;p?q#s"),
            ("https://x.y/z", "https://x.y/z"),
            ("/", "http://a.com/"),
        ] {
            let url = base.resolve(&Url::default(), relative.as_bytes());
            assert_eq!(expected, text(url.spec()), "{relative}");
        }
    }

    #[test]
    fn parts() {
        let url = gurl("http://u:p@a.com:81/x/file.txt;v?k=1&j#r");
        let parts = [
            url.username(),
            url.password(),
            url.host(),
            url.path(),
            url.query(),
        ];
        assert_eq!(
            ["u", "p", "a.com", "/x/file.txt;v", "k=1&j"].map(str::to_owned),
            parts.map(text)
        );
        assert_eq!(81, url.int_port());
        assert_eq!("file.txt", text(&url.extract_file_name(&Url::default())));
        let spec = b"k=1&j";
        let mut query = Component::new(0, 5);
        let mut next = || url_parse::extract_query_key_value(spec, &mut query);
        assert_eq!(Some((Component::new(0, 1), Component::new(2, 1))), next());
        assert_eq!(Some((Component::new(4, 1), Component::new(5, 0))), next());
        assert_eq!(None, next());
    }
}
