// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalization of non-special URLs: `url/url_canon_non_special_url.cc`.
//!
//! The host and the path are canonicalized by the functions that the caller
//! supplies through [`OtherCanonicalizers`]. See the `canonicalizers` module.

use crate::canon_internal::CanonChar;
use crate::canonicalizers::OtherCanonicalizers;
use crate::parsed::offset_of;
use crate::parsed::ComponentExt;
use crate::parsed::Parsed;
use crate::parsed::PORT_UNSPECIFIED;
use crate::url_canon::setup_override_components;
use crate::url_canon::setup_utf16_override_components;
use crate::url_canon::CanonMode;
use crate::url_canon::CanonOutput;
use crate::url_canon::CanonOutputT;
use crate::url_canon::CharsetConverter;
use crate::url_canon::Replacements;
use crate::url_canon_etc::canonicalize_port;
use crate::url_canon_etc::canonicalize_ref;
use crate::url_canon_etc::canonicalize_scheme;
use crate::url_canon_etc::canonicalize_user_info;
use crate::url_canon_pathurl::canonicalize_path_url;
use crate::url_canon_pathurl::replace_path_url;
use crate::url_canon_pathurl::replace_path_url_utf16;
use crate::url_canon_query::canonicalize_query;

/// `DoCanonicalizeNonSpecialUrl`: canonicalizes a non-special URL that is not
/// a path URL, from `source`.
fn do_canonicalize_non_special_url<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    source: &Replacements<'_, T>,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // Scheme: this writes the colon too.
    let mut success = canonicalize_scheme(source.maybe_scheme(), output, &mut new_parsed.scheme);

    let parsed = source.components().clone();
    let have_authority = parsed.username.is_valid()
        || parsed.password.is_valid()
        || parsed.host.is_valid()
        || parsed.port.is_valid();

    // Examples of non-special URLs and what they mean:
    //   "git:/a"   no authority, valid
    //   "git://@/" an empty user with no host, invalid
    //   "git:///"  an empty host, valid
    if have_authority {
        // The authority separators are written only when there is a scheme.
        if parsed.scheme.is_valid() {
            output.push_back(b'/');
            output.push_back(b'/');
        }

        // Username and password, which need a host.
        if parsed.host.is_nonempty() {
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

        // Host
        if parsed.host.is_valid() {
            success &= deps.canonicalize_non_special_host(
                source.spec_until_host_or_empty(),
                &parsed.host,
                output,
                &mut new_parsed.host,
            );
        } else {
            new_parsed.host.reset();
            // A URL with an authority but no valid host is invalid, as in
            // "git://@/".
            success = false;
        }

        // Port, which needs a host.
        if parsed.host.is_nonempty() {
            success &= canonicalize_port(
                source.maybe_port(),
                PORT_UNSPECIFIED,
                output,
                &mut new_parsed.port,
            );
        } else {
            new_parsed.port.reset();
        }
    } else {
        // No authority: clear the components.
        new_parsed.host.reset();
        new_parsed.username.reset();
        new_parsed.password.reset();
        new_parsed.port.reset();
    }

    // Path
    if parsed.path.is_valid() {
        if !parsed.host.is_valid() && parsed.path.is_empty() {
            // A path-only URL cannot have its path erased: "git:/a" with an
            // empty pathname keeps the slash, as the URL Standard requires.
            new_parsed.path.begin = offset_of(output.length());
            output.push_back(b'/');
            new_parsed.path.len = offset_of(output.length()) - new_parsed.path.begin;
        } else {
            success &= deps.canonicalize_path(
                source.maybe_path(),
                CanonMode::NonSpecialUrl,
                output,
                &mut new_parsed.path,
            );
            if !parsed.host.is_valid()
                && new_parsed.path.is_valid()
                && new_parsed
                    .path
                    .as_view_on(output.view())
                    .is_some_and(|path| path.starts_with(b"//"))
            {
                // A path that starts with "//" would read as a host, so "/." is
                // put in front of it. The path length is only known now, so the
                // new path is post-processed here. This is rare.
                let prior_output_length = output.length();
                output.insert(usize::try_from(new_parsed.path.begin).unwrap_or(0), b"/.");
                // Adjust the path.
                new_parsed.path.begin +=
                    offset_of(output.length()) - offset_of(prior_output_length);
            }
        }
    } else {
        new_parsed.path.reset();
    }

    // Query
    canonicalize_query(
        source.maybe_query(),
        query_converter,
        output,
        &mut new_parsed.query,
    );

    // Ref: a failure here is ignored, since the page can still be loaded.
    canonicalize_ref(source.maybe_ref(), output, &mut new_parsed.r#ref);

    // Carry over the flag for potentially dangling markup.
    if parsed.potentially_dangling_markup {
        new_parsed.potentially_dangling_markup = true;
    }
    success
}

/// `CanonicalizeNonSpecialUrl`: canonicalizes the non-special URL `spec`, whose
/// components are `parsed`. A URL with an opaque path is canonicalized as a
/// path URL.
pub fn canonicalize_non_special_url<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    spec: &[T],
    parsed: &Parsed,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // Carry over the flag.
    new_parsed.has_opaque_path = parsed.has_opaque_path;
    if parsed.has_opaque_path {
        return canonicalize_path_url(spec, parsed, output, new_parsed);
    }
    do_canonicalize_non_special_url(
        deps,
        &Replacements::new(spec, parsed),
        query_converter,
        output,
        new_parsed,
    )
}

/// `ReplaceNonSpecialUrl` for 8-bit replacements.
pub fn replace_non_special_url<'a, C: OtherCanonicalizers>(
    deps: &C,
    base: &'a [u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'a, u8>,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // Carry over the flag.
    new_parsed.has_opaque_path = base_parsed.has_opaque_path;
    if base_parsed.has_opaque_path {
        return replace_path_url(base, base_parsed, replacements, output, new_parsed);
    }
    let overridden = setup_override_components(replacements, base, base_parsed);
    do_canonicalize_non_special_url(deps, &overridden, query_converter, output, new_parsed)
}

/// `ReplaceNonSpecialUrl` for UTF-16 replacements.
pub fn replace_non_special_url_utf16<C: OtherCanonicalizers>(
    deps: &C,
    base: &[u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'_, u16>,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // Carry over the flag.
    new_parsed.has_opaque_path = base_parsed.has_opaque_path;
    if base_parsed.has_opaque_path {
        return replace_path_url_utf16(base, base_parsed, replacements, output, new_parsed);
    }
    let mut utf8 = CanonOutputT::new_raw(1024);
    let (_setup_ok, overridden) =
        setup_utf16_override_components(replacements, &mut utf8, base, base_parsed);
    do_canonicalize_non_special_url(deps, &overridden, query_converter, output, new_parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_4::component::Component;

    /// A stand-in for the other canonicalizers. A path gets a leading slash
    /// when it has none, and is then copied. A host is copied as it is.
    struct Copying;

    impl OtherCanonicalizers for Copying {
        fn canonicalize_path<T: CanonChar>(
            &self,
            path: Option<&[T]>,
            _canon_mode: CanonMode,
            output: &mut CanonOutput,
            out_path: &mut Component,
        ) -> bool {
            out_path.begin = offset_of(output.length());
            let text = path.unwrap_or(&[]);
            if text.first().map(|unit| unit.code()) != Some(u32::from(b'/')) {
                output.push_back(b'/');
            }
            for unit in text {
                output.push_back(unit.code() as u8);
            }
            out_path.len = offset_of(output.length()) - out_path.begin;
            true
        }

        fn canonicalize_file_host<T: CanonChar>(
            &self,
            spec: &[T],
            host: &Component,
            output: &mut CanonOutput,
            out_host: &mut Component,
        ) -> bool {
            self.canonicalize_non_special_host(spec, host, output, out_host)
        }

        fn canonicalize_non_special_host<T: CanonChar>(
            &self,
            spec: &[T],
            host: &Component,
            output: &mut CanonOutput,
            out_host: &mut Component,
        ) -> bool {
            out_host.begin = offset_of(output.length());
            if let Some(text) = host.as_view_on(spec) {
                for unit in text {
                    output.push_back(unit.code() as u8);
                }
            }
            out_host.len = offset_of(output.length()) - out_host.begin;
            true
        }

        fn canonicalize_standard_url<T: CanonChar>(
            &self,
            _spec: &[T],
            _parsed: &Parsed,
            _scheme_type: crate::url_canon::SchemeType,
            _query_converter: Option<&mut dyn CharsetConverter>,
            _output: &mut CanonOutput,
            _new_parsed: &mut Parsed,
        ) -> bool {
            false
        }
    }

    #[test]
    fn authority_and_path_are_copied() {
        let spec = b"git://host/a?q";
        let input = Parsed {
            scheme: Component::new(0, 3),
            host: Component::new(6, 4),
            path: Component::new(10, 2),
            query: Component::new(13, 1),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        let ok =
            canonicalize_non_special_url(&Copying, &spec[..], &input, None, &mut out, &mut parsed);
        assert!(ok);
        assert_eq!(b"git://host/a?q", out.view());
        assert_eq!(Component::new(6, 4), parsed.host);
    }

    #[test]
    fn empty_host_with_authority_is_valid() {
        let spec = b"git:///";
        let input = Parsed {
            scheme: Component::new(0, 3),
            host: Component::new(6, 0),
            path: Component::new(6, 1),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        let ok =
            canonicalize_non_special_url(&Copying, &spec[..], &input, None, &mut out, &mut parsed);
        assert!(ok);
        assert_eq!(b"git:///", out.view());
    }

    #[test]
    fn path_starting_with_two_slashes_gets_a_dot() {
        let spec = b"git:/.//a";
        let input = Parsed {
            scheme: Component::new(0, 3),
            path: Component::new(4, 5),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        canonicalize_non_special_url(&Copying, &spec[..], &input, None, &mut out, &mut parsed);
        assert_eq!(b"git:/.//a", out.view());
        assert_eq!(Component::new(4, 5), parsed.path);
    }

    #[test]
    fn host_without_path_slash_is_kept_for_path_only_url() {
        let spec = b"git:";
        let input = Parsed {
            scheme: Component::new(0, 3),
            path: Component::new(4, 0),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        let ok =
            canonicalize_non_special_url(&Copying, &spec[..], &input, None, &mut out, &mut parsed);
        assert!(ok);
        assert_eq!(b"git:/", out.view());
    }

    #[test]
    fn opaque_path_is_canonicalized_as_path_url() {
        let spec = b"about:blank";
        let input = Parsed {
            scheme: Component::new(0, 5),
            path: Component::new(6, 5),
            has_opaque_path: true,
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        canonicalize_non_special_url(&Copying, &spec[..], &input, None, &mut out, &mut parsed);
        assert!(parsed.has_opaque_path);
        assert_eq!(b"about:blank", out.view());
    }
}
