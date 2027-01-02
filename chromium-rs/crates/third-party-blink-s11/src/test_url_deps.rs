// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The URL and trustworthiness functions that the tests of this crate use.
//!
//! [`TestDeps`] implements [`TrustworthyDeps`], which is [`UrlFunctions`] with
//! the public suffix list and the IDNA mapping. Every URL function is the
//! function of [`url_parse_s1::Url`], the real parser. The IDNA mapping is the
//! one of the other crates' tests: it gives no result, so the tests use only
//! ASCII hosts. The public suffix list is empty.

use net_base_s1::registry_controlled_domain::{RuleList, SuffixSet};
use net_base_s6::is_potentially_trustworthy::TrustworthyDeps;
use std::sync::OnceLock;
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_4::scheme_registry::SchemeType;
use url_parse_s1::Url;
use url_s1::canon_internal::CanonChar;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::Parsed;
use url_s1::url_canon::{CanonHostInfo, CanonMode, CanonOutput, CharsetConverter, Replacements};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// The IDNA mapping of the tests: it gives no result.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

static NO_IDNA: NoIdna = NoIdna;

/// The public suffix list of the tests: none.
pub fn no_suffixes() -> &'static RuleList {
    static RULES: OnceLock<RuleList> = OnceLock::new();
    RULES.get_or_init(|| RuleList::new(&[], &[]))
}

/// The dependencies of the tests: the parser of `url-parse-s1`, and no IDNA
/// mapping and no public suffixes.
#[derive(Debug, Default, Clone, Copy)]
pub struct TestDeps;

/// Parses `spec` with the real parser, as `GURL(spec)` does in the tests.
pub fn gurl(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

impl TrustworthyDeps for TestDeps {
    fn idna(&self) -> &dyn Idna {
        &NO_IDNA
    }

    fn suffix_set(&self) -> &dyn SuffixSet {
        no_suffixes()
    }
}

impl OtherCanonicalizers for TestDeps {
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

impl UrlFunctions for TestDeps {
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
        Url::default().is_relative_url(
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
        Url::default().resolve_relative_url(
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
