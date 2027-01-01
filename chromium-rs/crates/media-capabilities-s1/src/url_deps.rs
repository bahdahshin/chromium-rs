// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The URL functions that the ported files call, and the Gaia environment that
//! `GaiaUrls` reads. Every call goes to the parser of `url-parse-s1`.

use google_apis_gaia_s1::gaia_urls::GaiaUrlEnvironment;
use net_base_s1::url_util::append_or_replace_query_parameter;
use url_4::component::Component;
use url_4::scheme_registry::SchemeType;
use url_parse_s1::Url;
use url_s1::canon_internal::CanonChar;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::Parsed;
use url_s1::url_canon::{CanonHostInfo, CanonMode, CanonOutput, CharsetConverter, Replacements};
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// The URL functions of this crate. The unit struct is also the Gaia
/// environment: it has no command line switches and no Gaia config file.
#[derive(Debug, Default, Clone, Copy)]
pub struct UrlDeps;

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
        UrlFunctions::canonicalize_ip_address(&Url::default(), host_view, output, host_info)
    }

    fn parsed_length(&self, parsed: &Parsed) -> i32 {
        UrlFunctions::parsed_length(&Url::default(), parsed)
    }

    fn parsed_count_characters_before_ref(&self, parsed: &Parsed) -> i32 {
        UrlFunctions::parsed_count_characters_before_ref(&Url::default(), parsed)
    }

    fn parsed_get_content(&self, parsed: &Parsed) -> Component {
        UrlFunctions::parsed_get_content(&Url::default(), parsed)
    }

    fn default_port_for_scheme<T: CanonChar>(&self, scheme: &[T]) -> i32 {
        UrlFunctions::default_port_for_scheme(&Url::default(), scheme)
    }

    fn extract_file_name<T: CanonChar>(
        &self,
        spec: &[T],
        path: &Component,
        file_component: &mut Component,
    ) {
        UrlFunctions::extract_file_name(&Url::default(), spec, path, file_component)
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
        UrlFunctions::replace_standard_url(
            &Url::default(),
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

impl GaiaUrlEnvironment for UrlDeps {
    fn switch_value(&self, _name: &str) -> Option<String> {
        None
    }

    fn config_url(&self, _key: &str) -> Option<GURL> {
        None
    }

    fn append_query_parameter(&self, url: &GURL, name: &str, value: &str) -> GURL {
        append_or_replace_query_parameter(self, url, name, Some(value))
    }

    fn sync_keys_url_uses_account_index(&self) -> bool {
        false
    }

    fn is_chromeos(&self) -> bool {
        false
    }

    // The official OAuth2 client keys are in `default_api_keys.h`, which is not
    // ported, so the client ID and secret are empty.
    fn oauth2_chrome_client_id(&self) -> &str {
        ""
    }

    fn oauth2_chrome_client_secret(&self) -> &str {
        ""
    }
}
