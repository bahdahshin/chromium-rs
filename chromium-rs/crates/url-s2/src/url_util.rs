// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `url/url_util.h` and `url/url_util.cc`: the scheme registry, the
//! canonicalization entry points, and the escaping helpers.
//!
//! The scheme registry is ported in the `url-4` crate, so the functions that
//! change or read it delegate there. The parser (`url/third_party/mozilla`) and
//! the relative URL resolver (`url/url_canon_relative.cc`) are not ported yet.
//! So the functions that call them take a [`UrlFunctions`] value, which the
//! caller supplies, and all the logic around those calls is here.

use url_4::component::Component;
use url_4::scheme_registry::SchemeRegistryError;
use url_4::scheme_registry::SchemeType;
use url_4::url_parse_internal::UrlUnit;
use url_4::url_util::is_uri_component_char;
pub use url_4::url_util::DecodeUrlMode;
use url_s1::canon_internal::CanonChar;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::Parsed;
use url_s1::url_canon::CanonHostInfo;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::CanonOutputT;
use url_s1::url_canon::CharsetConverter;
use url_s1::url_canon::Replacements;

use crate::url_canon_internal::append_escaped_char;
use crate::url_canon_internal::append_utf16_value;
use crate::url_canon_internal::decode_escaped;
use crate::url_canon_internal::is_component_char;
use crate::url_canon_internal::read_utf_char_lossy;
use crate::url_canon_internal::CanonOutputW;

/// The schemes that are opaque and not special. The C++ registry has no call
/// that adds to this list, so it is fixed.
pub const OPAQUE_NON_SPECIAL_SCHEMES: [&str; 5] = [
    "android",
    "drivefs",
    "chromeos-steam",
    "steam",
    "materialized-view",
];

/// Functions of the parser and of the relative URL resolver, which are not
/// ported yet, and the canonicalizers that `url_util.cc` calls from other files
/// (`url_canon_ip.cc` and `url_canon_stdurl.cc`). The caller supplies them.
pub trait UrlFunctions: OtherCanonicalizers {
    /// `ExtractScheme` (`url/third_party/mozilla/url_parse.cc`). Sets `scheme`
    /// to the scheme component of `spec`, and returns whether there is one.
    fn extract_scheme<T: CanonChar>(&self, spec: &[T], scheme: &mut Component) -> bool;

    /// `ParseFileUrl`.
    fn parse_file_url<T: CanonChar>(&self, spec: &[T]) -> Parsed;

    /// `ParseFileSystemUrl`.
    fn parse_file_system_url<T: CanonChar>(&self, spec: &[T]) -> Parsed;

    /// `ParseStandardUrl`.
    fn parse_standard_url<T: CanonChar>(&self, spec: &[T]) -> Parsed;

    /// `ParseNonSpecialUrlInternal`.
    fn parse_non_special_url_internal<T: CanonChar>(
        &self,
        spec: &[T],
        trim_path_end: bool,
    ) -> Parsed;

    /// `ParsePathUrl`.
    fn parse_path_url<T: CanonChar>(&self, spec: &[T], trim_path_end: bool) -> Parsed;

    /// `IsRelativeUrl` (`url/url_canon_relative.cc`). Sets `is_relative`, and
    /// `relative_component` to the part of `relative` that is the relative URL.
    fn is_relative_url<T: CanonChar>(
        &self,
        base_spec: &[u8],
        base_parsed: &Parsed,
        relative: &[T],
        is_base_hierarchical: bool,
        is_relative: &mut bool,
        relative_component: &mut Component,
    ) -> bool;

    /// `ResolveRelativeUrl` (`url/url_canon_relative.cc`).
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
    ) -> bool;

    /// `CanonicalizeIPAddress` (`url/url_canon_ip.cc`).
    fn canonicalize_ip_address<T: CanonChar>(
        &self,
        host_view: &[T],
        output: &mut CanonOutput,
        host_info: &mut CanonHostInfo,
    );

    /// `Parsed::Length` (`url/third_party/mozilla/url_parse.cc`): the length of
    /// the canonical spec that `parsed` describes.
    fn parsed_length(&self, parsed: &Parsed) -> i32;

    /// `Parsed::CountCharactersBefore(REF, true)` (`url_parse.cc`).
    fn parsed_count_characters_before_ref(&self, parsed: &Parsed) -> i32;

    /// `Parsed::GetContent` (`url_parse.cc`): the component that holds the
    /// content of a non-standard URL.
    fn parsed_get_content(&self, parsed: &Parsed) -> Component;

    /// `DefaultPortForScheme` (`url/url_canon_stdurl.cc`): the default port of
    /// a standard scheme, or `PORT_UNSPECIFIED`.
    fn default_port_for_scheme<T: CanonChar>(&self, scheme: &[T]) -> i32;

    /// `ExtractFileName` (`url/url_parse_file.cc`). Sets `file_component` to
    /// the file name at the end of the path.
    fn extract_file_name<T: CanonChar>(
        &self,
        spec: &[T],
        path: &Component,
        file_component: &mut Component,
    );

    /// `ReplaceStandardUrl` (`url/url_canon_stdurl.cc`).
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
    ) -> bool;
}

/// How whitespace is handled before canonicalizing: `WhitespaceRemovalPolicy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WhitespaceRemovalPolicy {
    RemoveWhitespace,
    DoNotRemoveWhitespace,
}

// Scheme registry ------------------------------------------------------------

/// `ClearSchemesForTests`. The C++ version DCHECKs instead of returning an
/// error, so the error is returned here.
pub fn clear_schemes_for_tests() -> Result<(), SchemeRegistryError> {
    url_4::scheme_registry::clear_schemes_for_tests()
}

/// `ScopedSchemeRegistryForTests`: restores the registry when it is dropped.
pub use url_4::scheme_registry::ScopedSchemeRegistryForTests;

/// `EnableNonStandardSchemesForAndroidWebView`.
pub fn enable_non_standard_schemes_for_android_web_view() -> Result<(), SchemeRegistryError> {
    url_4::scheme_registry::enable_non_standard_schemes_for_android_web_view()
}

/// `AllowNonStandardSchemesForAndroidWebView`.
pub fn allow_non_standard_schemes_for_android_web_view() -> bool {
    url_4::scheme_registry::allow_non_standard_schemes_for_android_web_view()
}

/// The lists of schemes that take a name only, as `DoAddScheme` gets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SchemeList {
    Secure,
    Local,
    NoAccess,
    CorsEnabled,
    WebStorage,
    CspBypassing,
    EmptyDocument,
}

/// The lists of schemes that also have a layout type, as `DoAddSchemeWithType` gets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TypedSchemeList {
    Standard,
    Referrer,
}

/// `DoAddScheme`: adds `new_scheme` to one of the name-only lists. The registry
/// (in url-4) checks that the lists can still change, that the name is not empty
/// or upper case, and that it is not already there.
fn do_add_scheme(list: SchemeList, new_scheme: &str) -> Result<(), SchemeRegistryError> {
    use url_4::scheme_registry as registry;
    match list {
        SchemeList::Secure => registry::add_secure_scheme(new_scheme),
        SchemeList::Local => registry::add_local_scheme(new_scheme),
        SchemeList::NoAccess => registry::add_no_access_scheme(new_scheme),
        SchemeList::CorsEnabled => registry::add_cors_enabled_scheme(new_scheme),
        SchemeList::WebStorage => registry::add_web_storage_scheme(new_scheme),
        SchemeList::CspBypassing => registry::add_csp_bypassing_scheme(new_scheme),
        SchemeList::EmptyDocument => registry::add_empty_document_scheme(new_scheme),
    }
}

/// `DoAddSchemeWithType`: adds `new_scheme` with its layout type to the
/// standard or the referrer list. The checks are the same as `do_add_scheme`.
fn do_add_scheme_with_type(
    list: TypedSchemeList,
    new_scheme: &str,
    scheme_type: SchemeType,
) -> Result<(), SchemeRegistryError> {
    use url_4::scheme_registry as registry;
    match list {
        TypedSchemeList::Standard => registry::add_standard_scheme(new_scheme, scheme_type),
        TypedSchemeList::Referrer => registry::add_referrer_scheme(new_scheme, scheme_type),
    }
}

/// `DoAddSchemeWithHandler`: adds a scheme with the handler that is predefined for it.
fn do_add_scheme_with_handler(new_scheme: &str, handler: &str) -> Result<(), SchemeRegistryError> {
    url_4::scheme_registry::add_predefined_handler_scheme(new_scheme, handler)
}

/// `AddStandardScheme`.
pub fn add_standard_scheme(
    new_scheme: &str,
    scheme_type: SchemeType,
) -> Result<(), SchemeRegistryError> {
    do_add_scheme_with_type(TypedSchemeList::Standard, new_scheme, scheme_type)
}

/// `GetStandardSchemes`.
pub fn get_standard_schemes() -> Vec<String> {
    url_4::scheme_registry::get_standard_schemes()
}

/// `AddReferrerScheme`.
pub fn add_referrer_scheme(
    new_scheme: &str,
    scheme_type: SchemeType,
) -> Result<(), SchemeRegistryError> {
    do_add_scheme_with_type(TypedSchemeList::Referrer, new_scheme, scheme_type)
}

/// `AddSecureScheme`.
pub fn add_secure_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    do_add_scheme(SchemeList::Secure, new_scheme)
}

/// `GetSecureSchemes`.
pub fn get_secure_schemes() -> Vec<String> {
    url_4::scheme_registry::get_secure_schemes()
}

/// `AddLocalScheme`.
pub fn add_local_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    do_add_scheme(SchemeList::Local, new_scheme)
}

/// `GetLocalSchemes`.
pub fn get_local_schemes() -> Vec<String> {
    url_4::scheme_registry::get_local_schemes()
}

/// `AddNoAccessScheme`.
pub fn add_no_access_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    do_add_scheme(SchemeList::NoAccess, new_scheme)
}

/// `GetNoAccessSchemes`.
pub fn get_no_access_schemes() -> Vec<String> {
    url_4::scheme_registry::get_no_access_schemes()
}

/// `AddCorsEnabledScheme`.
pub fn add_cors_enabled_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    do_add_scheme(SchemeList::CorsEnabled, new_scheme)
}

/// `GetCorsEnabledSchemes`.
pub fn get_cors_enabled_schemes() -> Vec<String> {
    url_4::scheme_registry::get_cors_enabled_schemes()
}

/// `AddWebStorageScheme`.
pub fn add_web_storage_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    do_add_scheme(SchemeList::WebStorage, new_scheme)
}

/// `GetWebStorageSchemes`.
pub fn get_web_storage_schemes() -> Vec<String> {
    url_4::scheme_registry::get_web_storage_schemes()
}

/// `AddCSPBypassingScheme`.
pub fn add_csp_bypassing_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    do_add_scheme(SchemeList::CspBypassing, new_scheme)
}

/// `GetCSPBypassingSchemes`.
pub fn get_csp_bypassing_schemes() -> Vec<String> {
    url_4::scheme_registry::get_csp_bypassing_schemes()
}

/// `AddEmptyDocumentScheme`.
pub fn add_empty_document_scheme(new_scheme: &str) -> Result<(), SchemeRegistryError> {
    do_add_scheme(SchemeList::EmptyDocument, new_scheme)
}

/// `GetEmptyDocumentSchemes`.
pub fn get_empty_document_schemes() -> Vec<String> {
    url_4::scheme_registry::get_empty_document_schemes()
}

/// `AddPredefinedHandlerScheme`.
pub fn add_predefined_handler_scheme(
    new_scheme: &str,
    handler: &str,
) -> Result<(), SchemeRegistryError> {
    do_add_scheme_with_handler(new_scheme, handler)
}

/// `GetPredefinedHandlerSchemes`.
pub fn get_predefined_handler_schemes() -> Vec<(String, String)> {
    url_4::scheme_registry::get_predefined_handler_schemes()
}

/// `LockSchemeRegistries`.
pub fn lock_scheme_registries() {
    url_4::scheme_registry::lock_scheme_registries();
}

/// `DoCompareSchemeComponent`: whether the scheme `component` of `spec` equals
/// `compare_to`, ignoring ASCII case. An empty component matches an empty
/// `compare_to`.
fn do_compare_scheme_component<T: UrlUnit>(
    spec: &[T],
    component: &Component,
    compare_to: &str,
) -> bool {
    if component.is_empty() {
        // When the component is empty, match an empty scheme.
        return compare_to.is_empty();
    }
    match component.as_view_on(spec) {
        Some(view) => equals_ignore_ascii_case(view, compare_to.as_bytes()),
        None => false,
    }
}

/// `base::EqualsCaseInsensitiveASCII`. Units that are not ASCII never match.
fn equals_ignore_ascii_case<T: UrlUnit>(view: &[T], other: &[u8]) -> bool {
    view.len() == other.len()
        && view
            .iter()
            .zip(other)
            .all(|(unit, &b)| u8::try_from(unit.code()).is_ok_and(|c| c.eq_ignore_ascii_case(&b)))
}

/// `DoIsInSchemes` for the standard list. An empty or missing scheme is not
/// standard. The lookup is done on text: a unit that is not ASCII can never
/// match a scheme name, so replacing it does not change the answer.
fn do_is_standard<T: CanonChar>(input: Option<&[T]>, scheme_type: &mut SchemeType) -> bool {
    let Some(input) = input else {
        return false;
    };
    if input.is_empty() {
        return false;
    }
    match url_4::scheme_registry::get_standard_scheme_type(Some(&T::to_text_lossy(input))) {
        Some(found) => {
            *scheme_type = found;
            true
        }
        None => false,
    }
}

/// `DoIsOpaqueNonSpecial`.
fn do_is_opaque_non_special<T: UrlUnit>(spec: &[T], scheme: &Component) -> bool {
    if scheme.is_empty() {
        return false;
    }
    let Some(scheme_view) = scheme.as_view_on(spec) else {
        return false;
    };
    OPAQUE_NON_SPECIAL_SCHEMES
        .iter()
        .any(|s| equals_ignore_ascii_case(scheme_view, s.as_bytes()))
}

/// `IsStandard` for a scheme given as text.
pub fn is_standard<T: CanonChar>(scheme: Option<&[T]>) -> bool {
    let mut unused = SchemeType::WithHostPortAndUserInformation;
    do_is_standard(scheme, &mut unused)
}

/// `IsStandardScheme`.
pub fn is_standard_scheme<T: CanonChar>(scheme: &[T]) -> bool {
    is_standard(Some(scheme))
}

/// `GetStandardSchemeType`. Returns the type of the scheme when it is standard.
pub fn get_standard_scheme_type<T: CanonChar>(scheme: Option<&[T]>) -> Option<SchemeType> {
    let mut found = SchemeType::WithHostPortAndUserInformation;
    do_is_standard(scheme, &mut found).then_some(found)
}

/// `IsReferrerScheme`.
pub fn is_referrer_scheme<T: CanonChar>(scheme: Option<&[T]>) -> bool {
    let Some(scheme) = scheme else {
        return false;
    };
    if scheme.is_empty() {
        return false;
    }
    url_4::scheme_registry::is_referrer_scheme(Some(&T::to_text_lossy(scheme)))
}

/// `DoFindAndCompareScheme`: finds the scheme of `str`, after removing the URL
/// whitespace, and compares it with `compare`. Sets `found_scheme` to the scheme
/// component when there is one.
pub fn find_and_compare_scheme<D: UrlFunctions, T: CanonChar>(
    deps: &D,
    str: &[T],
    compare: &str,
    found_scheme: Option<&mut Component>,
) -> bool {
    let mut whitespace_buffer = CanonOutputT::<T>::new();
    let spec = url_s1::url_canon_etc::remove_url_whitespace(str, &mut whitespace_buffer, None);
    let mut our_scheme = Component::default();
    if !deps.extract_scheme(spec, &mut our_scheme) {
        if let Some(found) = found_scheme {
            *found = Component::default();
        }
        return false;
    }
    if let Some(found) = found_scheme {
        *found = our_scheme;
    }
    do_compare_scheme_component(spec, &our_scheme, compare)
}

/// `CompareSchemeComponent`.
pub fn compare_scheme_component<T: UrlUnit>(
    spec: &[T],
    component: &Component,
    compare_to: &str,
) -> bool {
    do_compare_scheme_component(spec, component, compare_to)
}

/// `DomainIs`: whether `canonical_host` is `canonical_domain` or a subdomain of
/// it. The domain must start at a dot boundary, unless it starts with a dot.
pub fn domain_is(canonical_host: &[u8], canonical_domain: &[u8]) -> bool {
    let (Some(&last_host), Some(&last_domain)) = (canonical_host.last(), canonical_domain.last())
    else {
        return false;
    };
    let mut host_len = canonical_host.len();
    if last_host == b'.' && last_domain != b'.' {
        host_len -= 1;
    }
    if host_len < canonical_domain.len() {
        return false;
    }
    let host_first_pos = host_len - canonical_domain.len();
    if canonical_host.get(host_first_pos..host_len) != Some(canonical_domain) {
        return false;
    }
    let starts_with_dot = canonical_domain.first() == Some(&b'.');
    if !starts_with_dot && host_len > canonical_domain.len() {
        // The byte before the domain must be a dot.
        let before = host_first_pos
            .checked_sub(1)
            .and_then(|i| canonical_host.get(i));
        if before != Some(&b'.') {
            return false;
        }
    }
    true
}

/// `HostIsIPAddress`.
pub fn host_is_ip_address<D: UrlFunctions>(deps: &D, host: &[u8]) -> bool {
    let mut ignored_output = CanonOutput::new_raw(128);
    let mut host_info = CanonHostInfo::default();
    deps.canonicalize_ip_address(host, &mut ignored_output, &mut host_info);
    host_info.is_ip_address()
}

// Canonicalization -----------------------------------------------------------

/// `DoCanonicalize`: canonicalizes `spec`, after trimming it and, when asked,
/// removing its whitespace.
#[allow(clippy::too_many_arguments)]
fn do_canonicalize<D: UrlFunctions, T: CanonChar>(
    deps: &D,
    spec: &[T],
    trim_path_end: bool,
    whitespace_policy: WhitespaceRemovalPolicy,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    output_parsed: &mut Parsed,
) -> bool {
    let (begin, end) = url_4::url_parse_internal::trim_url(spec, trim_path_end);
    let spec = spec.get(begin..end).unwrap_or(&[]);
    output.reserve_size_if_needed(spec.len());

    let mut whitespace_buffer = CanonOutputT::<T>::new();
    let spec = if whitespace_policy == WhitespaceRemovalPolicy::RemoveWhitespace {
        url_s1::url_canon_etc::remove_url_whitespace(
            spec,
            &mut whitespace_buffer,
            Some(&mut output_parsed.potentially_dangling_markup),
        )
    } else {
        spec
    };

    let mut scheme = Component::default();
    if !deps.extract_scheme(spec, &mut scheme) {
        return false;
    }
    let mut scheme_type = SchemeType::WithHostPortAndUserInformation;
    if do_compare_scheme_component(spec, &scheme, "file") {
        let parsed = deps.parse_file_url(spec);
        url_s1::url_canon_fileurl::canonicalize_file_url(
            deps,
            spec,
            &parsed,
            charset_converter,
            output,
            output_parsed,
        )
    } else if do_compare_scheme_component(spec, &scheme, "filesystem") {
        let parsed = deps.parse_file_system_url(spec);
        url_s1::url_canon_filesystemurl::canonicalize_file_system_url(
            deps,
            spec,
            &parsed,
            charset_converter,
            output,
            output_parsed,
        )
    } else if do_is_standard(scheme.as_view_on(spec), &mut scheme_type) {
        let parsed = deps.parse_standard_url(spec);
        deps.canonicalize_standard_url(
            spec,
            &parsed,
            scheme_type,
            charset_converter,
            output,
            output_parsed,
        )
    } else if !do_is_opaque_non_special(spec, &scheme) {
        let parsed = deps.parse_non_special_url_internal(spec, trim_path_end);
        url_s1::url_canon_non_special_url::canonicalize_non_special_url(
            deps,
            spec,
            &parsed,
            charset_converter,
            output,
            output_parsed,
        )
    } else {
        let parsed = deps.parse_path_url(spec, trim_path_end);
        url_s1::url_canon_pathurl::canonicalize_path_url(spec, &parsed, output, output_parsed)
    }
}

/// Lends the charset converter for one call, so that it can be used again
/// afterwards. The trait object lifetime is shortened through the coercion.
fn reborrow_converter<'a>(
    converter: &'a mut Option<&mut dyn CharsetConverter>,
) -> Option<&'a mut dyn CharsetConverter> {
    converter
        .as_mut()
        .map(|c| -> &'a mut dyn CharsetConverter { &mut **c })
}

/// `DoResolveRelative`: resolves `in_relative` against the base URL.
#[allow(clippy::too_many_arguments)]
fn do_resolve_relative<D: UrlFunctions, T: CanonChar>(
    deps: &D,
    base_spec: &[u8],
    base_parsed: &Parsed,
    in_relative: &[T],
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    output_parsed: &mut Parsed,
) -> bool {
    let mut charset_converter = charset_converter;
    let mut whitespace_buffer = CanonOutputT::<T>::new();
    let relative = url_s1::url_canon_etc::remove_url_whitespace(
        in_relative,
        &mut whitespace_buffer,
        Some(&mut output_parsed.potentially_dangling_markup),
    );

    let mut base_is_authority_based = false;
    let mut base_is_hierarchical = false;
    if base_parsed.scheme.is_nonempty() {
        // Skip past the colon.
        let after_scheme = usize::try_from(base_parsed.scheme.end().wrapping_add(1)).unwrap_or(0);
        let num_slashes = url_4::url_parse_internal::count_consecutive_slashes_or_backslashes(
            base_spec,
            after_scheme,
        );
        base_is_authority_based = num_slashes > 1;
        base_is_hierarchical = num_slashes > 0;
    }
    let is_hierarchical_base = base_parsed.scheme.is_nonempty() && !base_parsed.has_opaque_path;

    let mut is_relative = false;
    let mut relative_component = Component::default();
    if !deps.is_relative_url(
        base_spec,
        base_parsed,
        relative,
        base_is_hierarchical || is_hierarchical_base,
        &mut is_relative,
        &mut relative_component,
    ) {
        return false;
    }

    if is_relative && base_is_authority_based && !is_hierarchical_base {
        let base_parsed_authority = deps.parse_standard_url(base_spec);
        if base_parsed_authority.host.is_nonempty() {
            let mut temporary_output = CanonOutput::new_raw(1024);
            let did_resolve_succeed = deps.resolve_relative_url(
                base_spec,
                &base_parsed_authority,
                false,
                relative,
                relative_component,
                reborrow_converter(&mut charset_converter),
                &mut temporary_output,
                output_parsed,
            );
            do_canonicalize(
                deps,
                temporary_output.view(),
                true,
                WhitespaceRemovalPolicy::RemoveWhitespace,
                charset_converter,
                output,
                output_parsed,
            );
            return did_resolve_succeed;
        }
    } else if is_relative {
        let file_base_scheme = base_parsed.scheme.is_nonempty()
            && do_compare_scheme_component(base_spec, &base_parsed.scheme, "file");
        return deps.resolve_relative_url(
            base_spec,
            base_parsed,
            file_base_scheme,
            relative,
            relative_component,
            charset_converter,
            output,
            output_parsed,
        );
    }

    do_canonicalize(
        deps,
        relative,
        true,
        WhitespaceRemovalPolicy::DoNotRemoveWhitespace,
        charset_converter,
        output,
        output_parsed,
    )
}

/// `Canonicalize`: canonicalizes a URL, removing its whitespace.
pub fn canonicalize<D: UrlFunctions, T: CanonChar>(
    deps: &D,
    spec: &[T],
    trim_path_end: bool,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    output_parsed: &mut Parsed,
) -> bool {
    do_canonicalize(
        deps,
        spec,
        trim_path_end,
        WhitespaceRemovalPolicy::RemoveWhitespace,
        charset_converter,
        output,
        output_parsed,
    )
}

/// `ResolveRelative`: resolves `relative` against the base URL.
pub fn resolve_relative<D: UrlFunctions, T: CanonChar>(
    deps: &D,
    base_spec: &[u8],
    base_parsed: &Parsed,
    relative: &[T],
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    output_parsed: &mut Parsed,
) -> bool {
    do_resolve_relative(
        deps,
        base_spec,
        base_parsed,
        relative,
        charset_converter,
        output,
        output_parsed,
    )
}

/// The per-encoding parts of `DoReplaceComponents`. The C++ template picks the
/// narrow or the wide `Replace*Url` function by the type of the replacements.
pub trait ReplaceUnit: CanonChar {
    /// `ReplaceFileUrl`.
    fn replace_file<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, Self>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool;

    /// `ReplaceFileSystemUrl`.
    fn replace_file_system<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, Self>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool;

    /// `ReplaceNonSpecialUrl`.
    fn replace_non_special<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, Self>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool;

    /// `ReplacePathUrl`.
    fn replace_path(
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, Self>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool;
}

impl ReplaceUnit for u8 {
    fn replace_file<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u8>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_fileurl::replace_file_url(
            deps,
            base,
            base_parsed,
            replacements,
            charset_converter,
            output,
            new_parsed,
        )
    }

    fn replace_file_system<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u8>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_filesystemurl::replace_file_system_url(
            deps,
            base,
            base_parsed,
            replacements,
            charset_converter,
            output,
            new_parsed,
        )
    }

    fn replace_non_special<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u8>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_non_special_url::replace_non_special_url(
            deps,
            base,
            base_parsed,
            replacements,
            charset_converter,
            output,
            new_parsed,
        )
    }

    fn replace_path(
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u8>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_pathurl::replace_path_url(
            base,
            base_parsed,
            replacements,
            output,
            new_parsed,
        )
    }
}

impl ReplaceUnit for u16 {
    fn replace_file<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u16>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_fileurl::replace_file_url_utf16(
            deps,
            base,
            base_parsed,
            replacements,
            charset_converter,
            output,
            new_parsed,
        )
    }

    fn replace_file_system<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u16>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_filesystemurl::replace_file_system_url_utf16(
            deps,
            base,
            base_parsed,
            replacements,
            charset_converter,
            output,
            new_parsed,
        )
    }

    fn replace_non_special<D: OtherCanonicalizers>(
        deps: &D,
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u16>,
        charset_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_non_special_url::replace_non_special_url_utf16(
            deps,
            base,
            base_parsed,
            replacements,
            charset_converter,
            output,
            new_parsed,
        )
    }

    fn replace_path(
        base: &[u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'_, u16>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        url_s1::url_canon_pathurl::replace_path_url_utf16(
            base,
            base_parsed,
            replacements,
            output,
            new_parsed,
        )
    }
}

/// `DoReplaceComponents`: applies `replacements` to the URL `spec`, whose
/// components are `parsed`.
#[allow(clippy::too_many_arguments)]
fn do_replace_components<D: UrlFunctions, T: ReplaceUnit>(
    deps: &D,
    spec: &[u8],
    parsed: &Parsed,
    replacements: &Replacements<'_, T>,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_parsed: &mut Parsed,
) -> bool {
    let mut charset_converter = charset_converter;
    if replacements.is_scheme_overridden() {
        let mut scheme_replaced = CanonOutput::new_raw(128);
        let mut scheme_replaced_parsed = Component::default();
        url_s1::url_canon_etc::canonicalize_scheme(
            replacements.maybe_scheme(),
            &mut scheme_replaced,
            &mut scheme_replaced_parsed,
        );
        let spec_after_colon = if parsed.scheme.is_valid() {
            usize::try_from(parsed.scheme.end().wrapping_add(1)).unwrap_or(0)
        } else {
            1
        };
        if spec.len() > spec_after_colon {
            scheme_replaced.append(spec.get(spec_after_colon..).unwrap_or(&[]));
        }

        let mut recanonicalized = CanonOutput::new_raw(128);
        let mut recanonicalized_parsed = Parsed::default();
        do_canonicalize(
            deps,
            scheme_replaced.view(),
            true,
            WhitespaceRemovalPolicy::RemoveWhitespace,
            reborrow_converter(&mut charset_converter),
            &mut recanonicalized,
            &mut recanonicalized_parsed,
        );

        let mut replacements_no_scheme = replacements.clone();
        replacements_no_scheme.set_scheme_unchanged();
        if parsed.potentially_dangling_markup {
            out_parsed.potentially_dangling_markup = true;
        }
        return do_replace_components(
            deps,
            recanonicalized.view(),
            &recanonicalized_parsed,
            &replacements_no_scheme,
            charset_converter,
            output,
            out_parsed,
        );
    }

    output.reserve_size_if_needed(spec.len());
    if do_compare_scheme_component(spec, &parsed.scheme, "file") {
        return T::replace_file(
            deps,
            spec,
            parsed,
            replacements,
            charset_converter,
            output,
            out_parsed,
        );
    }
    if do_compare_scheme_component(spec, &parsed.scheme, "filesystem") {
        return T::replace_file_system(
            deps,
            spec,
            parsed,
            replacements,
            charset_converter,
            output,
            out_parsed,
        );
    }
    let mut scheme_type = SchemeType::WithHostPortAndUserInformation;
    if do_is_standard(parsed.scheme.as_view_on(spec), &mut scheme_type) {
        return deps.replace_standard_url(
            spec,
            parsed,
            replacements,
            scheme_type,
            charset_converter,
            output,
            out_parsed,
        );
    }
    if !do_is_opaque_non_special(spec, &parsed.scheme) {
        return T::replace_non_special(
            deps,
            spec,
            parsed,
            replacements,
            charset_converter,
            output,
            out_parsed,
        );
    }
    T::replace_path(spec, parsed, replacements, output, out_parsed)
}

/// `ReplaceComponents`: replaces parts of `spec` with the text of
/// `replacements`. The URL itself is narrow; the replacements may be UTF-8 or
/// UTF-16.
pub fn replace_components<D: UrlFunctions, T: ReplaceUnit>(
    deps: &D,
    spec: &[u8],
    parsed: &Parsed,
    replacements: &Replacements<'_, T>,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_parsed: &mut Parsed,
) -> bool {
    do_replace_components(
        deps,
        spec,
        parsed,
        replacements,
        charset_converter,
        output,
        out_parsed,
    )
}

// Escaping -------------------------------------------------------------------

/// `DecodeUrlEscapeSequences` into UTF-16. Escapes that do not decode are kept
/// as `%`. In [`DecodeUrlMode::Utf8`] invalid UTF-8 becomes U+FFFD. In
/// [`DecodeUrlMode::Utf8OrIsomorphic`] the whole input is kept, unescaped as
/// one byte per character, when any byte is not valid UTF-8.
pub fn decode_url_escape_sequences(input: &[u8], mode: DecodeUrlMode, output: &mut CanonOutputW) {
    if input.is_empty() {
        return;
    }
    let mut unescaped_chars = CanonOutput::new();
    let mut i = 0;
    while i < input.len() {
        let Some(&unit) = input.get(i) else {
            break;
        };
        if unit == b'%' {
            let mut ch = 0u8;
            if decode_escaped(input, &mut i, &mut ch) {
                unescaped_chars.push_back(ch);
            } else {
                unescaped_chars.push_back(b'%');
            }
        } else {
            unescaped_chars.push_back(unit);
        }
        i += 1;
    }

    let output_initial_length = output.length();
    let unescaped_length = unescaped_chars.length();
    let mut i = 0;
    while i < unescaped_length {
        let uch = unescaped_chars.at(i).unwrap_or(0);
        if uch < 0x80 {
            output.push_back(u16::from(uch));
        } else {
            let mut next_character = i;
            let mut code_point = 0;
            let ok =
                read_utf_char_lossy(unescaped_chars.view(), &mut next_character, &mut code_point);
            if ok || mode == DecodeUrlMode::Utf8 {
                append_utf16_value(code_point, output);
                i = next_character;
            } else {
                output.set_length(output_initial_length);
                for j in 0..unescaped_chars.length() {
                    output.push_back(u16::from(unescaped_chars.at(j).unwrap_or(0)));
                }
                break;
            }
        }
        i += 1;
    }
}

/// `DecodeUrlEscapeSequences` into a UTF-8 string. Bytes that are not valid
/// UTF-8 become U+FFFD, as `base::UTF16ToUTF8` does.
pub fn decode_url_escape_sequences_to_string(input: &[u8], mode: DecodeUrlMode) -> String {
    let mut output = CanonOutputW::new();
    decode_url_escape_sequences(input, mode, &mut output);
    String::from_utf16_lossy(output.view())
}

/// `UrlEscapeDecoder`: decodes the escapes of `input` into UTF-16 when it is
/// built. The C++ template keeps a fixed buffer of `fixed_capacity` units; the
/// buffer here grows as needed, which does not change the text.
#[derive(Debug)]
pub struct UrlEscapeDecoder {
    output: CanonOutputW,
}

impl UrlEscapeDecoder {
    /// Decodes `input` with `mode`.
    pub fn new(input: &[u8], mode: DecodeUrlMode) -> Self {
        let mut output = CanonOutputW::new();
        decode_url_escape_sequences(input, mode, &mut output);
        Self { output }
    }

    /// The decoded text.
    pub fn view(&self) -> &[u16] {
        self.output.view()
    }
}

/// `UriComponentEncoder`: encodes `input` as a URI component when it is built.
/// Like [`UrlEscapeDecoder`], the buffer grows as needed.
#[derive(Debug)]
pub struct UriComponentEncoder {
    output: CanonOutput,
}

impl UriComponentEncoder {
    /// Encodes `input`.
    pub fn new(input: &[u8]) -> Self {
        let mut output = CanonOutput::new();
        encode_uri_component(input, &mut output);
        Self { output }
    }

    /// The encoded text.
    pub fn view(&self) -> &[u8] {
        self.output.view()
    }
}

/// `EncodeUriComponent`: appends `input` with every character that is not a
/// URI component character escaped.
pub fn encode_uri_component(input: &[u8], output: &mut CanonOutput) {
    if output.capacity() - output.length() < input.len() * 3 {
        let mut required_size = 0;
        for &c in input {
            required_size += if is_component_char(c) { 1 } else { 3 };
        }
        output.reserve_size_if_needed(output.length() + required_size);
    }
    for &c in input {
        if is_component_char(c) {
            output.push_back(c);
        } else {
            append_escaped_char(c, output);
        }
    }
}

/// `EncodeUriComponent` returning a new string.
pub fn encode_uri_component_to_string(input: &[u8]) -> Vec<u8> {
    let mut output = CanonOutput::new();
    encode_uri_component(input, &mut output);
    output.view().to_vec()
}

/// `IsUriComponentChar`.
pub fn is_uri_component_char_byte(c: u8) -> bool {
    is_uri_component_char(c)
}

/// `HasInvalidUrlEscapeSequences`: whether some `%` in `input` does not start a
/// valid two-digit hex escape.
pub fn has_invalid_url_escape_sequences(input: &[u8]) -> bool {
    let mut i = 0;
    while i < input.len() {
        if input.get(i) == Some(&b'%') {
            let mut ch = 0u8;
            if !decode_escaped(input, &mut i, &mut ch) {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// `IsAndroidWebViewHackEnabledScheme`.
pub fn is_android_web_view_hack_enabled_scheme<T: CanonChar>(scheme: &[T]) -> bool {
    allow_non_standard_schemes_for_android_web_view() && !is_standard_scheme(scheme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_is_matches_subdomains_on_dot_boundaries() {
        assert!(domain_is(b"www.google.com", b"google.com"));
        assert!(domain_is(b"google.com", b"google.com"));
        assert!(domain_is(b"google.com.", b"google.com"));
        assert!(!domain_is(b"evilgoogle.com", b"google.com"));
        assert!(domain_is(b"www.google.com", b".google.com"));
        assert!(!domain_is(b"", b"google.com"));
        assert!(!domain_is(b"google.com", b""));
        assert!(!domain_is(b"com", b"google.com"));
    }

    #[test]
    fn encoder_and_decoder_views_match_the_functions() {
        let decoder = UrlEscapeDecoder::new(b"a%20b", DecodeUrlMode::Utf8);
        let expected: Vec<u16> = "a b".encode_utf16().collect();
        assert_eq!(decoder.view(), expected.as_slice());
        let encoder = UriComponentEncoder::new(b"a b");
        assert_eq!(encoder.view(), b"a%20b");
    }

    #[test]
    fn invalid_escapes_are_found() {
        assert!(!has_invalid_url_escape_sequences(b"a%20b"));
        assert!(has_invalid_url_escape_sequences(b"a%2"));
        assert!(has_invalid_url_escape_sequences(b"%zz"));
    }

    #[test]
    fn uri_components_are_encoded() {
        assert_eq!(
            encode_uri_component_to_string(b"a b/c"),
            b"a%20b%2Fc".to_vec()
        );
        // The quote is not a component character in the C++ table, so it is escaped.
        assert_eq!(
            encode_uri_component_to_string(b"abc-_.!~*'()"),
            b"abc-_.!~*%27()".to_vec()
        );
    }

    #[test]
    fn escape_sequences_decode_to_utf16() {
        let decoded = decode_url_escape_sequences_to_string(b"a%20b%C3%A9", DecodeUrlMode::Utf8);
        assert_eq!(decoded, "a b\u{e9}");
    }

    #[test]
    fn scheme_registry_knows_the_defaults() {
        assert!(is_standard_scheme(b"https"));
        assert!(is_standard_scheme(b"HTTP"));
        assert!(!is_standard_scheme(b"foo"));
        assert!(!is_standard::<u8>(None));
        assert!(!is_standard::<u8>(Some(b"")));
        assert!(is_referrer_scheme(Some(b"http")));
    }

    #[test]
    fn compare_scheme_component_ignores_case() {
        let spec = b"HTTP://x";
        let component = Component::new(0, 4);
        assert!(compare_scheme_component(spec, &component, "http"));
        assert!(!compare_scheme_component(
            spec,
            &Component::default(),
            "http"
        ));
        assert!(compare_scheme_component(spec, &Component::new(0, 0), ""));
    }
}
