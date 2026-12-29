// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Canonicalization of `file:` URLs: `url/url_canon_fileurl.cc`.
//!
//! The path and host are canonicalized by the functions that the caller
//! supplies through [`OtherCanonicalizers`]. See the `canonicalizers` module.

use url_4::component::Component;
use url_4::url_parse_internal::UrlUnit;

use crate::canon_internal::CanonChar;
use crate::canonicalizers::OtherCanonicalizers;
use crate::parsed::offset_of;
use crate::parsed::ComponentExt;
use crate::parsed::Parsed;
use crate::url_canon::setup_override_components;
use crate::url_canon::setup_utf16_override_components;
use crate::url_canon::CanonOutput;
use crate::url_canon::CanonOutputT;
use crate::url_canon::CharsetConverter;
use crate::url_canon::Replacements;
use crate::url_canon_etc::canonicalize_ref;
use crate::url_canon_query::canonicalize_query;
use crate::url_file::does_contain_windows_drive_spec_until;

/// True when `host` is exactly `localhost`. Like the C++ `IsLocalhost`, the
/// comparison is case-sensitive.
pub fn is_localhost<T: UrlUnit>(host: Option<&[T]>) -> bool {
    let expected = b"localhost";
    host.is_some_and(|text| {
        text.len() == expected.len()
            && text
                .iter()
                .zip(expected)
                .all(|(unit, &byte)| unit.code() == u32::from(byte))
    })
}

/// `DoFindWindowsDriveLetter`: the offset of a drive letter at the start of the
/// path, or `None`. The part before the drive letter must canonicalize to `/`.
fn do_find_windows_drive_letter<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    path: Option<&[T]>,
) -> Option<usize> {
    let path = path?;
    // First find something that looks like a drive letter.
    let drive_letter_pos = does_contain_windows_drive_spec_until(path, 0, path.len())?;

    // Check that the path before the drive letter canonicalizes to "/".
    let sub_path = path.get(..drive_letter_pos);
    let mut output = CanonOutputT::new_raw(1024);
    let mut output_path = Component::default();
    let success = deps.canonicalize_path_special(sub_path, &mut output, &mut output_path);
    let begin = usize::try_from(output_path.begin).ok();
    let is_slash = begin.and_then(|at| output.at(at)) == Some(b'/');
    if !success || output_path.len != 1 || !is_slash {
        return None;
    }
    Some(drive_letter_pos)
}

/// `FindWindowsDriveLetter`: the offset of a drive letter that starts the path,
/// or `None` when there is none.
pub fn find_windows_drive_letter<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    path: Option<&[T]>,
) -> Option<usize> {
    do_find_windows_drive_letter(deps, path)
}

/// `FileDoDriveSpec`: copies a drive letter at the start of `path` as `/C:`,
/// with an uppercase letter. Returns the offset after the colon, or zero when
/// there is no drive letter. The C++ code runs this on Windows only, see
/// `do_file_canonicalize_path`.
pub(crate) fn file_do_drive_spec<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    path: &[T],
    output: &mut CanonOutput,
) -> usize {
    let Some(drive_letter_pos) = find_windows_drive_letter(deps, Some(path)) else {
        return 0;
    };
    // The drive letter and a valid separator (a colon or a pipe) are confirmed.
    output.push_back(b'/');
    // Normalize the letter to uppercase.
    let letter = path.get(drive_letter_pos).map_or(0, |unit| unit.code()) as u8;
    output.push_back(letter.to_ascii_uppercase());
    // Normalize the character after it to a colon.
    output.push_back(b':');
    drive_letter_pos + 2
}

/// `DoFileCanonicalizePath`: canonicalizes the path of a file URL. The drive
/// letter is copied first, on Windows. A missing path, or an empty one with no
/// drive letter, becomes `/`.
fn do_file_canonicalize_path<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    path: Option<&[T]>,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    // Copies and normalizes the "c:" at the beginning, if present. This is
    // only done on Windows, so on other systems there is never a drive here.
    out_path.begin = offset_of(output.length());
    let after_drive = match path {
        Some(text) if cfg!(windows) => file_do_drive_spec(deps, text, output),
        _ => 0,
    };

    // Copy the rest of the path, from the slash after the drive, or from the
    // first slash of the path.
    let mut success = true;
    if let Some(text) = path.filter(|text| after_drive < text.len()) {
        // The regular path canonicalizer does the rest. Its output component is
        // a throwaway: `out_path` is computed here, from the drive and the path.
        let rest = text.get(after_drive..).unwrap_or(&[]);
        let mut fake_output_path = Component::default();
        success = deps.canonicalize_path_special(Some(rest), output, &mut fake_output_path);
    } else if after_drive == 0 {
        // No path and no drive: canonicalize to a slash.
        output.push_back(b'/');
    }
    out_path.len = offset_of(output.length()) - out_path.begin;
    success
}

/// `FileCanonicalizePath`: canonicalizes a path for a file URL, appending it to
/// `output`, and sets `out_path` to it.
pub fn file_canonicalize_path<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    path: Option<&[T]>,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    do_file_canonicalize_path(deps, path, output, out_path)
}

/// `DoCanonicalizeFileUrl`: canonicalizes the file URL that `source` describes.
fn do_canonicalize_file_url<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    source: &Replacements<'_, T>,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    // Things that a file URL does not have.
    new_parsed.username = Component::default();
    new_parsed.password = Component::default();
    new_parsed.port = Component::default();

    // The scheme is known, so it is written without the general scheme code.
    new_parsed.scheme.begin = offset_of(output.length());
    output.append(b"file://");
    new_parsed.scheme.len = 4;

    // For "localhost" followed by a Windows drive letter, the host is dropped:
    // file://localhost/C:/hello.txt becomes file:///C:/hello.txt. This is done
    // on every platform, as the URL Standard says.
    let mut host_range = source.components().host;
    if is_localhost(source.maybe_host())
        && find_windows_drive_letter(deps, source.maybe_path()).is_some()
    {
        host_range.reset();
    }

    // The host is empty for most file URLs. For UNC paths it is present.
    let mut success = deps.canonicalize_file_host(
        source.spec_until_host_or_empty(),
        &host_range,
        output,
        &mut new_parsed.host,
    );
    success &= do_file_canonicalize_path(deps, source.maybe_path(), output, &mut new_parsed.path);
    canonicalize_query(
        source.maybe_query(),
        query_converter,
        output,
        &mut new_parsed.query,
    );
    canonicalize_ref(source.maybe_ref(), output, &mut new_parsed.r#ref);
    success
}

/// `CanonicalizeFileUrl`: canonicalizes the file URL `spec`, whose components
/// are `parsed`.
pub fn canonicalize_file_url<T: CanonChar, C: OtherCanonicalizers>(
    deps: &C,
    spec: &[T],
    parsed: &Parsed,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    do_canonicalize_file_url(
        deps,
        &Replacements::new(spec, parsed),
        query_converter,
        output,
        new_parsed,
    )
}

/// `ReplaceFileUrl` for 8-bit replacements.
pub fn replace_file_url<'a, C: OtherCanonicalizers>(
    deps: &C,
    base: &'a [u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'a, u8>,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let overridden = setup_override_components(replacements, base, base_parsed);
    do_canonicalize_file_url(deps, &overridden, query_converter, output, new_parsed)
}

/// `ReplaceFileUrl` for UTF-16 replacements. As in the C++ code, the result of
/// converting their text to UTF-8 is not checked.
pub fn replace_file_url_utf16<C: OtherCanonicalizers>(
    deps: &C,
    base: &[u8],
    base_parsed: &Parsed,
    replacements: &Replacements<'_, u16>,
    query_converter: Option<&mut dyn CharsetConverter>,
    output: &mut CanonOutput,
    new_parsed: &mut Parsed,
) -> bool {
    let mut utf8 = CanonOutputT::new_raw(1024);
    let (_setup_ok, overridden) =
        setup_utf16_override_components(replacements, &mut utf8, base, base_parsed);
    do_canonicalize_file_url(deps, &overridden, query_converter, output, new_parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url_canon::CanonMode;
    use crate::url_canon::SchemeType;

    /// A stand-in for the other canonicalizers, for the cases these tests use.
    /// A path gets a leading slash when it has none, as `CanonicalizePath`
    /// does, and is then copied. A host is copied as it is.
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
            out_host.begin = offset_of(output.length());
            if let Some(text) = host.as_view_on(spec) {
                for unit in text {
                    output.push_back(unit.code() as u8);
                }
            }
            out_host.len = offset_of(output.length()) - out_host.begin;
            true
        }

        fn canonicalize_non_special_host<T: CanonChar>(
            &self,
            spec: &[T],
            host: &Component,
            output: &mut CanonOutput,
            out_host: &mut Component,
        ) -> bool {
            self.canonicalize_file_host(spec, host, output, out_host)
        }

        fn canonicalize_standard_url<T: CanonChar>(
            &self,
            _spec: &[T],
            _parsed: &Parsed,
            _scheme_type: SchemeType,
            _query_converter: Option<&mut dyn CharsetConverter>,
            _output: &mut CanonOutput,
            _new_parsed: &mut Parsed,
        ) -> bool {
            false
        }
    }

    #[test]
    fn localhost_is_exact() {
        assert!(is_localhost(Some(&b"localhost"[..])));
        assert!(!is_localhost(Some(&b"LOCALHOST"[..])));
        assert!(!is_localhost(Some(&b"localhost."[..])));
        assert!(!is_localhost::<u8>(None));
        let wide: Vec<u16> = "localhost".encode_utf16().collect();
        assert!(is_localhost(Some(&wide[..])));
    }

    #[test]
    fn drive_letter_is_found_at_the_start() {
        assert_eq!(
            Some(0),
            find_windows_drive_letter(&Copying, Some(&b"c:/x"[..]))
        );
        assert_eq!(
            Some(0),
            find_windows_drive_letter(&Copying, Some(&b"C|"[..]))
        );
        assert_eq!(
            Some(1),
            find_windows_drive_letter(&Copying, Some(&b"/c:"[..]))
        );
        assert_eq!(None, find_windows_drive_letter(&Copying, Some(&b"ab:"[..])));
        assert_eq!(None, find_windows_drive_letter::<u8, _>(&Copying, None));
    }

    #[test]
    fn empty_path_becomes_slash() {
        let mut out = CanonOutput::new();
        let mut path = Component::default();
        assert!(file_canonicalize_path::<u8, _>(
            &Copying, None, &mut out, &mut path
        ));
        assert_eq!(b"/", out.view());
        assert_eq!(Component::new(0, 1), path);
    }

    #[test]
    fn file_url_keeps_host_and_path() {
        let spec = b"file://host/a?q#r";
        let input = Parsed {
            scheme: Component::new(0, 4),
            host: Component::new(7, 4),
            path: Component::new(11, 2),
            query: Component::new(14, 1),
            r#ref: Component::new(16, 1),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        let ok = canonicalize_file_url(&Copying, &spec[..], &input, None, &mut out, &mut parsed);
        assert!(ok);
        assert_eq!(b"file://host/a?q#r", out.view());
        assert_eq!(Component::new(7, 4), parsed.host);
    }

    #[test]
    fn localhost_with_drive_letter_drops_the_host() {
        let spec = b"file://localhost/c:/x";
        let input = Parsed {
            scheme: Component::new(0, 4),
            host: Component::new(7, 9),
            path: Component::new(16, 5),
            ..Parsed::default()
        };
        let mut out = CanonOutput::new();
        let mut parsed = Parsed::default();
        canonicalize_file_url(&Copying, &spec[..], &input, None, &mut out, &mut parsed);
        assert_eq!(b"file:///c:/x", out.view());
        assert!(!parsed.host.is_nonempty());
    }
}
