// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `url/url_canon_path.cc`: the path canonicalizers.
//!
//! The feature flags are read with their default values, as the C++ does
//! when no feature list is given.

use url_4::component::Component;
use url_4::url_features::{
    is_non_special_leading_slash_handling_enabled, is_preserving_percent_encoded_dot_in_path,
};
use url_4::url_parse_internal::{is_slash_or_backslash, UrlUnit};
use url_s1::canon_internal::CanonChar;
use url_s1::url_canon::{CanonMode, CanonOutput};
use url_s2::url_canon_internal::{
    append_escaped_char, append_utf8_escaped_char, decode_escaped, is_dot,
};

/// Flags of a character in a path, from `CharacterFlags`.
const PASS: u8 = 0;
const SPECIAL: u8 = 1;
const ESCAPE_BIT: u8 = 2;
const ESCAPE: u8 = ESCAPE_BIT | SPECIAL;

/// `kPathCharLookup`: the flags of each 8-bit character in a path.
#[rustfmt::skip]
const PATH_CHAR_LOOKUP: [u8; 256] = [
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, PASS, ESCAPE, ESCAPE, PASS, ESCAPE, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, SPECIAL, PASS,
    PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, ESCAPE, PASS, ESCAPE, ESCAPE,
    PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS,
    PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, ESCAPE, PASS, ESCAPE, PASS,
    ESCAPE, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS,
    PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, PASS, ESCAPE, ESCAPE, ESCAPE, PASS, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
    ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE, ESCAPE,
];

/// What a dot after a slash means: `DotDisposition` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DotDisposition {
    /// The given dot is just part of a filename and is not special.
    NotADirectory,
    /// The given dot is the current directory.
    DirectoryCur,
    /// The given dot is the first of a double dot that should take us up one.
    DirectoryUp,
}

/// The unit at `index`, or `None` past the end.
fn unit_at<T: Copy>(spec: &[T], index: usize) -> Option<T> {
    spec.get(index).copied()
}

/// The narrow value of an ASCII unit.
fn byte_of<T: UrlUnit>(unit: T) -> u8 {
    // Only called on units that are ASCII, or that the caller has checked.
    u8::try_from(unit.code()).unwrap_or(0)
}

/// `ClassifyAfterDot`: classifies the text that follows a dot. Returns the
/// disposition and the number of units it consumes.
fn classify_after_dot<T: CanonChar>(spec: &[T]) -> (DotDisposition, usize) {
    let Some(&first) = spec.first() else {
        // Single dot at the end.
        return (DotDisposition::DirectoryCur, 0);
    };
    if is_slash_or_backslash(first) {
        // Single dot followed by a slash. Consume the slash.
        return (DotDisposition::DirectoryCur, 1);
    }
    let second_dot_len = is_dot(spec);
    if second_dot_len != 0 {
        let after_second_dot = spec.get(second_dot_len..).unwrap_or(&[]);
        match after_second_dot.first() {
            None => {
                // Double dot at the end.
                return (DotDisposition::DirectoryUp, second_dot_len);
            }
            Some(&unit) if is_slash_or_backslash(unit) => {
                // Double dot followed by a slash.
                return (DotDisposition::DirectoryUp, second_dot_len + 1);
            }
            Some(_) => {}
        }
    }
    // The dots are followed by something else, not a directory.
    (DotDisposition::NotADirectory, 0)
}

/// `BackUpToPreviousSlash`: removes the last path segment of the output, but
/// not the slash that begins the path. The C++ CHECKs the arguments; this port
/// does nothing for arguments that do not fit the output.
fn back_up_to_previous_slash(path_begin_in_output: usize, output: &mut CanonOutput) {
    let length = output.length();
    if length == 0 || path_begin_in_output >= length {
        return;
    }
    let mut i = length - 1;
    if i == path_begin_in_output {
        // We're at the first slash, nothing to do.
        return;
    }
    // Back up, skipping the trailing slash, until another slash is found.
    loop {
        i -= 1;
        if output.at(i) == Some(b'/') || i <= path_begin_in_output {
            break;
        }
    }
    // Shrink the output to just include that last slash.
    output.set_length(i + 1);
}

/// `DoPartialPathInternal`: canonicalizes `path`, which is appended to the
/// output at `path_begin_in_output`.
fn do_partial_path_internal<T: CanonChar>(
    path: &[T],
    path_begin_in_output: usize,
    canon_mode: CanonMode,
    output: &mut CanonOutput,
) -> bool {
    let is_preserving_percent_encoded_dot = is_preserving_percent_encoded_dot_in_path(None);
    let mut success = true;
    let mut i = 0usize;
    while i < path.len() {
        let Some(unit) = unit_at(path, i) else {
            break;
        };
        let uch = unit.code();
        if std::mem::size_of::<T>() > 1 && uch >= 0x80 {
            // Wide input with a non-ASCII character: escape it as UTF-8. Narrow
            // input always uses the lookup table.
            success &= append_utf8_escaped_char(path, &mut i, output);
        } else {
            // Normal ASCII character or 8-bit input, use the lookup table.
            let out_ch = byte_of(unit);
            let flags = PATH_CHAR_LOOKUP
                .get(usize::from(out_ch))
                .copied()
                .unwrap_or(ESCAPE);
            if flags & SPECIAL != 0 {
                // Needs special handling of some sort.
                let dotlen = is_dot(path.get(i..).unwrap_or(&[]));
                if dotlen > 0 {
                    // See if this dot was preceded by a slash in the output.
                    //
                    // The check is done only for dots, so that slashes, which are
                    // much more common, need no special case.
                    if output.length() > path_begin_in_output
                        && output.at(output.length() - 1) == Some(b'/')
                    {
                        // Slash followed by a dot: check for single- or double-dot
                        // URL path segments.
                        let (disposition, consumed_len) =
                            classify_after_dot(path.get(i + dotlen..).unwrap_or(&[]));
                        match disposition {
                            DotDisposition::NotADirectory => {
                                // Copy the dot to the output, it means nothing special.
                                if dotlen == 3 && is_preserving_percent_encoded_dot {
                                    // Preserve %2E/%2e case.
                                    output.push_back(b'%');
                                    output.push_back(b'2');
                                    if let Some(e) = unit_at(path, i + 2) {
                                        output.push_back(byte_of(e));
                                    }
                                } else {
                                    output.push_back(b'.');
                                }
                                i += dotlen - 1;
                            }
                            DotDisposition::DirectoryCur => {
                                // Current directory, just skip the input.
                                i += dotlen + consumed_len - 1;
                            }
                            DotDisposition::DirectoryUp => {
                                back_up_to_previous_slash(path_begin_in_output, output);
                                i += dotlen + consumed_len - 1;
                            }
                        }
                    } else {
                        // This dot is not preceded by a slash, it is just part of
                        // some file name.
                        if dotlen == 3 && is_preserving_percent_encoded_dot {
                            // Preserve %2E/%2e case.
                            output.push_back(b'%');
                            output.push_back(b'2');
                            if let Some(e) = unit_at(path, i + 2) {
                                output.push_back(byte_of(e));
                            }
                        } else {
                            output.push_back(b'.');
                        }
                        i += dotlen - 1;
                    }
                } else if out_ch == b'\\' {
                    if matches!(canon_mode, CanonMode::SpecialUrl | CanonMode::FileUrl) {
                        // Backslashes are path separators in special URLs.
                        output.push_back(b'/');
                    } else {
                        output.push_back(out_ch);
                    }
                } else if out_ch == b'%' {
                    // Handle escape sequences.
                    let mut unused_unescaped_value = 0u8;
                    if decode_escaped(path, &mut i, &mut unused_unescaped_value) {
                        // Valid escape sequence. Copy it exactly.
                        output.push_back(b'%');
                        if let (Some(first), Some(second)) =
                            (unit_at(path, i - 1), unit_at(path, i))
                        {
                            output.push_back(byte_of(first));
                            output.push_back(byte_of(second));
                        }
                    } else {
                        // Invalid escape sequence. The permissive behavior of the
                        // C++ code passes it through unchanged.
                        output.push_back(b'%');
                    }
                } else if flags & ESCAPE_BIT != 0 {
                    // This character should be escaped.
                    append_escaped_char(out_ch, output);
                }
            } else {
                // Nothing special about this character, just append it.
                output.push_back(out_ch);
            }
        }
        i += 1;
    }
    success
}

/// `DoPartialPath`: canonicalizes a path that is appended to the output, in
/// the special URL mode.
fn do_partial_path<T: CanonChar>(
    path: Option<&[T]>,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    out_path.begin = to_i32(output.length());
    let success = match path {
        Some(path) if !path.is_empty() => {
            do_partial_path_internal(path, output.length(), CanonMode::SpecialUrl, output)
        }
        _ => true,
    };
    out_path.len = to_i32(output.length() - usize_of(out_path.begin));
    success
}

/// `DoPath`: canonicalizes a whole path, with an initial slash when the
/// URL needs one.
fn do_path<T: CanonChar>(
    path: Option<&[T]>,
    canon_mode: CanonMode,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    // URL Standard:
    // - https://url.spec.whatwg.org/#path-start-state
    // - https://url.spec.whatwg.org/#path-state
    let mut success = true;
    out_path.begin = to_i32(output.length());
    let begin = output.length();
    let is_special_or_file = matches!(canon_mode, CanonMode::SpecialUrl | CanonMode::FileUrl);
    match path {
        Some(path) if !path.is_empty() => {
            // Write out an initial slash if the input has none. If we just parse
            // a URL and then canonicalize it, it will of course have a slash
            // already. This check is for the replacement and relative URL
            // resolving cases of file URLs.
            let Some(&first) = path.first() else {
                return success;
            };
            let has_leading_slash = if is_non_special_leading_slash_handling_enabled(None) {
                // For non-special URLs, backslash is NOT a path separator, so only
                // check for forward slash.
                first.code() == u32::from(b'/')
                    || (is_special_or_file && first.code() == u32::from(b'\\'))
            } else {
                is_slash_or_backslash(first)
            };
            if !has_leading_slash {
                output.push_back(b'/');
            }
            success = do_partial_path_internal(path, begin, canon_mode, output);
        }
        _ => {
            // No input: the canonical path is a slash for special URLs, but it is
            // empty for non-special URLs.
            //
            // According to the URL Standard, for non-special URLs whose parsed path
            // is empty, such as "git://host", the state machine finishes in the
            // path-start state without entering the path state, so no slash is
            // appended.
            if is_special_or_file {
                output.push_back(b'/');
            }
        }
    }
    out_path.len = to_i32(output.length() - begin);
    success
}

/// Converts a length or an offset to the `int` of a `Component`.
fn to_i32(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Converts a `Component` offset back to a length. A negative offset is 0.
fn usize_of(value: i32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

/// `CanonicalizePath` with a canonicalization mode: canonicalizes `path`
/// and appends it to `output`. Sets `out_path` to the path that was written.
pub fn canonicalize_path<T: CanonChar>(
    path: Option<&[T]>,
    canon_mode: CanonMode,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    do_path(path, canon_mode, output, out_path)
}

/// `CanonicalizePath` in the special URL mode.
pub fn canonicalize_path_special<T: CanonChar>(
    path: Option<&[T]>,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    do_path(path, CanonMode::SpecialUrl, output, out_path)
}

/// `CanonicalizePath` with the component `path` of the narrow spec `spec`, in
/// the special URL mode. An absent component is an empty path.
pub fn canonicalize_path_from_spec(
    spec: &[u8],
    path: &Component,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    do_path(
        path.as_view_on(spec),
        CanonMode::SpecialUrl,
        output,
        out_path,
    )
}

/// `CanonicalizePartialPath`: canonicalizes a path that is appended to the
/// output, in the special URL mode.
pub fn canonicalize_partial_path<T: CanonChar>(
    path: Option<&[T]>,
    output: &mut CanonOutput,
    out_path: &mut Component,
) -> bool {
    do_partial_path(path, output, out_path)
}

/// `CanonicalizePartialPathInternal`: canonicalizes `path`, which is appended
/// to the output at `path_begin_in_output`.
pub fn canonicalize_partial_path_internal<T: CanonChar>(
    path: &[T],
    path_begin_in_output: usize,
    canon_mode: CanonMode,
    output: &mut CanonOutput,
) -> bool {
    do_partial_path_internal(path, path_begin_in_output, canon_mode, output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canon(path: &[u8], mode: CanonMode) -> (String, Component) {
        let mut output = CanonOutput::new();
        let mut out_path = Component::default();
        let success = canonicalize_path(Some(path), mode, &mut output, &mut out_path);
        assert!(success);
        (
            String::from_utf8_lossy(output.view()).into_owned(),
            out_path,
        )
    }

    #[test]
    fn dot_segments_are_resolved() {
        assert_eq!(canon(b"/a/./b/../c", CanonMode::SpecialUrl).0, "/a/c");
        assert_eq!(canon(b"/../", CanonMode::SpecialUrl).0, "/");
    }

    #[test]
    fn backslashes_are_slashes_in_special_urls() {
        assert_eq!(canon(b"\\a\\b", CanonMode::SpecialUrl).0, "/a/b");
    }

    #[test]
    fn spaces_are_escaped() {
        assert_eq!(canon(b"a b", CanonMode::SpecialUrl).0, "/a%20b");
    }

    #[test]
    fn escapes_are_kept_and_invalid_percent_is_passed() {
        assert_eq!(canon(b"%41", CanonMode::SpecialUrl).0, "/%41");
        assert_eq!(canon(b"%zz", CanonMode::SpecialUrl).0, "/%zz");
    }

    #[test]
    fn empty_path_is_a_slash_only_for_special_urls() {
        let mut output = CanonOutput::new();
        let mut out_path = Component::default();
        assert!(canonicalize_path_special::<u8>(
            None,
            &mut output,
            &mut out_path
        ));
        assert_eq!(output.view(), b"/");
        assert_eq!(out_path, Component::new(0, 1));

        let (text, path) = canon(b"", CanonMode::NonSpecialUrl);
        assert_eq!(text, "");
        assert_eq!(path, Component::new(0, 0));
    }

    #[test]
    fn partial_path_is_appended_to_the_output() {
        let mut output = CanonOutput::new();
        output.append(b"/x/");
        let mut out_path = Component::default();
        assert!(canonicalize_partial_path(
            Some(b"../y".as_slice()),
            &mut output,
            &mut out_path
        ));
        assert_eq!(output.view(), b"/x/../y");
        assert_eq!(out_path, Component::new(3, 4));
    }
}
