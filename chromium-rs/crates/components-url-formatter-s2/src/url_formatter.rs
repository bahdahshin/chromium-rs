// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/url_formatter/url_formatter.{h,cc}`: formats URLs for display.
//!
//! The C++ code reads the IDN spoof checker, the ICU UIDNA handle and the
//! public suffix list from globals. Here they are passed in a
//! [`FormatterEnv`]: the spoof checker is [`IdnSpoofChecker`] (the class of
//! `idn_spoof_checker.h`, which is not in any crate), and the UIDNA handle is
//! [`Uidna`].
//!
//! Strings are UTF-16 (`Vec<u16>`) where C++ uses `std::u16string`. Input URLs
//! are bytes (`&[u8]`), and host names from the input are ASCII.

use std::collections::BTreeSet;

use chromium_base::escape::unescape_rule;
use components_regional_capabilities_s1::url_env::UrlEnv;
use components_sync_s3::idn_spoof_checker_types::{
    IdnSpoofCheckerResult, SkeletonType, TopDomainEntry,
};
use net_base_s1::registry_controlled_domain::PrivateRegistryFilter;
use url_4::component::Component;
use url_parse_s1::url_parse::{count_characters_before, ComponentType};
use url_s1::parsed::Parsed;
use url_s2::gurl::GURL;
use url_s2::url_util::find_and_compare_scheme;

use crate::offset_adjuster::{
    adjust_offset, merge_sequential_adjustments,
    unescape_and_decode_utf8_url_component_with_adjustments, utf8_to_utf16_with_adjustments,
    Adjustment, Adjustments,
};

/// `FormatUrlType`: a set of `kFormatUrlOmit*` flags.
pub type FormatUrlType = u32;
/// `FormatUrlTypes`: the same, as a bit mask.
pub type FormatUrlTypes = u32;

/// `Skeletons` (`base::flat_set<std::string>`).
pub type Skeletons = BTreeSet<String>;

/// `kFormatUrlOmitNothing`: nothing is omitted.
pub const FORMAT_URL_OMIT_NOTHING: FormatUrlType = 0;
/// `kFormatUrlOmitUsernamePassword`: any username and password are removed.
pub const FORMAT_URL_OMIT_USERNAME_PASSWORD: FormatUrlType = 1 << 0;
/// `kFormatUrlOmitHTTP`: the `http://` scheme is removed.
pub const FORMAT_URL_OMIT_HTTP: FormatUrlType = 1 << 1;
/// `kFormatUrlOmitTrailingSlashOnBareHostname`: a path of only `/` is removed.
pub const FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME: FormatUrlType = 1 << 2;
/// `kFormatUrlOmitHTTPS`: the `https://` scheme is removed.
pub const FORMAT_URL_OMIT_HTTPS: FormatUrlType = 1 << 3;
/// `kFormatUrlOmitTrivialSubdomains`: `www.` is removed.
pub const FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS: FormatUrlType = 1 << 5;
/// `kFormatUrlTrimAfterHost`: everything after the host is removed.
pub const FORMAT_URL_TRIM_AFTER_HOST: FormatUrlType = 1 << 6;
/// `kFormatUrlOmitFileScheme`: the `file://` scheme is removed.
pub const FORMAT_URL_OMIT_FILE_SCHEME: FormatUrlType = 1 << 7;
/// `kFormatUrlOmitMailToScheme`: the `mailto:` scheme is removed.
pub const FORMAT_URL_OMIT_MAIL_TO_SCHEME: FormatUrlType = 1 << 8;
/// `kFormatUrlOmitMobilePrefix`: the `m.` prefix is removed.
pub const FORMAT_URL_OMIT_MOBILE_PREFIX: FormatUrlType = 1 << 9;
/// `kFormatUrlOmitDefaults`: the flags that are omitted by default.
pub const FORMAT_URL_OMIT_DEFAULTS: FormatUrlType = FORMAT_URL_OMIT_USERNAME_PASSWORD
    | FORMAT_URL_OMIT_HTTP
    | FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME;

/// `url_formatter::IDNConversionResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdnConversionResult {
    /// The conversion of the input, or the input if it is not safe to show.
    pub result: Vec<u16>,
    /// Whether the input has an IDN component, even if it was not converted.
    pub has_idn_component: bool,
    /// The top domain that the host looks like. Empty if none.
    pub matching_top_domain: TopDomainEntry,
    /// The result of the spoof check, see the C++ header.
    pub spoof_check_result: IdnSpoofCheckerResult,
}

impl IdnConversionResult {
    fn new() -> Self {
        Self {
            result: Vec::new(),
            has_idn_component: false,
            matching_top_domain: TopDomainEntry::default(),
            spoof_check_result: IdnSpoofCheckerResult::None,
        }
    }
}

/// `IDNSpoofChecker`: the spoof checks and the top domain list of
/// `components/url_formatter/spoof_checks/idn_spoof_checker.h`. That class is
/// not in any crate, so only the methods that `url_formatter.cc` calls are
/// here. The implementation is supplied by the caller.
pub trait IdnSpoofChecker {
    /// `SafeToDisplayAsUnicode`: the spoof check of one label. `top_level_domain`
    /// is the TLD in ASCII and `top_level_domain_unicode` the same TLD in
    /// Unicode, which is empty if the TLD is not well formed punycode.
    fn safe_to_display_as_unicode(
        &self,
        label: &[u16],
        top_level_domain: &[u8],
        top_level_domain_unicode: &[u16],
    ) -> IdnSpoofCheckerResult;

    /// `GetSimilarTopDomain`: the top domain that `host` looks like, or an
    /// empty entry.
    fn get_similar_top_domain(&self, host: &[u16]) -> TopDomainEntry;

    /// `GetSkeletons`: the skeletons of `host`.
    fn get_skeletons(&self, host: &[u16]) -> Skeletons;

    /// `IsTopDomain`: whether the domain of `url` is a top domain.
    fn is_top_domain(&self, url: &GURL) -> bool;

    /// `IsDomainAndRegistryATopDomain`.
    fn is_domain_and_registry_a_top_domain(&self, domain_and_registry: &str) -> bool;

    /// `LookupSkeletonInTopDomains`.
    fn lookup_skeleton_in_top_domains(
        &self,
        skeleton: &str,
        skeleton_type: SkeletonType,
    ) -> TopDomainEntry;

    /// `MaybeRemoveDiacritics`: `host` without diacritics if it only has Latin,
    /// Greek and Cyrillic characters, else `host` itself.
    fn maybe_remove_diacritics(&self, host: &[u16]) -> Vec<u16>;
}

/// `UIDNA`: the UTS 46 label conversion of ICU (`uidna_labelToUnicode`).
pub trait Uidna {
    /// Converts one label to Unicode. Returns the result only when ICU succeeds
    /// and reports no errors, as the C++ code requires. `None` otherwise.
    fn label_to_unicode(&self, label: &[u16]) -> Option<Vec<u16>>;
}

/// Everything that the formatting functions read from global state in C++.
#[derive(Clone, Copy)]
pub struct FormatterEnv<'a> {
    /// The URL parser, IDNA support and public suffix list.
    pub url: UrlEnv<'a>,
    /// The IDN spoof checker, which replaces `GetIDNSpoofChecker()`.
    pub idn: &'a dyn IdnSpoofChecker,
    /// The UIDNA handle, which replaces `GetUIDNA()`.
    pub uidna: &'a dyn Uidna,
}

/// `kWwwLength`.
const WWW_LENGTH: usize = 4;
/// `kMobilePrefixLength`.
const MOBILE_PREFIX_LENGTH: usize = 2;

/// The bytes of `spec` in `begin..begin+len`, or an empty slice if they are
/// out of range. The C++ code assumes that they are in range.
fn sub_bytes(spec: &[u8], begin: usize, len: usize) -> &[u8] {
    let end = begin.saturating_add(len).min(spec.len());
    let begin = begin.min(end);
    spec.get(begin..end).unwrap_or_default()
}

/// Widens ASCII or Latin-1 bytes to UTF-16, as `std::u16string::insert` does.
fn widen(bytes: &[u8]) -> Vec<u16> {
    bytes.iter().map(|&b| u16::from(b)).collect()
}

/// `base::StartsWith` for UTF-16 text.
fn starts_with16(text: &[u16], prefix: &str) -> bool {
    text.len() >= prefix.len()
        && text
            .iter()
            .zip(prefix.bytes())
            .all(|(&a, b)| a == u16::from(b))
}

/// The `Transform` that `AppendFormattedComponent` runs on a component.
#[derive(Clone, Copy)]
enum Transform {
    /// `HostComponentTransform`.
    Host {
        trim_trivial_subdomains: bool,
        trim_mobile_prefix: bool,
    },
    /// `NonHostComponentTransform`.
    NonHost { unescape_rules: u32 },
    /// `RefComponentTransform`.
    Ref { unescape_rules: u32 },
}

impl Transform {
    /// `Execute`: the transformed text. `adjustments` gets the changes.
    fn execute(
        self,
        env: &FormatterEnv<'_>,
        component_text: &[u8],
        adjustments: &mut Adjustments,
    ) -> Vec<u16> {
        match self {
            Transform::Host {
                trim_trivial_subdomains,
                trim_mobile_prefix,
            } => host_execute(
                env,
                component_text,
                trim_trivial_subdomains,
                trim_mobile_prefix,
                adjustments,
            ),
            Transform::NonHost { unescape_rules } => {
                non_host_execute(component_text, unescape_rules, adjustments)
            }
            Transform::Ref { unescape_rules } => {
                ref_execute(component_text, unescape_rules, adjustments)
            }
        }
    }
}

/// `NonHostComponentTransform::Execute`.
fn non_host_execute(
    component_text: &[u8],
    unescape_rules: u32,
    adjustments: &mut Adjustments,
) -> Vec<u16> {
    if unescape_rules == unescape_rule::NONE {
        let mut out = Vec::new();
        utf8_to_utf16_with_adjustments(component_text, &mut out, Some(&mut *adjustments));
        out
    } else {
        unescape_and_decode_utf8_url_component_with_adjustments(
            component_text,
            unescape_rules,
            Some(&mut *adjustments),
        )
    }
}

/// `RefComponentTransform::Execute`. It keeps `%2D` (`-`) inside text fragment
/// directives (`#:~:text=...`) escaped, because `-` is a delimiter there.
fn ref_execute(
    component_text: &[u8],
    unescape_rules: u32,
    adjustments: &mut Adjustments,
) -> Vec<u16> {
    let result = non_host_execute(component_text, unescape_rules, adjustments);
    if adjustments.is_empty() {
        return result;
    }
    const FRAGMENT_DIRECTIVE_DELIMITER: &[u8] = b":~:";
    const TEXT_DIRECTIVE_PREFIX: &[u8] = b"text=";
    let text_view = component_text;
    let Some(directive_pos) = find_bytes(text_view, FRAGMENT_DIRECTIVE_DELIMITER, 0) else {
        return result;
    };
    let directive_start = directive_pos + FRAGMENT_DIRECTIVE_DELIMITER.len();
    let mut directive_end = directive_start;
    let mut in_text_directive = false;
    let mut restored: Vec<u16> = Vec::new();
    let mut copied_up_to: usize = 0;
    let mut original_lengths: usize = 0;
    let mut output_lengths: usize = 0;
    let mut write_it: usize = 0;
    let count = adjustments.len();
    for it in 0..count {
        let adjustment = adjustments[it];
        if adjustment.original_offset >= directive_start && adjustment.original_length == 3 {
            let escaped = sub_bytes(text_view, adjustment.original_offset, 3);
            if escaped.eq_ignore_ascii_case(b"%2d") {
                while adjustment.original_offset >= directive_end {
                    let current_start = directive_end;
                    let next_amp = find_bytes(text_view, b"&", current_start);
                    directive_end = match next_amp {
                        None => text_view.len(),
                        Some(pos) => pos + 1,
                    };
                    if directive_end <= current_start {
                        break;
                    }
                    in_text_directive = text_view
                        .get(current_start..)
                        .unwrap_or_default()
                        .starts_with(TEXT_DIRECTIVE_PREFIX);
                }
                if in_text_directive {
                    let result_pos = adjustment
                        .original_offset
                        .wrapping_sub(original_lengths)
                        .wrapping_add(output_lengths);
                    restored.extend_from_slice(
                        result.get(copied_up_to..result_pos).unwrap_or_default(),
                    );
                    restored.extend(widen(escaped));
                    copied_up_to = result_pos.saturating_add(1);
                    original_lengths = original_lengths.wrapping_add(adjustment.original_length);
                    output_lengths = output_lengths.wrapping_add(adjustment.output_length);
                    continue;
                }
            }
        }
        original_lengths = original_lengths.wrapping_add(adjustment.original_length);
        output_lengths = output_lengths.wrapping_add(adjustment.output_length);
        if write_it != it {
            adjustments[write_it] = adjustment;
        }
        write_it += 1;
    }
    adjustments.truncate(write_it);
    if restored.is_empty() {
        return result;
    }
    restored.extend_from_slice(result.get(copied_up_to..).unwrap_or_default());
    restored
}

/// The position of `needle` in `haystack` at or after `from`.
fn find_bytes(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let tail = haystack.get(from..)?;
    tail.windows(needle.len())
        .position(|window| window == needle)
        .map(|pos| pos + from)
}

/// `AppendFormattedComponent`: transforms the part of `spec` covered by
/// `original_component`, and appends it to `output`. `output_component` gets
/// the new component, and `adjustments` the changes, with offsets into `spec`.
fn append_formatted_component(
    env: &FormatterEnv<'_>,
    spec: &[u8],
    original_component: Component,
    transform: Transform,
    output: &mut Vec<u16>,
    output_component: Option<&mut Component>,
    adjustments: Option<&mut Adjustments>,
) {
    if original_component.is_nonempty() {
        let begin = usize::try_from(original_component.begin).unwrap_or(0);
        let len = usize::try_from(original_component.len).unwrap_or(0);
        let output_begin = output.len();
        let component_str = sub_bytes(spec, begin, len);
        let mut component_adjustments = Adjustments::new();
        let transformed = transform.execute(env, component_str, &mut component_adjustments);
        output.extend_from_slice(&transformed);
        // Shift the offsets so that they are valid for `spec`.
        for adjustment in component_adjustments.iter_mut() {
            adjustment.original_offset = adjustment.original_offset.wrapping_add(begin);
        }
        if let Some(adjustments) = adjustments {
            adjustments.extend_from_slice(&component_adjustments);
        }
        if let Some(output_component) = output_component {
            output_component.begin = i32::try_from(output_begin).unwrap_or(i32::MAX);
            output_component.len = i32::try_from(output.len() - output_begin).unwrap_or(i32::MAX);
        }
    } else if let Some(output_component) = output_component {
        *output_component = Component::default();
    }
}

/// `AdjustComponent`: if `component` is valid, its begin moves by `delta`.
fn adjust_component(delta: i32, component: &mut Component) {
    if !component.is_valid() {
        return;
    }
    component.begin = component.begin.wrapping_add(delta);
}

/// `AdjustAllComponentsButScheme`.
fn adjust_all_components_but_scheme(delta: i32, parsed: &mut Parsed) {
    adjust_component(delta, &mut parsed.username);
    adjust_component(delta, &mut parsed.password);
    adjust_component(delta, &mut parsed.host);
    adjust_component(delta, &mut parsed.port);
    adjust_component(delta, &mut parsed.path);
    adjust_component(delta, &mut parsed.query);
    adjust_component(delta, &mut parsed.r#ref);
}

/// `FormatViewSourceUrl`: formats the URL inside a `view-source:` URL. The
/// `view-source:` prefix is kept, and the inner URL is formatted without the
/// flags that would hide parts of it.
fn format_view_source_url(
    env: &FormatterEnv<'_>,
    url: &GURL,
    format_types: FormatUrlTypes,
    unescape_rules: u32,
    new_parsed: &mut Parsed,
    mut prefix_end: Option<&mut usize>,
    adjustments: &mut Adjustments,
) -> Vec<u16> {
    const VIEW_SOURCE: &[u8] = b"view-source:";
    // The URL in view-source should never have destructive elisions applied.
    let format_types = format_types
        & !(FORMAT_URL_OMIT_HTTPS
            | FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS
            | FORMAT_URL_TRIM_AFTER_HOST
            | FORMAT_URL_OMIT_FILE_SCHEME);
    let url_str = url.possibly_invalid_spec();
    adjustments.clear();
    let inner = env
        .url
        .gurl(sub_bytes(url_str, VIEW_SOURCE.len(), usize::MAX));
    let inner_result = format_url_with_adjustments(
        env,
        &inner,
        format_types,
        unescape_rules,
        Some(&mut *new_parsed),
        prefix_end.as_deref_mut(),
        &mut *adjustments,
    );
    let mut result = widen(VIEW_SOURCE);
    result.extend_from_slice(&inner_result);
    // Shift the adjustments past the prefix that the inner call did not see.
    for adjustment in adjustments.iter_mut() {
        adjustment.original_offset = adjustment.original_offset.wrapping_add(VIEW_SOURCE.len());
    }
    // The scheme is `view-source:real-scheme`, or just `view-source`.
    let view_source_len = VIEW_SOURCE.len() as i32;
    if new_parsed.scheme.is_nonempty() {
        new_parsed.scheme.len = new_parsed.scheme.len.wrapping_add(view_source_len);
    } else {
        new_parsed.scheme.begin = 0;
        new_parsed.scheme.len = view_source_len - 1;
    }
    adjust_all_components_but_scheme(view_source_len, new_parsed);
    if let Some(prefix_end) = prefix_end {
        *prefix_end = prefix_end.wrapping_add(VIEW_SOURCE.len());
    }
    result
}

/// `GetTopLevelDomain`: the TLD of `host` in ASCII, and in Unicode. The Unicode
/// form is empty if the TLD is not well formed punycode.
fn get_top_level_domain(env: &FormatterEnv<'_>, host: &[u8]) -> (Vec<u8>, Vec<u16>) {
    let Some(last_dot) = host.iter().rposition(|&b| b == b'.') else {
        return (Vec::new(), Vec::new());
    };
    let top_level_domain = host[last_dot + 1..].to_vec();
    let mut top_level_domain_unicode = Vec::new();
    // Convert the TLD, ignoring the spoof check results. This decodes any valid
    // punycode.
    idn_to_unicode_one_component(
        env,
        &widen(&top_level_domain),
        &[],
        &[],
        true,
        &mut top_level_domain_unicode,
    );
    (top_level_domain, top_level_domain_unicode)
}

/// `IDNToUnicodeWithAdjustmentsImpl`. Converts each label of `host` (ASCII
/// bytes) separately, since script matching is per label. The top domain check
/// is skipped when `ignore_spoof_check_results` is set.
fn idn_to_unicode_with_adjustments_impl(
    env: &FormatterEnv<'_>,
    host: &[u8],
    adjustments: Option<&mut Adjustments>,
    ignore_spoof_check_results: bool,
) -> IdnConversionResult {
    let mut adjustments = adjustments;
    if let Some(adjustments) = adjustments.as_mut() {
        adjustments.clear();
    }
    let host16 = widen(host);
    let (top_level_domain, top_level_domain_unicode) = get_top_level_domain(env, host);
    let mut result = IdnConversionResult::new();
    let mut out16: Vec<u16> = Vec::new();
    let mut component_start: usize = 0;
    while component_start < host16.len() {
        let component_end = host16[component_start..]
            .iter()
            .position(|&c| c == u16::from(b'.'))
            .map_or(host16.len(), |pos| pos + component_start);
        let component_length = component_end - component_start;
        let new_component_start = out16.len();
        let mut component_result = ComponentResult::default();
        if component_end > component_start {
            component_result = idn_to_unicode_one_component(
                env,
                &host16[component_start..component_end],
                &top_level_domain,
                &top_level_domain_unicode,
                ignore_spoof_check_results,
                &mut out16,
            );
            result.has_idn_component |= component_result.has_idn_component;
            if component_result.spoof_check_result != IdnSpoofCheckerResult::None
                && (result.spoof_check_result == IdnSpoofCheckerResult::None
                    || result.spoof_check_result == IdnSpoofCheckerResult::Safe)
            {
                result.spoof_check_result = component_result.spoof_check_result;
            }
        }
        let new_component_length = out16.len() - new_component_start;
        if component_result.converted {
            if let Some(adjustments) = adjustments.as_mut() {
                adjustments.push(Adjustment::new(
                    component_start,
                    component_length,
                    new_component_length,
                ));
            }
        }
        // Add the dot that ends this component, if there is one.
        if component_end < host16.len() {
            out16.push(u16::from(b'.'));
        }
        component_start = component_end + 1;
    }
    result.result = out16.clone();
    // Leave as punycode any input that spoofs a top domain.
    if result.has_idn_component {
        result.matching_top_domain = env.idn.get_similar_top_domain(&out16);
        if !ignore_spoof_check_results && !result.matching_top_domain.domain.is_empty() {
            if let Some(adjustments) = adjustments.as_mut() {
                adjustments.clear();
            }
            result.result = host16;
        }
    }
    result
}

/// `IDNToUnicodeWithAdjustments`.
fn idn_to_unicode_with_adjustments(
    env: &FormatterEnv<'_>,
    host: &[u8],
    adjustments: Option<&mut Adjustments>,
) -> IdnConversionResult {
    idn_to_unicode_with_adjustments_impl(env, host, adjustments, false)
}

/// `UnsafeIDNToUnicodeWithAdjustments`.
fn unsafe_idn_to_unicode_with_adjustments(
    env: &FormatterEnv<'_>,
    host: &[u8],
    adjustments: Option<&mut Adjustments>,
) -> IdnConversionResult {
    idn_to_unicode_with_adjustments_impl(env, host, adjustments, true)
}

/// `ComponentResult`: what happened to one label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ComponentResult {
    /// The label was converted to Unicode.
    converted: bool,
    /// The label is an IDN, even if it was not converted.
    has_idn_component: bool,
    /// The result of the spoof check.
    spoof_check_result: IdnSpoofCheckerResult,
}

impl Default for ComponentResult {
    fn default() -> Self {
        Self {
            converted: false,
            has_idn_component: false,
            spoof_check_result: IdnSpoofCheckerResult::None,
        }
    }
}

/// `SpoofCheckIDNComponent`: the spoof check of one Unicode label. The label is
/// safe to display only if the result is `Safe`.
fn spoof_check_idn_component(
    env: &FormatterEnv<'_>,
    label: &[u16],
    top_level_domain: &[u8],
    top_level_domain_unicode: &[u16],
) -> IdnSpoofCheckerResult {
    env.idn
        .safe_to_display_as_unicode(label, top_level_domain, top_level_domain_unicode)
}

/// `IDNToUnicodeOneComponent`. Converts one label (between dots) of `comp` to
/// Unicode if it is safe to display, and appends the result to `out`. The label
/// is appended as it is when it is not an IDN, or when it is not safe. With
/// `ignore_spoof_check_results`, any valid punycode is converted.
fn idn_to_unicode_one_component(
    env: &FormatterEnv<'_>,
    comp: &[u16],
    top_level_domain: &[u8],
    top_level_domain_unicode: &[u16],
    ignore_spoof_check_results: bool,
    out: &mut Vec<u16>,
) -> ComponentResult {
    let mut result = ComponentResult::default();
    if comp.is_empty() {
        return result;
    }
    // Only valid punycode can be an IDN label. It never ends with a dash.
    if !starts_with16(comp, "xn--") || comp.last() == Some(&u16::from(b'-')) {
        out.extend_from_slice(comp);
        return result;
    }
    let original_length = out.len();
    let Some(converted) = env.uidna.label_to_unicode(comp) else {
        out.truncate(original_length);
        out.extend_from_slice(comp);
        return result;
    };
    result.has_idn_component = true;
    out.extend_from_slice(&converted);
    result.spoof_check_result =
        spoof_check_idn_component(env, &converted, top_level_domain, top_level_domain_unicode);
    debug_assert_ne!(result.spoof_check_result, IdnSpoofCheckerResult::None);
    if ignore_spoof_check_results || result.spoof_check_result == IdnSpoofCheckerResult::Safe {
        result.converted = true;
        return result;
    }
    // Not safe: keep the input as it was.
    out.truncate(original_length);
    out.extend_from_slice(comp);
    result
}

/// `HasTwoViewSourceSchemes`: whether `spec` has `view-source:` twice.
fn has_two_view_source_schemes(env: &FormatterEnv<'_>, spec: &[u8]) -> bool {
    let mut scheme = Component::default();
    let deps = env.url.url();
    if !find_and_compare_scheme(&deps, spec, "view-source", Some(&mut scheme)) {
        return false;
    }
    // Consume the scheme and the colon after it.
    let rest_start = usize::try_from(scheme.begin.saturating_add(scheme.len)).unwrap_or(0);
    let rest = spec.get(rest_start..).unwrap_or_default();
    if rest.first() != Some(&b':') {
        return false;
    }
    find_and_compare_scheme(&deps, &rest[1..], "view-source", None)
}

/// `FormatUrl`: a display string for `url`. See the C++ header for the flags.
/// `new_parsed` gets the components of the result, `prefix_end` the length
/// before the host, and `offset_for_adjustment` is adjusted for the changes.
pub fn format_url(
    env: &FormatterEnv<'_>,
    url: &GURL,
    format_types: FormatUrlTypes,
    unescape_rules: u32,
    new_parsed: Option<&mut Parsed>,
    prefix_end: Option<&mut usize>,
    offset_for_adjustment: Option<&mut usize>,
) -> Vec<u16> {
    let mut adjustments = Adjustments::new();
    let result = format_url_with_adjustments(
        env,
        url,
        format_types,
        unescape_rules,
        new_parsed,
        prefix_end,
        &mut adjustments,
    );
    if let Some(offset) = offset_for_adjustment {
        adjust_offset(&adjustments, offset, result.len());
    }
    result
}

/// `FormatUrl(url)`: the default flags, with spaces unescaped.
pub fn format_url_default(env: &FormatterEnv<'_>, url: &GURL) -> Vec<u16> {
    format_url(
        env,
        url,
        FORMAT_URL_OMIT_DEFAULTS,
        unescape_rule::SPACES,
        None,
        None,
        None,
    )
}

/// `FormatUrlWithOffsets`: like [`format_url`], for several offsets at once.
pub fn format_url_with_offsets(
    env: &FormatterEnv<'_>,
    url: &GURL,
    format_types: FormatUrlTypes,
    unescape_rules: u32,
    new_parsed: Option<&mut Parsed>,
    prefix_end: Option<&mut usize>,
    offsets_for_adjustment: &mut [usize],
) -> Vec<u16> {
    let mut adjustments = Adjustments::new();
    let result = format_url_with_adjustments(
        env,
        url,
        format_types,
        unescape_rules,
        new_parsed,
        prefix_end,
        &mut adjustments,
    );
    crate::offset_adjuster::adjust_offsets(&adjustments, offsets_for_adjustment, result.len());
    result
}

/// `FormatUrlWithAdjustments`. `adjustments` gets every change made to `url`
/// to produce the returned string, sorted by offset.
pub fn format_url_with_adjustments(
    env: &FormatterEnv<'_>,
    url: &GURL,
    format_types: FormatUrlTypes,
    unescape_rules: u32,
    new_parsed: Option<&mut Parsed>,
    mut prefix_end: Option<&mut usize>,
    adjustments: &mut Adjustments,
) -> Vec<u16> {
    adjustments.clear();
    let mut parsed_temp = Parsed::default();
    let new_parsed: &mut Parsed = match new_parsed {
        None => &mut parsed_temp,
        Some(parsed) => {
            *parsed = Parsed::default();
            parsed
        }
    };

    // view-source: formats the URL inside it. A repeated view-source is not
    // handled this way, which stops the recursion.
    if url.scheme_is(b"view-source")
        && !has_two_view_source_schemes(env, url.possibly_invalid_spec())
    {
        return format_view_source_url(
            env,
            url,
            format_types,
            unescape_rules,
            new_parsed,
            prefix_end,
            adjustments,
        );
    }

    // Both valid and invalid URLs are handled: the spec is the same either way.
    let spec = url.possibly_invalid_spec();
    let parsed: &Parsed = url.parsed_for_possibly_invalid_spec();

    // The scheme and the separators, which are ASCII.
    let scheme_size = usize::try_from(count_characters_before(
        parsed,
        ComponentType::Username,
        true,
    ))
    .unwrap_or(0);
    let mut url_string: Vec<u16> = widen(sub_bytes(spec, 0, scheme_size));
    new_parsed.scheme = parsed.scheme;

    // Username and password.
    if format_types & FORMAT_URL_OMIT_USERNAME_PASSWORD != 0
        || format_types & FORMAT_URL_TRIM_AFTER_HOST != 0
    {
        // They are removed: they can be used for attacks, as in
        // "http://google.com:search@evil.ru/".
        new_parsed.username = Component::default();
        new_parsed.password = Component::default();
        if parsed.username.is_nonempty() || parsed.password.is_nonempty() {
            if parsed.username.is_nonempty() && parsed.password.is_nonempty() {
                // The two extra characters are the ':' and the '@'.
                adjustments.push(Adjustment::new(
                    to_usize(parsed.username.begin),
                    to_usize(
                        parsed
                            .username
                            .len
                            .wrapping_add(parsed.password.len)
                            .wrapping_add(2),
                    ),
                    0,
                ));
            } else {
                let nonempty = if parsed.username.is_nonempty() {
                    parsed.username
                } else {
                    parsed.password
                };
                // The one extra character is the '@'.
                adjustments.push(Adjustment::new(
                    to_usize(nonempty.begin),
                    to_usize(nonempty.len.wrapping_add(1)),
                    0,
                ));
            }
        }
    } else {
        append_formatted_component(
            env,
            spec,
            parsed.username,
            Transform::NonHost { unescape_rules },
            &mut url_string,
            Some(&mut new_parsed.username),
            Some(&mut *adjustments),
        );
        if parsed.password.is_valid() {
            url_string.push(u16::from(b':'));
        }
        append_formatted_component(
            env,
            spec,
            parsed.password,
            Transform::NonHost { unescape_rules },
            &mut url_string,
            Some(&mut new_parsed.password),
            Some(&mut *adjustments),
        );
        if parsed.username.is_valid() || parsed.password.is_valid() {
            url_string.push(u16::from(b'@'));
        }
    }
    if let Some(prefix_end) = prefix_end.as_mut() {
        **prefix_end = url_string.len();
    }

    // Host.
    let trim_trivial_subdomains = format_types & FORMAT_URL_OMIT_TRIVIAL_SUBDOMAINS != 0;
    let trim_mobile_prefix = format_types & FORMAT_URL_OMIT_MOBILE_PREFIX != 0;
    append_formatted_component(
        env,
        spec,
        parsed.host,
        Transform::Host {
            trim_trivial_subdomains,
            trim_mobile_prefix,
        },
        &mut url_string,
        Some(&mut new_parsed.host),
        Some(&mut *adjustments),
    );

    // Port.
    if parsed.port.is_nonempty() {
        url_string.push(u16::from(b':'));
        new_parsed.port.begin = i32::try_from(url_string.len()).unwrap_or(i32::MAX);
        url_string.extend(widen(sub_bytes(
            spec,
            to_usize(parsed.port.begin),
            to_usize(parsed.port.len),
        )));
        new_parsed.port.len = i32::try_from(url_string.len())
            .unwrap_or(i32::MAX)
            .wrapping_sub(new_parsed.port.begin);
    } else {
        new_parsed.port = Component::default();
    }

    // Path, query and ref. Both get the same unescaping and conversion.
    if format_types & FORMAT_URL_TRIM_AFTER_HOST != 0
        && url.is_standard()
        && !url.scheme_is_file()
        && !url.scheme_is_file_system()
    {
        let mut trimmed_length = to_usize(parsed.path.len);
        // The query, and the '?' that starts it.
        if parsed.query.is_valid() {
            trimmed_length = trimmed_length
                .wrapping_add(to_usize(parsed.query.len))
                .wrapping_add(1);
        }
        // The ref, and the '#' that starts it.
        if parsed.r#ref.is_valid() {
            trimmed_length = trimmed_length
                .wrapping_add(to_usize(parsed.r#ref.len))
                .wrapping_add(1);
        }
        adjustments.push(Adjustment::new(
            to_usize(parsed.path.begin),
            trimmed_length,
            0,
        ));
    } else if format_types & FORMAT_URL_OMIT_TRAILING_SLASH_ON_BARE_HOSTNAME != 0
        && can_strip_trailing_slash(url)
    {
        // Omit the path, which is a single trailing slash. There is no query
        // or ref.
        if parsed.path.is_nonempty() {
            adjustments.push(Adjustment::new(
                to_usize(parsed.path.begin),
                to_usize(parsed.path.len),
                0,
            ));
        }
    } else {
        append_formatted_component(
            env,
            spec,
            parsed.path,
            Transform::NonHost { unescape_rules },
            &mut url_string,
            Some(&mut new_parsed.path),
            Some(&mut *adjustments),
        );
        if parsed.query.is_valid() {
            url_string.push(u16::from(b'?'));
        }
        append_formatted_component(
            env,
            spec,
            parsed.query,
            Transform::NonHost { unescape_rules },
            &mut url_string,
            Some(&mut new_parsed.query),
            Some(&mut *adjustments),
        );
        if parsed.r#ref.is_valid() {
            url_string.push(u16::from(b'#'));
        }
        append_formatted_component(
            env,
            spec,
            parsed.r#ref,
            Transform::Ref { unescape_rules },
            &mut url_string,
            Some(&mut new_parsed.r#ref),
            Some(&mut *adjustments),
        );
    }

    // url_formatter::FixupURL() reads "ftp.foo.com" as ftp://ftp.foo.com. If
    // the scheme of such a host is removed, the meaning of the input changes,
    // so the scheme is kept.
    let host = url.get_host();
    let strip_scheme = !host.starts_with(b"ftp.")
        && ((format_types & FORMAT_URL_OMIT_HTTP != 0 && url.scheme_is(b"http"))
            || (format_types & FORMAT_URL_OMIT_HTTPS != 0 && url.scheme_is(b"https"))
            || (format_types & FORMAT_URL_OMIT_FILE_SCHEME != 0 && url.scheme_is(b"file"))
            || (format_types & FORMAT_URL_OMIT_MAIL_TO_SCHEME != 0 && url.scheme_is(b"mailto")));

    // Schemes are removed after the fact.
    if strip_scheme {
        let scheme_and_separator_len = if url.scheme_is(b"mailto") {
            // The ':' after the scheme.
            new_parsed.scheme.len.wrapping_add(1)
        } else {
            // The "://" after the scheme.
            new_parsed.scheme.len.wrapping_add(3)
        };
        let remove = scheme_size.min(url_string.len());
        url_string.drain(..remove);
        // The adjustments are already relative to the string with the scheme,
        // so they stay right after the scheme is stripped.
        adjustments.insert(0, Adjustment::new(0, scheme_size, 0));
        if let Some(prefix_end) = prefix_end.as_mut() {
            **prefix_end = prefix_end.wrapping_sub(scheme_size);
        }
        new_parsed.scheme = Component::default();
        adjust_all_components_but_scheme(-scheme_and_separator_len, new_parsed);
    }
    url_string
}

/// `CanStripTrailingSlash`: whether `url` is a standard, non-file URL with
/// nothing but `/` after the host.
pub fn can_strip_trailing_slash(url: &GURL) -> bool {
    url.is_standard()
        && !url.scheme_is_file()
        && !url.scheme_is_file_system()
        && !url.has_query()
        && !url.has_ref()
        && url.path() == b"/"
}

/// `AppendFormattedHost`: appends the host of `url`, converted to Unicode if it
/// is safe.
pub fn append_formatted_host(env: &FormatterEnv<'_>, url: &GURL, output: &mut Vec<u16>) {
    append_formatted_component(
        env,
        url.possibly_invalid_spec(),
        url.parsed_for_possibly_invalid_spec().host,
        Transform::Host {
            trim_trivial_subdomains: false,
            trim_mobile_prefix: false,
        },
        output,
        None,
        None,
    );
}

/// `IDNToUnicode`: the Unicode form of `host` (ASCII, canonical), or `host` if
/// it is not an IDN or is not safe to display.
pub fn idn_to_unicode(env: &FormatterEnv<'_>, host: &[u8]) -> Vec<u16> {
    idn_to_unicode_with_adjustments(env, host, None).result
}

/// `UnsafeIDNToUnicodeWithDetails`: like [`idn_to_unicode`], without spoof
/// checks, with more details. Do not use it to display URLs.
pub fn unsafe_idn_to_unicode_with_details(
    env: &FormatterEnv<'_>,
    host: &[u8],
) -> IdnConversionResult {
    unsafe_idn_to_unicode_with_adjustments(env, host, None)
}

/// `StripWWW`: removes a `www.` prefix from `host` if it is eligible. A host
/// with no registry-controlled domain (an intranet host) is left alone, and so
/// is one where `www.` is part of the domain and registry.
pub fn strip_www(env: &FormatterEnv<'_>, host: &str) -> String {
    String::from_utf8_lossy(&strip_www_bytes(env, host.as_bytes())).into_owned()
}

/// [`strip_www`] on bytes. The host of a canonical URL is ASCII.
fn strip_www_bytes(env: &FormatterEnv<'_>, text: &[u8]) -> Vec<u8> {
    // The registry and the domain are excluded from the stripping.
    let domain_and_registry = match std::str::from_utf8(text) {
        Ok(host) => env
            .url
            .domain_and_registry_for_host(host, PrivateRegistryFilter::IncludePrivateRegistries),
        Err(_) => String::new(),
    };
    if domain_and_registry.is_empty() {
        return text.to_vec();
    }
    if text.len().saturating_sub(domain_and_registry.len()) >= WWW_LENGTH
        && text.starts_with(b"www.")
    {
        text[WWW_LENGTH..].to_vec()
    } else {
        text.to_vec()
    }
}

/// `StripWWWFromHostComponent`: moves the begin of `host`, a component of
/// `url`, past a `www.` prefix if [`strip_www`] would remove it.
pub fn strip_www_from_host_component(env: &FormatterEnv<'_>, url: &str, host: &mut Component) {
    let host_str = sub_bytes(url.as_bytes(), to_usize(host.begin), to_usize(host.len));
    if strip_www_bytes(env, host_str) == host_str {
        return;
    }
    host.begin = host.begin.wrapping_add(WWW_LENGTH as i32);
    host.len = host.len.wrapping_sub(WWW_LENGTH as i32);
}

/// `StripMobilePrefix`: removes an `m.` prefix from `text`, if it has one.
pub fn strip_mobile_prefix(text: &str) -> String {
    String::from_utf8_lossy(&strip_mobile_prefix_bytes(text.as_bytes())).into_owned()
}

fn strip_mobile_prefix_bytes(text: &[u8]) -> Vec<u8> {
    if text.len() >= MOBILE_PREFIX_LENGTH && text.starts_with(b"m.") {
        text[MOBILE_PREFIX_LENGTH..].to_vec()
    } else {
        text.to_vec()
    }
}

/// `HostComponentTransform::Execute`: the Unicode host, with `www.` and `m.`
/// removed if asked. The offsets of the removed text are recorded.
fn host_execute(
    env: &FormatterEnv<'_>,
    component_text: &[u8],
    trim_trivial_subdomains: bool,
    trim_mobile_prefix: bool,
    adjustments: &mut Adjustments,
) -> Vec<u16> {
    // Nothing to change.
    if !trim_trivial_subdomains && !trim_mobile_prefix {
        return idn_to_unicode_with_adjustments(env, component_text, Some(&mut *adjustments))
            .result;
    }

    let mut stripped: Vec<u8> = component_text.to_vec();
    if component_text.starts_with(b"www.m.") && trim_trivial_subdomains && trim_mobile_prefix {
        stripped = strip_www_bytes(env, &stripped);
        stripped = strip_mobile_prefix_bytes(&stripped);
    } else if component_text.starts_with(b"m.www.") && trim_mobile_prefix && trim_trivial_subdomains
    {
        stripped = strip_mobile_prefix_bytes(&stripped);
        stripped = strip_www_bytes(env, &stripped);
    } else {
        if trim_trivial_subdomains {
            stripped = strip_www_bytes(env, component_text);
        }
        if trim_mobile_prefix {
            stripped = strip_mobile_prefix_bytes(&stripped);
        }
    }

    // Nothing was removed: there is no adjustment for the subdomains.
    if stripped == component_text {
        return idn_to_unicode_with_adjustments(env, component_text, Some(&mut *adjustments))
            .result;
    }

    let mut offset_adjustments = Adjustments::new();
    let removed = component_text.len().wrapping_sub(stripped.len());
    if removed == MOBILE_PREFIX_LENGTH + WWW_LENGTH {
        // Both "www." and "m." were removed.
        offset_adjustments.push(Adjustment::new(0, WWW_LENGTH, 0));
        offset_adjustments.push(Adjustment::new(0, MOBILE_PREFIX_LENGTH, 0));
    } else if removed == WWW_LENGTH {
        offset_adjustments.push(Adjustment::new(0, WWW_LENGTH, 0));
    } else if removed == MOBILE_PREFIX_LENGTH {
        offset_adjustments.push(Adjustment::new(0, MOBILE_PREFIX_LENGTH, 0));
    }
    let unicode_result =
        idn_to_unicode_with_adjustments(env, &stripped, Some(&mut *adjustments)).result;
    merge_sequential_adjustments(&offset_adjustments, adjustments);
    unicode_result
}

/// `GetSkeletons`: the skeletons of `host` for spoof checking.
pub fn get_skeletons(env: &FormatterEnv<'_>, host: &[u16]) -> Skeletons {
    env.idn.get_skeletons(host)
}

/// `IsTopDomain`: whether the domain of `url` is a top domain, or a subdomain of
/// one.
pub fn is_top_domain(env: &FormatterEnv<'_>, url: &GURL) -> bool {
    env.idn.is_top_domain(url)
}

/// `IsDomainAndRegistryATopDomain`.
pub fn is_domain_and_registry_a_top_domain(
    env: &FormatterEnv<'_>,
    domain_and_registry: &str,
) -> bool {
    env.idn
        .is_domain_and_registry_a_top_domain(domain_and_registry)
}

/// `LookupSkeletonInTopDomains`, with the default `kFull` skeleton type.
pub fn lookup_skeleton_in_top_domains(
    env: &FormatterEnv<'_>,
    skeleton: &str,
    skeleton_type: SkeletonType,
) -> TopDomainEntry {
    env.idn
        .lookup_skeleton_in_top_domains(skeleton, skeleton_type)
}

/// `MaybeRemoveDiacritics`.
pub fn maybe_remove_diacritics(env: &FormatterEnv<'_>, host: &[u16]) -> Vec<u16> {
    env.idn.maybe_remove_diacritics(host)
}

/// `static_cast<size_t>(int)`: a negative component value wraps, as in C++.
fn to_usize(value: i32) -> usize {
    value as usize
}
