// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/fusebox/fusebox_moniker.h` and `.cc`.
//!
//! A moniker is an unguessable file name that the FuseBox server resolves to a
//! file system URL. The C++ takes the two constants `fusebox::kMonikerSubdir`
//! and `fusebox::kMonikerFilenamePrefixWithTrailingSlash` from
//! `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//! source tree. They are therefore the arguments of [`MonikerMap::new`].

use std::collections::BTreeMap;

use chromium_base::token::{Random, SystemRandom, Token};
use chromium_base::value::{Dict, Value};
use storage_browser_s1::file_system_url::FileSystemURL;

/// `fusebox::Moniker`: a 128-bit `base::Token`.
pub type Moniker = Token;

/// `MonikerMap::ExtractTokenResult::ResultType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultType {
    /// The string was a moniker file system URL with a well-formed token.
    Ok,
    /// The string was not a moniker file system URL.
    NotAMonikerFsUrl,
    /// The string was a moniker file system URL that named only the root.
    MonikerFsUrlButOnlyRoot,
    /// The string was a moniker file system URL without a well-formed token.
    MonikerFsUrlButNotWellFormed,
}

/// `MonikerMap::ExtractTokenResult`. The C++ class is nested in `MonikerMap`,
/// and here it is a top-level type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtractTokenResult {
    pub result_type: ResultType,
    pub token: Token,
}

/// `MonikerMap::FSURLAndReadOnlyState`.
pub type FsUrlAndReadOnlyState = (FileSystemURL, bool);

/// Maps from [`Moniker`] to `storage::FileSystemURL` target.
///
/// The C++ is used on the UI thread only. The Rust value is owned by one
/// caller, so it has no thread check.
#[derive(Debug)]
pub struct MonikerMap {
    /// `fusebox::kMonikerSubdir`, such as `moniker`.
    subdir: String,
    /// `fusebox::kMonikerFilenamePrefixWithTrailingSlash`.
    filename_prefix_with_trailing_slash: String,
    /// `std::map`: ordered by token, so the debug JSON is in the same order.
    map: BTreeMap<Moniker, FsUrlAndReadOnlyState>,
}

impl MonikerMap {
    /// Makes an empty map. `subdir` and `filename_prefix_with_trailing_slash`
    /// are the values of the two `fusebox` constants of the C++.
    pub fn new(subdir: &str, filename_prefix_with_trailing_slash: &str) -> Self {
        Self {
            subdir: subdir.to_owned(),
            filename_prefix_with_trailing_slash: filename_prefix_with_trailing_slash.to_owned(),
            map: BTreeMap::new(),
        }
    }

    /// `MonikerMap::ExtractToken`. Returns the token of a FUSE relative path
    /// such as `moniker/1234etc`, where `moniker` is the subdir of this map.
    ///
    /// The token is 32 upper case hexadecimal digits. It may be followed by a
    /// `.` and an extension, which is ignored. This does not check that the
    /// token was created by [`Self::create_moniker`].
    pub fn extract_token(&self, fs_url_as_string: &str) -> ExtractTokenResult {
        let result = |result_type| ExtractTokenResult {
            result_type,
            token: Token::default(),
        };
        let bytes = fs_url_as_string.as_bytes();
        let subdir = self.subdir.as_bytes();
        if !bytes.starts_with(subdir) {
            return result(ResultType::NotAMonikerFsUrl);
        }
        let n = subdir.len();
        if bytes.len() <= n {
            return result(ResultType::MonikerFsUrlButOnlyRoot);
        } else if bytes[n] != b'/' {
            return result(ResultType::NotAMonikerFsUrl);
        }

        let mut token_bytes = &bytes[n + 1..];
        if token_bytes.len() > 32 {
            if token_bytes[32] != b'.' {
                return result(ResultType::MonikerFsUrlButNotWellFormed);
            }
            token_bytes = &token_bytes[..32];
        }

        let Some(token) = std::str::from_utf8(token_bytes)
            .ok()
            .and_then(Token::from_string)
        else {
            return result(ResultType::MonikerFsUrlButNotWellFormed);
        };
        ExtractTokenResult {
            result_type: ResultType::Ok,
            token,
        }
    }

    /// `MonikerMap::GetFilename`: the file name of a moniker, such as
    /// `/media/fuse/fusebox/moniker/1234etc`.
    pub fn get_filename(&self, moniker: &Moniker) -> String {
        format!("{}{}", self.filename_prefix_with_trailing_slash, moniker)
    }

    /// `MonikerMap::CreateMoniker`, with the random numbers of `SystemRandom`.
    pub fn create_moniker(&mut self, target: &FileSystemURL, read_only: bool) -> Moniker {
        self.create_moniker_with_random(target, read_only, &SystemRandom)
    }

    /// `MonikerMap::CreateMoniker` with the random source given by the caller.
    /// The C++ takes its random numbers from `base::Token::CreateRandom()`.
    ///
    /// If the random token is already in the map, the old target stays, as with
    /// `std::map::insert`. The token is still returned.
    pub fn create_moniker_with_random(
        &mut self,
        target: &FileSystemURL,
        read_only: bool,
        random: &dyn Random,
    ) -> Moniker {
        let moniker = Token {
            high: random.next_u64(),
            low: random.next_u64(),
        };
        self.map
            .entry(moniker)
            .or_insert_with(|| (target.clone(), read_only));
        moniker
    }

    /// `MonikerMap::DestroyMoniker`. Does nothing for an unknown moniker.
    pub fn destroy_moniker(&mut self, moniker: &Moniker) {
        self.map.remove(moniker);
    }

    /// `MonikerMap::Resolve`. For an unknown or destroyed moniker, the URL is
    /// the default value, which is not valid, and the flag is `false`.
    pub fn resolve(&self, moniker: &Moniker) -> FsUrlAndReadOnlyState {
        self.map
            .get(moniker)
            .cloned()
            .unwrap_or_else(|| (FileSystemURL::default(), false))
    }

    /// `MonikerMap::GetDebugJSON`: a dictionary from the token string to the
    /// URL spec, followed by `(read-only)` or `(read-write)`.
    pub fn get_debug_json(&self) -> Value {
        let mut dict = Dict::new();
        for (moniker, (target, read_only)) in &self.map {
            let spec = target.to_gurl();
            // A GURL spec is ASCII.
            let spec = String::from_utf8_lossy(spec.spec()).into_owned();
            let suffix = if *read_only {
                " (read-only)"
            } else {
                " (read-write)"
            };
            dict.insert(
                moniker.to_string(),
                Value::String(format!("{spec}{suffix}")),
            );
        }
        Value::Dict(dict)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use std::cell::Cell;

    /// The value of `fusebox::kMonikerSubdir` that the C++ test relies on.
    const SUBDIR: &str = "moniker";
    /// `fusebox::kMonikerFilenamePrefixWithTrailingSlash`, as the header
    /// comment of the C++ gives it.
    const PREFIX: &str = "/media/fuse/fusebox/moniker/";

    fn map() -> MonikerMap {
        MonikerMap::new(SUBDIR, PREFIX)
    }

    fn extract(text: &str) -> ExtractTokenResult {
        map().extract_token(text)
    }

    #[test]
    fn extract_token_result() {
        // `MonikerMap::ExtractTokenResult` of the C++ unit test.
        let result = extract("foo/bar");
        assert_eq!(result.result_type, ResultType::NotAMonikerFsUrl);

        let result = extract("something_else/0123456789ABCDEF0000111122223333");
        assert_eq!(result.result_type, ResultType::NotAMonikerFsUrl);

        let result = extract("monikerz");
        assert_eq!(result.result_type, ResultType::NotAMonikerFsUrl);

        let result = extract("moniker");
        assert_eq!(result.result_type, ResultType::MonikerFsUrlButOnlyRoot);

        let result = extract("moniker/");
        assert_eq!(result.result_type, ResultType::MonikerFsUrlButNotWellFormed);

        let result = extract("moniker/0123");
        assert_eq!(result.result_type, ResultType::MonikerFsUrlButNotWellFormed);

        let result = extract("moniker/0123456789ABCDEF0000111122223333");
        assert_eq!(result.result_type, ResultType::Ok);
        assert_eq!(
            result.token,
            Token {
                high: 0x0123_4567_89AB_CDEF,
                low: 0x0000_1111_2222_3333,
            }
        );

        let result = extract("moniker/0123456789ABCDEF0000111122223333.html");
        assert_eq!(result.result_type, ResultType::Ok);
        assert_eq!(
            result.token,
            Token {
                high: 0x0123_4567_89AB_CDEF,
                low: 0x0000_1111_2222_3333,
            }
        );

        let result = extract("moniker/0123456789ABCDEF0000111122223333_no_dot");
        assert_eq!(result.result_type, ResultType::MonikerFsUrlButNotWellFormed);
    }

    #[test]
    fn extract_token_rejects_non_hex_text_in_the_token_position() {
        // A non-ASCII character in the token position is not a token, and does
        // not panic. The token is 32 bytes: "é" takes two of them.
        let text = format!("moniker/é{}", "0".repeat(30));
        assert_eq!(text.len(), "moniker/".len() + 32);
        assert_eq!(
            extract(&text).result_type,
            ResultType::MonikerFsUrlButNotWellFormed
        );
        // Lower case hexadecimal digits are not a token either, as in the C++.
        let text = "moniker/0123456789abcdef0000111122223333";
        assert_eq!(
            extract(text).result_type,
            ResultType::MonikerFsUrlButNotWellFormed
        );
    }

    #[test]
    fn get_filename_uses_the_prefix_and_the_token() {
        let moniker = Token {
            high: 0x0123_4567_89AB_CDEF,
            low: 0x0000_1111_2222_3333,
        };
        assert_eq!(
            map().get_filename(&moniker),
            "/media/fuse/fusebox/moniker/0123456789ABCDEF0000111122223333"
        );
    }

    #[test]
    fn create_resolve_destroy() {
        let mut map = map();
        let random = TestRandom(Cell::new(1));
        let target = FileSystemURL::create_for_test(&url_parse_s1::gurl(
            "filesystem:https://example.com/external/mount/file.txt",
        ));

        let moniker = map.create_moniker_with_random(&target, true, &random);
        let (resolved, read_only) = map.resolve(&moniker);
        assert!(resolved.is_valid());
        assert!(read_only);
        assert_eq!(resolved.to_gurl().spec(), target.to_gurl().spec());

        // A second moniker with the same random numbers keeps the old target.
        let again = TestRandom(Cell::new(1));
        let other = FileSystemURL::default();
        let same = map.create_moniker_with_random(&other, false, &again);
        assert_eq!(same, moniker);
        assert!(map.resolve(&moniker).0.is_valid());

        map.destroy_moniker(&moniker);
        let (gone, read_only) = map.resolve(&moniker);
        assert!(!gone.is_valid());
        assert!(!read_only);

        // Destroying an unknown moniker does nothing.
        map.destroy_moniker(&moniker);
    }

    #[test]
    fn debug_json_lists_specs_and_access() {
        let mut map = map();
        let random = TestRandom(Cell::new(7));
        let target = FileSystemURL::create_for_test(&url_parse_s1::gurl(
            "filesystem:https://example.com/external/mount/file.txt",
        ));
        let moniker = map.create_moniker_with_random(&target, false, &random);

        let Value::Dict(dict) = map.get_debug_json() else {
            panic!("the debug JSON is a dictionary");
        };
        let spec = target.to_gurl();
        let spec = String::from_utf8_lossy(spec.spec()).into_owned();
        assert_eq!(
            dict.get(&moniker.to_string()),
            Some(&Value::String(format!("{spec} (read-write)")))
        );
    }
}
