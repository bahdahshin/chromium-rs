// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_cookie_indices.{h,cc}`.
//!
//! The RFC 8941 list parser and SHA-256 are not part of this crate. The caller
//! supplies them through `StructuredListParser` and `Sha256`.

use parsed_cookie::ParsedCookie;

use crate::headers::ResponseHeaders;

/// The response header that carries the cookie indices.
pub const COOKIE_INDICES_HEADER: &str = "Cookie-Indices";

/// One member of an RFC 8941 list, reduced to what this code needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListMember {
    /// A string item, with its value (RFC 8941 string).
    String(Vec<u8>),
    /// An item of any other type. Parameters on it are ignored.
    OtherItem,
    /// An inner list.
    InnerList,
}

/// Parses an RFC 8941 structured field list (`structured_headers::ParseList`).
pub trait StructuredListParser {
    /// Returns the members of `text`, or `None` if `text` is not a valid list.
    fn parse_list(&self, text: &[u8]) -> Option<Vec<ListMember>>;
}

/// SHA-256 (`crypto::hash::Sha256`). The implementation is supplied by the
/// caller, because this crate does not implement cryptography.
pub trait Sha256 {
    /// Returns the SHA-256 digest of `data`.
    fn sha256(&self, data: &[u8]) -> [u8; 32];
}

/// The output of [`hash_cookie_indices`].
pub type CookieIndicesHash = [u8; 32];

/// Parses the Cookie-Indices header, if present. It is used even when the
/// Vary header is not present.
///
/// Returns `None` if the header is absent, is not a valid structured list, or
/// has an inner list or a non-string item.
///
/// Names that contain characters RFC 6265 does not allow are skipped. The
/// C++ code also checks each remaining name with `IsValidCookieName`
/// and crashes if the check fails. That cannot happen after the filter
/// below, so this port returns `None` in that case instead.
pub fn parse_cookie_indices(
    headers: &impl ResponseHeaders,
    parser: &impl StructuredListParser,
) -> Option<Vec<Vec<u8>>> {
    let normalized_header = headers.get_normalized_header(COOKIE_INDICES_HEADER)?;
    let list = parser.parse_list(&normalized_header)?;

    let mut cookie_names = Vec::with_capacity(list.len());
    for member in list {
        // Inner lists are not permitted here.
        // Non-string items are not permitted here.
        let ListMember::String(name) = member else {
            return None;
        };

        // Three sets of rules meet here:
        //
        // 1. Cookie names Chromium accepts. See `ParsedCookie::IsValidCookieName`.
        // 2. Cookie names RFC 6265 accepts (a token). Chromium accepts some
        //    names RFC 6265 does not, and cannot spell some names outside
        //    7-bit ASCII.
        // 3. Valid RFC 8941 string values, which are printable ASCII.
        //
        // Every RFC 6265 cookie name is a valid string value. But a string can
        // contain `;` or `=` and other separators that RFC 6265 excludes. Those
        // are rejected here so that the header stays interoperable.
        if name.iter().any(|b| is_rejected_name_byte(*b)) {
            // Open question upstream (crbug.com/328628231): the C++ code waits for
            // mnot/I-D#346 to settle on a different behaviour.
            continue;
        }
        if !ParsedCookie::is_valid_cookie_name(&name) {
            return None;
        }
        cookie_names.push(name);
    }
    Some(cookie_names)
}

/// The bytes that `find_first_of("()<>@,;:\\\"/[]?={} \t")` finds.
fn is_rejected_name_byte(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')'
            | b'<'
            | b'>'
            | b'@'
            | b','
            | b';'
            | b':'
            | b'\\'
            | b'"'
            | b'/'
            | b'['
            | b']'
            | b'?'
            | b'='
            | b'{'
            | b'}'
            | b' '
            | b'\t'
    )
}

/// Hashes the cookie indices and the request's cookies into a value to compare
/// later.
///
/// `cookie_indices` must be sorted and unique. The C++ code checks this with a
/// CHECK. This port returns `None` instead of crashing. `cookies` may be in any
/// order.
///
/// The hash input is a Pickle payload (see [`PickleWriter`]). The hash changes
/// if the encoding changes, so it must not be persisted across versions.
/// Comparing hashes computed with different `cookie_indices` is unspecified.
pub fn hash_cookie_indices(
    cookie_indices: &[&[u8]],
    cookies: &[(&[u8], &[u8])],
    sha256: &impl Sha256,
) -> Option<CookieIndicesHash> {
    if !cookie_indices.windows(2).all(|pair| match pair {
        [a, b] => a < b,
        _ => true,
    }) {
        return None;
    }

    let mut cookies_sorted = cookies.to_vec();
    cookies_sorted.sort();

    let mut pickle = PickleWriter::default();
    let mut cookies_index = 0;
    for &cookie_name in cookie_indices {
        // Skip cookies whose name sorts before this index.
        while let Some((name, _)) = cookies_sorted.get(cookies_index) {
            if *name < cookie_name {
                cookies_index += 1;
            } else {
                break;
            }
        }
        // Each cookie with this name, in sorted order.
        while let Some(&(name, value)) = cookies_sorted.get(cookies_index) {
            if name != cookie_name {
                break;
            }
            pickle.write_bool(true)?;
            pickle.write_string(value)?;
            cookies_index += 1;
        }
        pickle.write_bool(false)?;
    }
    Some(sha256.sha256(pickle.payload()))
}

/// Writes the same bytes as `base::Pickle` for the calls used above. Only the
/// payload is kept, not the Pickle header.
///
/// Each write is padded to a multiple of 4 bytes, and integers are written
/// little-endian. The C++ code uses native byte order, so the bytes match on
/// little-endian platforms only.
#[derive(Default)]
struct PickleWriter {
    payload: Vec<u8>,
}

impl PickleWriter {
    fn write_int(&mut self, value: i32) -> Option<()> {
        self.write_raw(&value.to_le_bytes())
    }

    fn write_bool(&mut self, value: bool) -> Option<()> {
        self.write_int(i32::from(value))
    }

    /// `Pickle::WriteString`: a length, then the bytes, padded to 4 bytes.
    fn write_string(&mut self, value: &[u8]) -> Option<()> {
        // The length is written with `WriteInt`, so it must fit in an int.
        self.write_int(i32::try_from(value.len()).ok()?)?;
        // The length of the padded data.
        let padded_len = value.len().checked_add(3)? & !3;
        let mut padded = Vec::with_capacity(padded_len);
        padded.extend_from_slice(value);
        padded.resize(padded_len, 0);
        self.write_raw(&padded)
    }

    fn write_raw(&mut self, bytes: &[u8]) -> Option<()> {
        // The payload size is a uint32 in the C++ header.
        let new_len = self.payload.len().checked_add(bytes.len())?;
        if u32::try_from(new_len).is_err() {
            return None;
        }
        self.payload.extend_from_slice(bytes);
        Some(())
    }

    fn payload(&self) -> &[u8] {
        &self.payload
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test double for the RFC 8941 parser. It knows only the inputs used by
    /// these tests. The results were derived from the C++ tests.
    struct FakeListParser;

    impl StructuredListParser for FakeListParser {
        fn parse_list(&self, text: &[u8]) -> Option<Vec<ListMember>> {
            let s = |v: &str| ListMember::String(v.as_bytes().to_vec());
            match text {
                b"" => Some(vec![]),
                b"\"alpha\"" => Some(vec![s("alpha")]),
                b"\"alpha\", \"bravo\", \"charlie\", \"delta\", \"echo\"" => Some(vec![
                    s("alpha"),
                    s("bravo"),
                    s("charlie"),
                    s("delta"),
                    s("echo"),
                ]),
                b"\"text/html\"" => Some(vec![s("text/html")]),
                b",,," | b", , , " => None,
                b"(\"foo\")" => Some(vec![ListMember::InnerList]),
                b"alpha" => Some(vec![ListMember::OtherItem]),
                b"\"session\"; secure" => Some(vec![s("session")]),
                _ => panic!("unexpected input {}", String::from_utf8_lossy(text)),
            }
        }
    }

    /// A test double for SHA-256. It is not SHA-256. It only needs to give
    /// equal digests for equal inputs and different digests for the inputs in
    /// these tests. It mixes four FNV-1a hashes with different seeds.
    struct FakeSha256;

    impl Sha256 for FakeSha256 {
        fn sha256(&self, data: &[u8]) -> [u8; 32] {
            let mut out = [0u8; 32];
            for (lane, chunk) in out.chunks_exact_mut(8).enumerate() {
                let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ (lane as u64);
                for &b in data {
                    hash ^= u64::from(b);
                    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
                }
                chunk.copy_from_slice(&hash.to_le_bytes());
            }
            out
        }
    }

    #[derive(Default)]
    struct Headers(Vec<(&'static str, &'static str)>);

    impl ResponseHeaders for Headers {
        fn header_values(&self, name: &str) -> Vec<&[u8]> {
            self.0
                .iter()
                .filter(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_bytes())
                .collect()
        }
    }

    fn parse(headers: &Headers) -> Option<Vec<Vec<u8>>> {
        parse_cookie_indices(headers, &FakeListParser)
    }

    fn header(value: &'static str) -> Headers {
        Headers(vec![(COOKIE_INDICES_HEADER, value)])
    }

    fn hash(indices: &[&str], cookies: &[(&str, &str)]) -> Option<CookieIndicesHash> {
        let indices: Vec<&[u8]> = indices.iter().map(|s| s.as_bytes()).collect();
        let cookies: Vec<(&[u8], &[u8])> = cookies
            .iter()
            .map(|(n, v)| (n.as_bytes(), v.as_bytes()))
            .collect();
        hash_cookie_indices(&indices, &cookies, &FakeSha256)
    }

    #[test]
    fn absent() {
        assert_eq!(None, parse(&Headers::default()));
    }

    #[test]
    fn present_but_empty() {
        assert_eq!(Some(vec![]), parse(&header("")));
    }

    #[test]
    fn one_cookie() {
        assert_eq!(Some(vec![b"alpha".to_vec()]), parse(&header("\"alpha\"")));
    }

    #[test]
    fn several_cookies() {
        // Two header lines are joined with ", ".
        let headers = Headers(vec![
            (COOKIE_INDICES_HEADER, "\"alpha\", \"bravo\""),
            (COOKIE_INDICES_HEADER, "\"charlie\", \"delta\", \"echo\""),
        ]);
        let joined = "\"alpha\", \"bravo\", \"charlie\", \"delta\", \"echo\"";
        assert_eq!(
            Some(vec![
                b"alpha".to_vec(),
                b"bravo".to_vec(),
                b"charlie".to_vec(),
                b"delta".to_vec(),
                b"echo".to_vec()
            ]),
            parse(&header(joined))
        );
        // The same result comes from two header lines.
        assert_eq!(parse(&header(joined)), parse(&headers),);
    }

    #[test]
    fn non_rfc6265_cookie() {
        assert_eq!(Some(vec![]), parse(&header("\"text/html\"")));
    }

    #[test]
    fn not_a_list() {
        assert_eq!(None, parse(&header(",,,")));
    }

    #[test]
    fn inner_list() {
        assert_eq!(None, parse(&header("(\"foo\")")));
    }

    #[test]
    fn token() {
        assert_eq!(None, parse(&header("alpha")));
    }

    #[test]
    fn string_with_unrecognized_param() {
        assert_eq!(
            Some(vec![b"session".to_vec()]),
            parse(&header("\"session\"; secure"))
        );
    }

    #[test]
    fn hash_ignores_cookie_order() {
        assert_eq!(
            hash(
                &["fruit", "vegetable"],
                &[("fruit", "apple"), ("vegetable", "tomato")]
            ),
            hash(
                &["fruit", "vegetable"],
                &[("vegetable", "tomato"), ("fruit", "apple")]
            ),
        );
    }

    #[test]
    fn hash_case_sensitive() {
        assert_ne!(
            hash(
                &["fruit", "vegetable"],
                &[("fruit", "apple"), ("vegetable", "tomato")]
            ),
            hash(
                &["fruit", "vegetable"],
                &[("Fruit", "apple"), ("vegetable", "tomato")]
            ),
        );
        assert_ne!(
            hash(
                &["fruit", "vegetable"],
                &[("fruit", "apple"), ("vegetable", "tomato")]
            ),
            hash(
                &["fruit", "vegetable"],
                &[("fruit", "Apple"), ("vegetable", "tomato")]
            ),
        );
    }

    #[test]
    fn hash_not_just_concatenated() {
        // Any other simple delimiter would also be bad, but this is the most
        // likely case to result by accident.
        assert_ne!(
            hash(
                &["fruit", "vegetable"],
                &[("fruit", "apple"), ("vegetable", "tomato")]
            ),
            hash(
                &["fruit", "vegetable"],
                &[("fruit", "app"), ("vegetable", "letomato")]
            ),
        );
    }

    #[test]
    fn hash_disregards_other_cookies() {
        assert_eq!(
            hash(&["fruit"], &[("fruit", "apple"), ("vegetable", "tomato")]),
            hash(&["fruit"], &[("bread", "pumpernickel"), ("fruit", "apple")]),
        );
    }

    #[test]
    fn hash_distinguishes_empty_and_absent_cookies() {
        assert_ne!(hash(&["fruit"], &[("fruit", "")]), hash(&["fruit"], &[]));
    }

    #[test]
    fn ignores_order_of_duplicate_cookies() {
        assert_eq!(
            hash(&["fruit"], &[("fruit", "lime"), ("fruit", "pear")]),
            hash(&["fruit"], &[("fruit", "pear"), ("fruit", "lime")]),
        );
    }
}
