// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `url/url_canon_relative.cc`: relative URL resolution.
//!
//! The parser of whole URLs (`ParseAfterSpecialScheme`,
//! `ParseAfterNonSpecialScheme`, `ExtractScheme`, `ParsePathInternal`, and
//! `Parsed::CountCharactersBefore` and `Parsed::Length`) is in
//! `url/third_party/mozilla/url_parse.cc`, which is not in any crate yet. The
//! standard URL, non-special URL and file URL canonicalizers are in other
//! files too. So the functions here take them from the caller, through
//! [`RelativeDeps`]. The path, query and reference canonicalizers are in this
//! crate, in `url_canon_path`, and they are called directly.
//!
//! The Windows branches are not ported, as Linux and ChromeOS do not use them.

use third_party_api::icu::Idna;
use url_4::component::Component;
use url_4::scheme_registry::SchemeType;
use url_4::url_parse_internal::{
    count_consecutive_slashes_or_backslashes, is_slash_or_backslash, trim_url,
};
use url_s1::canon_internal::CanonChar;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::Parsed;
use url_s1::url_canon::{CanonMode, CanonOutput, CharsetConverter, Replacements};
use url_s1::url_canon_etc::canonicalize_ref;
use url_s1::url_canon_fileurl::canonicalize_file_url;
use url_s1::url_canon_non_special_url::{replace_non_special_url, replace_non_special_url_utf16};
use url_s1::url_canon_query::canonicalize_query;
use url_s2::url_canon_internal::canonical_scheme_char;
use url_s2::url_util::{compare_scheme_component, get_standard_scheme_type, is_standard};
use url_s3::url_canon_stdurl::{replace_standard_url, ReplaceStandardUnit};

use crate::url_canon_path::{canonicalize_partial_path_internal, canonicalize_path_special};
use crate::url_parse_file::{parse_file_url, ParseDeps};

/// The parsers and the other canonicalizers that relative URL resolution calls.
pub trait RelativeDeps: ParseDeps + OtherCanonicalizers {
    /// `ParseAfterSpecialScheme`: parses the URL text after the scheme, which
    /// begins at `begin`, for a special scheme.
    fn parse_after_special_scheme<T: CanonChar>(&self, spec: &[T], begin: usize, out: &mut Parsed);

    /// `ParseAfterNonSpecialScheme`: as above, for a non-special scheme.
    fn parse_after_non_special_scheme<T: CanonChar>(
        &self,
        spec: &[T],
        begin: usize,
        out: &mut Parsed,
    );

    /// `Parsed::CountCharactersBefore(Parsed::PATH, false)`.
    fn parsed_count_characters_before_path(&self, parsed: &Parsed) -> i32;

    /// `Parsed::Length`: the length of the canonical spec that `parsed`
    /// describes.
    fn parsed_length(&self, parsed: &Parsed) -> i32;
}

/// Reborrows the optional charset converter for a shorter lifetime, so that it
/// can be passed to several calls.
fn reborrow_converter<'a>(
    converter: &'a mut Option<&mut dyn CharsetConverter>,
) -> Option<&'a mut dyn CharsetConverter> {
    match converter {
        Some(inner) => {
            let reborrowed: &'a mut dyn CharsetConverter = &mut **inner;
            Some(reborrowed)
        }
        None => None,
    }
}

/// Converts an offset or a length to the `int` of a `Component`.
fn to_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Converts an offset of a `Component` to a length. A negative value is 0.
fn usize_of(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// `MakeRange`: the component from `begin` to `end`.
fn make_range(begin: usize, end: usize) -> Component {
    Component::new(to_i32(begin), to_i32(end.saturating_sub(begin)))
}

/// `IsAsciiAlpha` on a code unit.
fn is_ascii_alpha(code: u32) -> bool {
    matches!(code, 0x41..=0x5a | 0x61..=0x7a)
}

/// `AreSchemesEqual`: whether the canonical scheme `base` is the scheme `cmp`,
/// which is not canonical yet.
fn are_schemes_equal<T: CanonChar>(base: &[u8], cmp: &[T]) -> bool {
    if base.len() != cmp.len() {
        return false;
    }
    base.iter().zip(cmp.iter()).all(|(&b, &c)| {
        let Ok(unit) = u16::try_from(c.code()) else {
            return false;
        };
        canonical_scheme_char(unit) == b
    })
}

/// `IsValidScheme`: whether `scheme` is a valid scheme, from the WHATWG scheme
/// states. An empty scheme is not valid.
fn is_valid_scheme<T: CanonChar>(scheme: &[T]) -> bool {
    let Some(&first) = scheme.first() else {
        return false;
    };
    // The first character must be an ASCII letter.
    if !is_ascii_alpha(first.code()) {
        return false;
    }
    // The rest must be a canonical scheme character.
    scheme
        .iter()
        .skip(1)
        .all(|&unit| match u16::try_from(unit.code()) {
            Ok(code) => canonical_scheme_char(code) != 0,
            Err(_) => false,
        })
}

/// `IsRelativeUrl`: whether `fragment`, which is a URL that is resolved against
/// `base`, is a relative URL. Sets `is_relative`, and `relative_component` to
/// the relative part. Returns false when the relative URL is not allowed for
/// the base.
pub fn is_relative_url<T: CanonChar, D: ParseDeps>(
    deps: &D,
    base: &[u8],
    base_parsed: &Parsed,
    input_url: &[T],
    is_base_hierarchical: bool,
    is_relative: &mut bool,
    relative_component: &mut Component,
) -> bool {
    // So that the default is "not relative".
    *is_relative = false;

    // Trim whitespace, and take the part that is left.
    let (begin, end) = trim_url(input_url, true);
    let url = input_url.get(begin..end).unwrap_or(&[]);
    if url.is_empty() {
        // Empty URLs are relative, but do nothing.
        if !is_base_hierarchical {
            // Relative URLs are not allowed if the base scheme does not support them.
            return false;
        }
        *relative_component = Component::new(to_i32(begin), 0);
        *is_relative = true;
        return true;
    }

    // See if there is a scheme. If not, the URL is relative. Even with a scheme,
    // the URL is not absolute: "http:foo.html" is relative with the path
    // "foo.html". An empty scheme is relative, as in ":foo", as IE treats it.
    let mut scheme = Component::default();
    let scheme_is_empty = !deps.extract_scheme(url, &mut scheme) || scheme.len == 0;
    if scheme_is_empty {
        let is_fragment = url.first().is_some_and(|&c| c.code() == u32::from(b'#'));
        if !is_fragment && !is_base_hierarchical {
            // Relative URLs are not allowed if the base scheme does not support them.
            return false;
        }
        *relative_component = make_range(begin, begin + url.len());
        *is_relative = true;
        return true;
    }

    // If the scheme is not valid, the URL is relative.
    let Some(url_scheme) = scheme.as_view_on(url) else {
        return false;
    };
    if !is_valid_scheme(url_scheme) {
        let is_fragment = url.first().is_some_and(|&c| c.code() == u32::from(b'#'));
        if !is_fragment && !is_base_hierarchical {
            // Relative URLs are not allowed if the base scheme does not support them.
            return false;
        }
        *relative_component = make_range(begin, begin + url.len());
        *is_relative = true;
        return true;
    }

    // If the base scheme is not standard, or the schemes differ, the URL is not
    // relative. URL Standard: "special, base is non-null, and base's scheme is
    // url's scheme".
    let same_standard_scheme = base_parsed
        .scheme
        .as_view_on(base)
        .is_some_and(|base_scheme| {
            is_standard(Some(base_scheme)) && are_schemes_equal(base_scheme, url_scheme)
        });
    if !same_standard_scheme {
        return true;
    }

    // When the scheme they share is not hierarchical, the incoming URL is
    // absolute: with the base "data:foo", "data:bar" is absolute.
    if !is_base_hierarchical {
        return true;
    }

    let colon_offset = scheme.end();

    // A filesystem URL is relative only without a scheme. There is no equivalent
    // of "http:index.html" for it.
    if compare_scheme_component(url, &scheme, "filesystem") {
        return true;
    }

    // ExtractScheme guarantees that the colon follows the scheme.
    let num_slashes =
        count_consecutive_slashes_or_backslashes(url, usize_of(colon_offset).saturating_add(1));
    if num_slashes == 0 || num_slashes == 1 {
        // No slashes is a relative path, as in "http:foo.html". One slash is an
        // absolute path, as in "http:/home/foo.html".
        *is_relative = true;
        *relative_component = make_range(begin + usize_of(colon_offset) + 1, begin + url.len());
        return true;
    }

    // Two or more slashes after the scheme make the URL absolute.
    true
}

/// `CopyToLastSlash`: copies `spec[begin..=last_slash]`, where `last_slash` is the
/// last slash or backslash before `end`. Copies nothing if there is none.
fn copy_to_last_slash(spec: &[u8], begin: usize, end: usize, output: &mut CanonOutput) {
    let mut last_slash = None;
    let mut i = end;
    while i > begin {
        i -= 1;
        if matches!(spec.get(i), Some(b'/') | Some(b'\\')) {
            last_slash = Some(i);
            break;
        }
    }
    let Some(last_slash) = last_slash else {
        // No slash.
        return;
    };
    for &unit in spec.get(begin..=last_slash).unwrap_or(&[]) {
        output.push_back(unit);
    }
}

/// `CopyOneComponent`: copies the component `source_component` of `source` to
/// the output, and sets `output_component` to where it went.
fn copy_one_component(
    source: &[u8],
    source_component: &Component,
    output: &mut CanonOutput,
    output_component: &mut Component,
) {
    if !source_component.is_valid() {
        // This component is not present.
        *output_component = Component::default();
        return;
    }
    let begin = output.length();
    output_component.begin = to_i32(begin);
    let source_end = usize_of(source_component.end());
    for &unit in source
        .get(usize_of(source_component.begin)..source_end)
        .unwrap_or(&[])
    {
        output.push_back(unit);
    }
    output_component.len = to_i32(output.length() - begin);
}

/// `DoResolveRelativePath`: resolves a relative URL that has a path, or only a
/// query or reference, on the same host as the base.
#[allow(clippy::too_many_arguments)]
fn do_resolve_relative_path<T: CanonChar, D: RelativeDeps>(
    deps: &D,
    base_url: &[u8],
    base_parsed: &Parsed,
    base_is_file: bool,
    relative_url: &[T],
    mut query_converter: Option<&mut dyn CharsetConverter>,
    canon_mode: CanonMode,
    output: &mut CanonOutput,
    out_parsed: &mut Parsed,
) -> bool {
    let mut success = true;

    // We know the authority did not change, so copy it, and everything up to the
    // path.
    let mut path = Component::default();
    let mut query = Component::default();
    let mut reference = Component::default();
    deps.parse_path_internal(
        relative_url,
        Component::new(0, to_i32(relative_url.len())),
        &mut path,
        &mut query,
        &mut reference,
    );

    // Append the base URL up to the beginning of its path.
    if base_parsed.path.is_empty() {
        // A non-special URL may have an empty path, as in "git://host" or
        // "git://host?q#r". The path is invalid, so copy up to where it would
        // begin, which is before any query or reference.
        let count = usize_of(deps.parsed_count_characters_before_path(base_parsed));
        output.append(base_url.get(..count).unwrap_or(base_url));
    } else if path.is_nonempty()
        && !base_parsed.host.is_valid()
        // A file URL, and a URL with an inner path, are excluded: only non-special
        // URLs are handled here.
        && !base_is_file
        && base_parsed.inner_parsed().is_none()
    {
        // The URL is a path-only non-special URL, as "git:/path", and its path is
        // being replaced. The scheme is all that is needed before the new path. As
        // "git:/.//a" has the path "//a", the base path begin cannot be used.
        let scheme_end = usize_of(base_parsed.scheme.end());
        output.append(base_url.get(..scheme_end).unwrap_or(base_url));
        output.push_back(b':');
    } else {
        // The path from `base_url` is copied unchanged, so any leading "/." before
        // the path begins must be kept.
        let path_begin = usize_of(base_parsed.path.begin);
        output.append(base_url.get(..path_begin).unwrap_or(base_url));
    }

    if path.is_nonempty() {
        // The path is replaced or modified.
        let mut true_path_begin = output.length();
        let base_path_begin = usize_of(base_parsed.path.begin);

        let first_is_slash = relative_url
            .get(usize_of(path.begin))
            .is_some_and(|&unit| is_slash_or_backslash(unit));
        if first_is_slash {
            // Easy case: the path is absolute on the server, so everything from the
            // path on is replaced.
            success &= canonicalize_path_special(
                path.as_view_on(relative_url),
                output,
                &mut out_parsed.path,
            );
        } else {
            // A relative path: keep the base path up to its last slash, and append
            // the new path. The path canonicalizer resolves ".." and ".".
            let path_begin_in_output = output.length();
            if base_parsed.path.is_empty() && !path.is_empty() {
                // Ensure a leading slash, so that "path" on "git://host" is
                // "git://host/path", not "git://hostpath".
                output.push_back(b'/');
            }
            copy_to_last_slash(
                base_url,
                base_path_begin,
                usize_of(base_parsed.path.end()),
                output,
            );
            success &= canonicalize_partial_path_internal(
                path.as_view_on(relative_url).unwrap_or(&[]),
                path_begin_in_output,
                canon_mode,
                output,
            );
            out_parsed.path = make_range(path_begin_in_output, output.length());
        }

        // Prepend "/." to a path that begins with "//", so that the path is not
        // read as a host. "/.//path" on "git:/" stays "git:/.//path".
        if !base_parsed.host.is_valid()
            && out_parsed.path.is_valid()
            && out_parsed
                .path
                .as_view_on(output.view())
                .is_some_and(|path_text| path_text.starts_with(b"//"))
        {
            let prior_output_length = output.length();
            output.insert(usize_of(out_parsed.path.begin), b"/.");
            // Adjust the path.
            let delta = to_i32(output.length() - prior_output_length);
            out_parsed.path.begin = out_parsed.path.begin.saturating_add(delta);
            true_path_begin = usize_of(out_parsed.path.begin);
        }

        // Finish with the query and the reference, which cannot fail.
        canonicalize_query(
            query.as_view_on(relative_url),
            reborrow_converter(&mut query_converter),
            output,
            &mut out_parsed.query,
        );
        canonicalize_ref(
            reference.as_view_on(relative_url),
            output,
            &mut out_parsed.r#ref,
        );

        // As in the C++ code, the path begins after the "/." that was inserted
        // above, which is therefore not part of the path.
        out_parsed.path = make_range(true_path_begin, usize_of(out_parsed.path.end()));
        return success;
    }

    // The path is unchanged: copy it.
    copy_one_component(base_url, &base_parsed.path, output, &mut out_parsed.path);

    if query.is_valid() {
        // Only the query is given: replace the query and the reference. A failure
        // in the reference is ignored.
        canonicalize_query(
            query.as_view_on(relative_url),
            reborrow_converter(&mut query_converter),
            output,
            &mut out_parsed.query,
        );
        canonicalize_ref(
            reference.as_view_on(relative_url),
            output,
            &mut out_parsed.r#ref,
        );
        return success;
    }

    // The query is unchanged. The component does not include the question mark,
    // so add it when there is a query.
    if base_parsed.query.is_valid() {
        output.push_back(b'?');
    }
    copy_one_component(base_url, &base_parsed.query, output, &mut out_parsed.query);

    if reference.is_valid() {
        // Only the reference is given: replace it. A failure is ignored.
        canonicalize_ref(
            reference.as_view_on(relative_url),
            output,
            &mut out_parsed.r#ref,
        );
        return success;
    }

    // The caller checks that some component is replaced, so this is not reached.
    success
}

/// The replacement of a non-special URL, for each unit type: `ReplaceNonSpecialUrl`
/// in C++, which is in `url_canon_non_special_url.cc` of `url-s1`.
pub trait ReplaceNonSpecialUnit: CanonChar {
    fn replace_non_special<'a, D: OtherCanonicalizers>(
        deps: &D,
        base: &'a [u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'a, Self>,
        query_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool;
}

impl ReplaceNonSpecialUnit for u8 {
    fn replace_non_special<'a, D: OtherCanonicalizers>(
        deps: &D,
        base: &'a [u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'a, u8>,
        query_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        replace_non_special_url(
            deps,
            base,
            base_parsed,
            replacements,
            query_converter,
            output,
            new_parsed,
        )
    }
}

impl ReplaceNonSpecialUnit for u16 {
    fn replace_non_special<'a, D: OtherCanonicalizers>(
        deps: &D,
        base: &'a [u8],
        base_parsed: &Parsed,
        replacements: &Replacements<'a, u16>,
        query_converter: Option<&mut dyn CharsetConverter>,
        output: &mut CanonOutput,
        new_parsed: &mut Parsed,
    ) -> bool {
        // `replace_non_special_url_utf16` takes the replacements with their own
        // lifetime, so the base is shared with it.
        replace_non_special_url_utf16(
            deps,
            base,
            base_parsed,
            replacements,
            query_converter,
            output,
            new_parsed,
        )
    }
}

/// `DoResolveRelativeHost`: resolves a relative URL that starts with two or
/// more slashes, which names a new host.
#[allow(clippy::too_many_arguments)]
fn do_resolve_relative_host<
    T: CanonChar + ReplaceNonSpecialUnit + ReplaceStandardUnit,
    D: RelativeDeps,
>(
    idna: &dyn Idna,
    deps: &D,
    base_url: &[u8],
    base_parsed: &Parsed,
    relative_url: &[T],
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_parsed: &mut Parsed,
) -> bool {
    let base_scheme = base_parsed.scheme.as_view_on(base_url);
    let standard_scheme_type =
        base_scheme.and_then(|scheme| get_standard_scheme_type(Some(scheme)));
    let is_standard_scheme = standard_scheme_type.is_some();
    let scheme_type = standard_scheme_type.unwrap_or(SchemeType::WithHostPortAndUserInformation);

    // Parse the relative URL as if it followed a scheme.
    let mut relative_parsed = Parsed::default();
    if !is_standard_scheme {
        deps.parse_after_non_special_scheme(relative_url, 0, &mut relative_parsed);
    } else {
        deps.parse_after_special_scheme(relative_url, 0, &mut relative_parsed);
    }

    // Replace the parts of the old URL with the new ones.
    let mut replacements = Replacements::new(relative_url, &Parsed::default());
    replacements.set_username(relative_url, relative_parsed.username);
    replacements.set_password(relative_url, relative_parsed.password);
    replacements.set_host(relative_url, relative_parsed.host);
    replacements.set_port(relative_url, relative_parsed.port);
    replacements.set_path(relative_url, relative_parsed.path);
    replacements.set_query(relative_url, relative_parsed.query);
    replacements.set_ref(relative_url, relative_parsed.r#ref);

    if !is_standard_scheme {
        return T::replace_non_special(
            deps,
            base_url,
            base_parsed,
            &replacements,
            query_converter,
            output,
            out_parsed,
        );
    }
    replace_standard_url(
        idna,
        deps,
        base_url,
        base_parsed,
        &replacements,
        scheme_type,
        query_converter,
        output,
        out_parsed,
    )
}

/// `DoResolveAbsoluteFile`: resolves a relative URL that is an absolute file URL.
fn do_resolve_absolute_file<T: CanonChar, D: RelativeDeps>(
    deps: &D,
    relative_url: &[T],
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_parsed: &mut Parsed,
) -> bool {
    // The file URL parser uses the same logic to decide that the file is absolute,
    // so it does not look for a scheme.
    let parsed = parse_file_url(deps, relative_url);
    canonicalize_file_url(
        deps,
        relative_url,
        &parsed,
        query_converter,
        output,
        out_parsed,
    )
}

/// `DoResolveRelativeUrl`: resolves `relative_url`, whose relative part is
/// `relative_component`, against the base URL.
#[allow(clippy::too_many_arguments)]
fn do_resolve_relative_url<
    T: CanonChar + ReplaceNonSpecialUnit + ReplaceStandardUnit,
    D: RelativeDeps,
>(
    idna: &dyn Idna,
    deps: &D,
    base_url: &[u8],
    base_parsed: &Parsed,
    base_is_file: bool,
    relative_url: &[T],
    relative_component: &Component,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_parsed: &mut Parsed,
) -> bool {
    // The base is the starting point of the output. Whitespace was removed from
    // the relative URL, so carry over its potentially dangling markup flag.
    let potentially_dangling_markup = out_parsed.potentially_dangling_markup;
    *out_parsed = base_parsed.clone();
    if potentially_dangling_markup {
        out_parsed.potentially_dangling_markup = true;
    }

    if base_parsed.scheme.is_empty() {
        // Resolving a relative URL against a base that is not a URL gives the base.
        let base_len = usize_of(deps.parsed_length(base_parsed));
        output.append(base_url.get(..base_len).unwrap_or(base_url));
        return false;
    }

    if relative_component.is_empty() {
        // An empty relative URL leaves the base unchanged, except for the reference.
        let ref_len_plus_one = base_parsed.r#ref.len.saturating_add(1);
        let base_len = usize_of(deps.parsed_length(base_parsed))
            .saturating_sub(usize::try_from(ref_len_plus_one).unwrap_or(0));
        out_parsed.r#ref = Component::default();
        output.append(base_url.get(..base_len).unwrap_or(base_url));
        return true;
    }

    let relative_url_view = relative_component.as_view_on(relative_url).unwrap_or(&[]);
    let num_slashes = count_consecutive_slashes_or_backslashes(relative_url_view, 0);

    // Other platforms need explicit handling for file URLs with several slashes.
    // The generic scheme parsing always extracts a host, but a file URL has a host
    // only with exactly two slashes. So the file URL parser handles them.
    if base_is_file && num_slashes >= 2 {
        return do_resolve_absolute_file(
            deps,
            relative_url_view,
            query_converter,
            output,
            out_parsed,
        );
    }

    // Any other double slash means the URL is relative to the scheme.
    if num_slashes >= 2 {
        return do_resolve_relative_host(
            idna,
            deps,
            base_url,
            base_parsed,
            relative_url_view,
            query_converter,
            output,
            out_parsed,
        );
    }

    // The URL is on the same host as the base.
    do_resolve_relative_path(
        deps,
        base_url,
        base_parsed,
        base_is_file,
        relative_url_view,
        query_converter,
        // The C++ code has a note for non-special URLs (crbug.com/40063064).
        CanonMode::SpecialUrl,
        output,
        out_parsed,
    )
}

/// `ResolveRelativeUrl`: resolves the relative URL `relative_url`, whose relative
/// part is `relative_component`, against the base URL `base_url`, and writes the
/// result to `output`. Returns whether the input was valid.
#[allow(clippy::too_many_arguments)]
pub fn resolve_relative_url<
    T: CanonChar + ReplaceNonSpecialUnit + ReplaceStandardUnit,
    D: RelativeDeps,
>(
    idna: &dyn Idna,
    deps: &D,
    base_url: &[u8],
    base_parsed: &Parsed,
    base_is_file: bool,
    relative_url: &[T],
    relative_component: &Component,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    out_parsed: &mut Parsed,
) -> bool {
    do_resolve_relative_url(
        idna,
        deps,
        base_url,
        base_parsed,
        base_is_file,
        relative_url,
        relative_component,
        query_converter,
        output,
        out_parsed,
    )
}
