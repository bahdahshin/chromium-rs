// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalization of `filesystem:` URLs: `url/url_canon_filesystemurl.cc`.
//!
//! The path of the outer URL, and the inner URL, are canonicalized by the
//! functions that the caller supplies through [`OtherCanonicalizers`]. See the
//! `canonicalizers` module.

use url_4::scheme_registry::get_standard_scheme_type;
use url_4::url_constants::FILE_SCHEME;
use url_4::url_util_internal::compare_scheme_component;

use crate::canon_internal::CanonChar;
use crate::canonicalizers::OtherCanonicalizers;
use crate::parsed::offset_of;
use crate::parsed::ComponentExt;
use crate::parsed::Parsed;
use crate::url_canon::reborrow_converter;
use crate::url_canon::setup_override_components;
use crate::url_canon::setup_utf16_override_components;
use crate::url_canon::CanonOutput;
use crate::url_canon::CanonOutputT;
use crate::url_canon::CharsetConverter;
use crate::url_canon::Replacements;
use crate::url_canon::SchemeType;
use crate::url_canon_etc::canonicalize_ref;
use crate::url_canon_query::canonicalize_query;

/// `DoCanonicalizeFileSystemUrl`: canonicalizes the filesystem URL that
/// `source` describes. `spec` is the text that the inner URL's components index
/// into.
fn do_canonicalize_file_system_url<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    spec: &[T],
    source: &Replacements<'_, T>,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // A filesystem URL uses only the scheme, path, query and ref.
    new_parsed.username.reset();
    new_parsed.password.reset();
    new_parsed.host.reset();
    new_parsed.port.reset();

    // The scheme is known, so it is written without the general scheme code.
    new_parsed.scheme.begin = offset_of(output.length());
    output.append(b"filesystem:");
    new_parsed.scheme.len = 10;

    let Some(inner_parsed) = source
        .components()
        .inner_parsed()
        .filter(|inner| inner.scheme.is_valid())
    else {
        return false;
    };

    let mut success = true;
    let mut new_inner_parsed = Parsed::default();
    let mut charset_converter = charset_converter;

    if compare_scheme_component(spec, &inner_parsed.scheme, FILE_SCHEME) {
        new_inner_parsed.scheme.begin = offset_of(output.length());
        output.append(b"file://");
        new_inner_parsed.scheme.len = 4;
        success &= deps.canonicalize_path_special(
            inner_parsed.path.maybe_as_view_on(spec),
            output,
            &mut new_inner_parsed.path,
        );
    } else if let Some(scheme_type) = get_standard_scheme_type(Some(&T::to_text_lossy(
        inner_parsed.scheme.as_view_on(spec).unwrap_or(&[]),
    ))) {
        let mut inner_scheme_type = scheme_type;
        if inner_scheme_type == SchemeType::WithHostPortAndUserInformation {
            // The user information is stripped from the inner URL.
            inner_scheme_type = SchemeType::WithHostAndPort;
        }
        success = deps.canonicalize_standard_url(
            spec,
            inner_parsed,
            inner_scheme_type,
            reborrow_converter(&mut charset_converter),
            output,
            &mut new_inner_parsed,
        );
    } else {
        // The inner URL is not one that a filesystem URL can have.
        return false;
    }

    // The filesystem type must be more than a leading slash to be valid.
    success &= new_inner_parsed.path.len > 1;
    success &= deps.canonicalize_path_special(source.maybe_path(), output, &mut new_parsed.path);

    // A failure in the query or ref is ignored, as the URL can still be loaded.
    canonicalize_query(
        source.maybe_query(),
        reborrow_converter(&mut charset_converter),
        output,
        &mut new_parsed.query,
    );
    canonicalize_ref(source.maybe_ref(), output, &mut new_parsed.r#ref);

    if success {
        new_parsed.set_inner_parsed(new_inner_parsed);
    }
    success
}

/// `CanonicalizeFileSystemUrl`: canonicalizes the filesystem URL `spec`, whose
/// components are `parsed`.
pub fn canonicalize_file_system_url<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    spec: &[T],
    parsed: &Parsed,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    do_canonicalize_file_system_url(
        deps,
        spec,
        &Replacements::new(spec, parsed),
        charset_converter,
        output,
        new_parsed,
    )
}

/// `ReplaceFileSystemUrl` for 8-bit replacements.
pub fn replace_file_system_url<'a, C: OtherCanonicalizers>(
    deps: &C,
    base: &'a [u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'a, u8>,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let overridden = setup_override_components(replacements, base, base_parsed);
    do_canonicalize_file_system_url(
        deps,
        base,
        &overridden,
        charset_converter,
        output,
        new_parsed,
    )
}

/// `ReplaceFileSystemUrl` for UTF-16 replacements. As in the C++ code, the
/// result of converting their text to UTF-8 is not checked.
pub fn replace_file_system_url_utf16<C: OtherCanonicalizers>(
    deps: &C,
    base: &[u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'_, u16>,
    charset_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let mut utf8 = CanonOutputT::new_raw(1024);
    let (_setup_ok, overridden) =
        setup_utf16_override_components(replacements, &mut utf8, base, base_parsed);
    do_canonicalize_file_system_url(
        deps,
        base,
        &overridden,
        charset_converter,
        output,
        new_parsed,
    )
}
