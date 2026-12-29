// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalizes "standard" URLs, which have an authority with a host name:
//! `url/url_canon_stdurl.cc`.
//!
//! `CanonicalizePath` (`url/url_canon_path.cc`) and the host canonicalizers of
//! `url_canon_host.cc` are reached through the `deps` and `idna` arguments, as
//! the other functions that need them are.

use url_4::component::Component;
use url_4::url_parse_internal::UrlUnit;
use url_s1::canonicalizers::OtherCanonicalizers;
use url_s1::parsed::ComponentExt;
use url_s1::parsed::Parsed;
use url_s1::parsed::PORT_UNSPECIFIED;
use url_s1::url_canon::CanonOutput;
use url_s1::url_canon::CharsetConverter;
use url_s1::url_canon::Replacements;
use url_s1::url_canon::SchemeType;
use url_s1::url_canon_etc::canonicalize_port;
use url_s1::url_canon_etc::canonicalize_ref;
use url_s1::url_canon_etc::canonicalize_scheme;
use url_s1::url_canon_etc::canonicalize_user_info;
use url_s1::url_canon_query::canonicalize_query;
use url_s2::url_canon_internal::setup_override_components;
use url_s2::url_canon_internal::setup_utf16_override_components;

use third_party_api::icu::Idna;

use crate::url_canon_host::canonicalize_special_host;
use crate::url_canon_host::HostUnit;

/// `DefaultPortForScheme`: the default port of a standard scheme, or
/// `PORT_UNSPECIFIED` for an unknown scheme. The match is case-sensitive, as in
/// C++.
pub fn default_port_for_scheme<T: UrlUnit>(scheme: &[T]) -> i32 {
    let is = |name: &str| {
        scheme.len() == name.len()
            && scheme
                .iter()
                .zip(name.bytes())
                .all(|(unit, byte)| unit.code() == u32::from(byte))
    };
    if is("http") {
        80
    } else if is("https") {
        443
    } else if is("ftp") {
        21
    } else if is("wss") {
        443
    } else if is("ws") {
        80
    } else {
        PORT_UNSPECIFIED
    }
}

/// `DoCanonicalizeStandardUrl`: canonicalizes the URL that `source` describes.
#[allow(clippy::too_many_arguments)]
fn do_canonicalize_standard_url<D: OtherCanonicalizers, T: HostUnit>(
    idna: &dyn Idna,
    deps: &D,
    source: &Replacements<'_, T>,
    scheme_type: SchemeType,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let parsed = source.components();
    debug_assert!(!parsed.has_opaque_path);

    // Scheme: this appends the colon.
    let mut success = canonicalize_scheme(source.maybe_scheme(), output, &mut new_parsed.scheme);

    let scheme_supports_user_info = scheme_type == SchemeType::WithHostPortAndUserInformation;
    let scheme_supports_ports = scheme_type == SchemeType::WithHostPortAndUserInformation
        || scheme_type == SchemeType::WithHostAndPort;

    // Authority: username, password, host and port.
    let have_authority;
    if (scheme_supports_user_info && (parsed.username.is_valid() || parsed.password.is_valid()))
        || parsed.host.is_nonempty()
        || (scheme_supports_ports && parsed.port.is_valid())
    {
        have_authority = true;
        // Only write the authority separators when there is a scheme.
        if parsed.scheme.is_valid() {
            output.push_back(b'/');
            output.push_back(b'/');
        }

        // User info: the canonicalizer writes the ':' and the '@'.
        if scheme_supports_user_info {
            success &= canonicalize_user_info(
                source.maybe_username(),
                source.maybe_password(),
                output,
                &mut new_parsed.username,
                &mut new_parsed.password,
            );
        } else {
            new_parsed.username.reset();
            new_parsed.password.reset();
        }

        success &= canonicalize_special_host(
            idna,
            source.spec_until_host_or_empty(),
            &parsed.host,
            output,
            &mut new_parsed.host,
        );
        // A standard URL must have a host.
        if parsed.host.is_empty() {
            success = false;
        }

        // Port: the canonicalizer writes the ':'.
        if scheme_supports_ports {
            let scheme_view = new_parsed.scheme.as_view_on(output.view()).unwrap_or(&[]);
            let default_port = default_port_for_scheme(scheme_view);
            success &= canonicalize_port(
                source.maybe_port(),
                default_port,
                output,
                &mut new_parsed.port,
            );
        } else {
            new_parsed.port.reset();
        }
    } else {
        // No authority: clear the components.
        have_authority = false;
        new_parsed.host.reset();
        new_parsed.username.reset();
        new_parsed.password.reset();
        new_parsed.port.reset();
        // A standard URL must have an authority.
        success = false;
    }

    // Path.
    if parsed.path.is_valid() {
        success &=
            deps.canonicalize_path_special(source.maybe_path(), output, &mut new_parsed.path);
    } else if have_authority || parsed.query.is_valid() || parsed.r#ref.is_valid() {
        // An empty path is made up when there is an authority, or something
        // after the path. An empty path is only allowed when nothing else is.
        new_parsed.path = Component::new(to_i32(output.length()), 1);
        output.push_back(b'/');
    } else {
        // No path at all.
        new_parsed.path.reset();
    }

    // Query.
    canonicalize_query(
        source.maybe_query(),
        query_converter,
        output,
        &mut new_parsed.query,
    );

    // Ref: a failure is ignored, since the page can still be loaded.
    canonicalize_ref(source.maybe_ref(), output, &mut new_parsed.r#ref);

    // The flag for potentially dangling markup is kept.
    if parsed.potentially_dangling_markup {
        new_parsed.potentially_dangling_markup = true;
    }

    success
}

/// `int` for a position or a length.
fn to_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// `CanonicalizeStandardUrl`: canonicalizes `spec`, whose components are
/// `parsed`, into `output`. The components of the result are in `new_parsed`.
#[allow(clippy::too_many_arguments)]
pub fn canonicalize_standard_url<D: OtherCanonicalizers, T: HostUnit>(
    idna: &dyn Idna,
    deps: &D,
    spec: &[T],
    parsed: &Parsed,
    scheme_type: SchemeType,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    do_canonicalize_standard_url(
        idna,
        deps,
        &Replacements::new(spec, parsed),
        scheme_type,
        query_converter,
        output,
        new_parsed,
    )
}

/// The narrow and wide replacements of `ReplaceStandardUrl`. Wide replacements
/// are first turned into UTF-8, so that one code path serves both.
pub trait ReplaceStandardUnit: HostUnit {
    /// Applies `replacements` to `overridden`, which starts as the base URL.
    /// `utf8_buffer` holds the UTF-8 text of wide replacements.
    fn setup_overrides<'a>(
        replacements: &Replacements<'a, Self>,
        utf8_buffer: &'a mut CanonOutput,
        overridden: &mut Replacements<'a, u8>,
    ) -> bool;
}

impl ReplaceStandardUnit for u8 {
    fn setup_overrides<'a>(
        replacements: &Replacements<'a, u8>,
        _utf8_buffer: &'a mut CanonOutput,
        overridden: &mut Replacements<'a, u8>,
    ) -> bool {
        setup_override_components(replacements, overridden);
        true
    }
}

impl ReplaceStandardUnit for u16 {
    fn setup_overrides<'a>(
        replacements: &Replacements<'a, u16>,
        utf8_buffer: &'a mut CanonOutput,
        overridden: &mut Replacements<'a, u8>,
    ) -> bool {
        setup_utf16_override_components(replacements, utf8_buffer, overridden)
    }
}

/// `ReplaceStandardUrl`: canonicalizes `base` with the `replacements` applied.
///
/// This canonicalizes everything again, as the C++ function does, so that an
/// overridden component is checked in its new place.
#[allow(clippy::too_many_arguments)]
pub fn replace_standard_url<D: OtherCanonicalizers, T: ReplaceStandardUnit>(
    idna: &dyn Idna,
    deps: &D,
    base: &[u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'_, T>,
    scheme_type: SchemeType,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let mut utf8 = CanonOutput::new();
    let mut overridden = Replacements::new(base, base_parsed);
    T::setup_overrides(replacements, &mut utf8, &mut overridden);
    do_canonicalize_standard_url(
        idna,
        deps,
        &overridden,
        scheme_type,
        query_converter,
        output,
        new_parsed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ports() {
        assert_eq!(default_port_for_scheme(b"http"), 80);
        assert_eq!(default_port_for_scheme(b"https"), 443);
        assert_eq!(default_port_for_scheme(b"ftp"), 21);
        assert_eq!(default_port_for_scheme(b"wss"), 443);
        assert_eq!(default_port_for_scheme(b"ws"), 80);
        assert_eq!(default_port_for_scheme(b"HTTP"), PORT_UNSPECIFIED);
        assert_eq!(default_port_for_scheme(b"file"), PORT_UNSPECIFIED);
        let wide: Vec<u16> = "https".encode_utf16().collect();
        assert_eq!(default_port_for_scheme(&wide), 443);
    }
}
