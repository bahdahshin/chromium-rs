// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/filename_util.h` and `net/base/filename_util.cc`, for
//! POSIX. The Windows branches are left out.
//!
//! The functions that the header declares and that
//! `net/base/filename_util_icu.cc` and `net/base/filename_util_internal.cc`
//! define are not here. Those two files are in no slice. `EnsureSafeExtension`,
//! which `GenerateSafeFileName` calls, is taken as the trait [`SafeExtension`].

use std::fmt::Write;

use chromium_base::escape::{contains_encoded_bytes, unescape_binary_url_component, unescape_rule};
use net_base_s1::url_util::is_localhost;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::file_path::FilePath;

/// `kFileURLPrefix`.
const FILE_URL_PREFIX: &str = "file:///";

/// Returns `text` with each non-overlapping occurrence of `from`, counted from
/// the left, replaced by `to`, as `base::ReplaceSubstringsAfterOffset` does.
/// `from` must not be empty.
fn replace_all(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    debug_assert!(!from.is_empty());
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    loop {
        // Each match consumes at least one byte, so the loop ends.
        if let Some(tail) = rest.strip_prefix(from) {
            out.extend_from_slice(to);
            rest = tail;
        } else if let Some((first, tail)) = rest.split_first() {
            out.push(*first);
            rest = tail;
        } else {
            return out;
        }
    }
}

/// `FilePathToFileURL`: makes a `file:///` URL for a path.
///
/// The path is taken as bytes, and the bytes that need it are percent encoded,
/// so the URL is ASCII and `url_parse_s1::gurl` gets the same URL as the C++
/// `GURL` constructor.
pub fn file_path_to_file_url(path: &FilePath) -> GURL {
    let mut url_string = String::from(FILE_URL_PREFIX);
    for &c in path.value() {
        // GURL() strips some whitespace and trailing control chars, and it
        // interprets `%;#?` and backslashes, so those are encoded first. So are
        // the control characters and the bytes that are not ASCII.
        if c == b'%' || c == b';' || c == b'#' || c == b'?' || c == b'\\' || c <= b' ' || c >= 0x80
        {
            // `base::AppendHexEncodedByte` writes upper-case hex digits.
            let _ = write!(url_string, "%{c:02X}");
        } else {
            url_string.push(char::from(c));
        }
    }
    gurl(&url_string)
}

/// `FileURLToFilePath`: returns the path of a `file:` URL.
///
/// Returns false, and an empty path, if the URL is not a usable file URL. On
/// POSIX a file URL with a host is accepted only if the host is localhost.
pub fn file_url_to_file_path(url: &GURL, file_path: &mut FilePath) -> bool {
    *file_path = FilePath::default();

    if !url.is_valid() {
        return false;
    }

    if !url.scheme_is_file() {
        return false;
    }

    // On POSIX, there's no obvious interpretation of file:// URLs with a host.
    // Usually, remote mounts are still mounted onto the local filesystem.
    // Therefore, we discard all URLs that are not obviously local to prevent
    // spoofing attacks using file:// URLs. See crbug.com/881675.
    if !url.get_host().is_empty() && !is_localhost(url) {
        return false;
    }
    let mut path = url.get_path();

    if path.is_empty() {
        return false;
    }

    // "%2F" ('/') results in failure, because it represents a literal '/'
    // character in a path segment (not a path separator). A valid URL may
    // include "%00" (NULL) in its path (see https://crbug.com/1400251), which
    // is an illegal filename, so that also results in failure.
    if contains_encoded_bytes(&path, &[b'/', 0]) {
        return false;
    }

    // Unescape all percent-encoded sequences, including the blocked-for-display
    // characters, the control characters and the invalid UTF-8 sequences.
    path = unescape_binary_url_component(&path, unescape_rule::NORMAL);

    // Collapse multiple path slashes into a single path slash.
    loop {
        let new_path = replace_all(&path, b"//", b"/");
        if new_path == path {
            break;
        }
        path = new_path;
    }

    let found = !path.is_empty();
    *file_path = FilePath::new(path);
    found
}

/// `EnsureSafeExtension` of `net/base/filename_util_internal.cc`, which is in
/// no slice. It makes the extension of a file name safe for the MIME type.
pub trait SafeExtension {
    /// Changes `file_path` so that its extension is right for `mime_type`.
    fn ensure_safe_extension(
        &self,
        mime_type: &[u8],
        ignore_extension: bool,
        file_path: &mut FilePath,
    );
}

/// `GenerateSafeFileName`. On POSIX it calls `EnsureSafeExtension` and nothing
/// else. The Windows branch, which prefixes `_` to a reserved name, is not
/// ported.
pub fn generate_safe_file_name<E: SafeExtension + ?Sized>(
    ensure: &E,
    mime_type: &[u8],
    ignore_extension: bool,
    file_path: &mut FilePath,
) {
    ensure.ensure_safe_extension(mime_type, ignore_extension, file_path);
}
