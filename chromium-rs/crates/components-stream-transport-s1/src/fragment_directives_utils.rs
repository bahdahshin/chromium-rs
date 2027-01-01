// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/shared_highlighting/core/common/fragment_directives_utils.{h,cc}`.
//!
//! Helper functions for Text Fragments, which are appended to the reference
//! fragment of a URL and tell the user agent to highlight a snippet of text.
//! See <https://wicg.github.io/scroll-to-text-fragment/>.
//!
//! The URL text is handled as bytes, as the C++ `std::string` is. The
//! functions that take a URL take a [`GURL`].

use chromium_base::value::Value;
use components_reporting_s1::fragment_directives_constants::{
    FRAGMENTS_URL_DELIMITER, SELECTOR_JOIN_DELIMETER, TEXT_DIRECTIVE_PARAMETER_NAME,
};
use components_reporting_s1::text_fragment::{EscapedStringFormat, TextFragment};
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// The position of the first occurrence of `needle` in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// The six ASCII characters that `base::TRIM_WHITESPACE` removes from a
/// `std::string`.
fn is_trim_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// `base::TrimWhitespaceASCII`, on bytes.
fn trim_ascii_whitespace_bytes(mut piece: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = piece {
        if !is_trim_byte(*first) {
            break;
        }
        piece = rest;
    }
    while let [rest @ .., last] = piece {
        if !is_trim_byte(*last) {
            break;
        }
        piece = rest;
    }
    piece
}

/// `base::SplitString(text, "&", TRIM_WHITESPACE, SPLIT_WANT_ALL)`. Empty
/// input gives no pieces.
fn split_selector_joins_trimmed(text: &[u8]) -> Vec<&[u8]> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(|byte| *byte == b'&')
        .map(trim_ascii_whitespace_bytes)
        .collect()
}

/// Joins `pieces` with `&`, as `base::JoinString(pieces, "&")`.
fn join_selectors(pieces: &[Vec<u8>]) -> Vec<u8> {
    let mut joined = Vec::new();
    for (index, piece) in pieces.iter().enumerate() {
        if index > 0 {
            joined.extend_from_slice(SELECTOR_JOIN_DELIMETER.as_bytes());
        }
        joined.extend_from_slice(piece);
    }
    joined
}

/// `GURL(text)`, parsed with the URL parser of the crate `url-parse-s1`.
fn parse_gurl(text: &[u8]) -> GURL {
    GURL::from_bytes(&Url::default(), text)
}

/// `SplitUrlTextFragmentDirective`: splits `full_url` into the URL of the page
/// and the highlight directive. Returns true if a text fragment was present
/// and it was extracted. Then `webpage_url` and `highlight_directive` are set.
/// Otherwise they are not changed.
///
/// The C++ null checks on the two outputs are not needed: they are references.
///
/// When the delimiter starts at position 0, the page URL is the whole text.
/// When the directive starts after the end of the text, the result is false
/// and the outputs are not changed.
pub fn split_url_text_fragment_directive(
    full_url: &[u8],
    webpage_url: &mut GURL,
    highlight_directive: &mut Vec<u8>,
) -> bool {
    let Some(pos) = find(full_url, FRAGMENTS_URL_DELIMITER.as_bytes()) else {
        return false;
    };
    // The fragment directive is preceded by '#' if it is the first anchor
    // element, or by '&' otherwise. Both are removed from the URL.
    let head_end = pos.checked_sub(1).unwrap_or(full_url.len());
    let head = &full_url[..head_end.min(full_url.len())];
    // Only what is after the delimiter and the parameter name is kept.
    let directive_start = pos + FRAGMENTS_URL_DELIMITER.len() + TEXT_DIRECTIVE_PARAMETER_NAME.len();
    let Some(directive) = full_url.get(directive_start..) else {
        return false;
    };
    *webpage_url = parse_gurl(head);
    *highlight_directive = directive.to_vec();
    true
}

/// `ParseTextFragments`: the text fragments of the fragment of `url`, as a
/// list of dictionaries. Gives `Null` when the URL has no fragment or no text
/// fragment.
pub fn parse_text_fragments(url: &GURL) -> Value {
    if !url.has_ref() {
        return Value::Null;
    }
    let fragments = extract_text_fragments(&url.get_ref());
    if fragments.is_empty() {
        return Value::Null;
    }
    let mut parsed = Vec::new();
    for fragment in &fragments {
        if let Some(text_fragment) = TextFragment::from_escaped_string(fragment) {
            parsed.push(text_fragment.to_value());
        }
    }
    Value::List(parsed)
}

/// `ExtractTextFragments`: the escaped text fragments in `ref_string`, which is
/// the fragment directive with or without its `:~:` delimiter before it. Empty
/// pieces between `&` are dropped.
pub fn extract_text_fragments(ref_string: &[u8]) -> Vec<Vec<u8>> {
    let Some(start_pos) = find(ref_string, FRAGMENTS_URL_DELIMITER.as_bytes()) else {
        return Vec::new();
    };
    let mut rest = &ref_string[start_pos + FRAGMENTS_URL_DELIMITER.len()..];
    let mut fragment_strings = Vec::new();
    while !rest.is_empty() {
        // Consume everything up to and including the text= prefix.
        let Some(prefix_pos) = find(rest, TEXT_DIRECTIVE_PARAMETER_NAME.as_bytes()) else {
            break;
        };
        rest = &rest[prefix_pos + TEXT_DIRECTIVE_PARAMETER_NAME.len()..];
        // A & ends the fragment, and starts the next one. Save everything up to
        // it, then consume it and the &.
        let ampersand_pos = find(rest, SELECTOR_JOIN_DELIMETER.as_bytes());
        if ampersand_pos != Some(0) {
            let end = ampersand_pos.unwrap_or(rest.len());
            fragment_strings.push(rest[..end].to_vec());
        }
        let Some(ampersand_pos) = ampersand_pos else {
            break;
        };
        rest = &rest[ampersand_pos + SELECTOR_JOIN_DELIMETER.len()..];
    }
    fragment_strings
}

/// `RemoveFragmentSelectorDirectives`: removes the text fragments from the
/// fragment of `url`. The other directives are kept. A URL without a
/// fragment directive is returned as it is.
pub fn remove_fragment_selector_directives(url: &GURL) -> GURL {
    let reference = url.get_ref();
    let Some(start_pos) = find(&reference, FRAGMENTS_URL_DELIMITER.as_bytes()) else {
        return url.clone();
    };

    // Split the fragment before and after the ":~:" delimiter.
    let fragment_prefix = &reference[..start_pos];
    let fragment_directive = &reference[start_pos + FRAGMENTS_URL_DELIMITER.len()..];

    // Split the directive on "&", and remove every piece that starts with the
    // text= parameter name.
    let should_keep_directives: Vec<Vec<u8>> = split_selector_joins_trimmed(fragment_directive)
        .into_iter()
        .filter(|directive| !directive.starts_with(TEXT_DIRECTIVE_PARAMETER_NAME.as_bytes()))
        .map(<[u8]>::to_vec)
        .collect();

    // Join the remaining pieces, and put them after the fragment prefix.
    let mut new_fragment = fragment_prefix.to_vec();
    if !should_keep_directives.is_empty() {
        new_fragment.extend_from_slice(FRAGMENTS_URL_DELIMITER.as_bytes());
        new_fragment.extend(join_selectors(&should_keep_directives));
    }

    let mut replacements =
        Replacements::<u8>::new(url.spec(), url.parsed_for_possibly_invalid_spec());
    if new_fragment.is_empty() {
        replacements.clear_ref();
    } else {
        replacements.set_ref_str(&new_fragment);
    }
    url.replace_components(&Url::default(), &replacements)
}

/// `AppendFragmentDirectives(base_url, fragments)`: appends the escaped text
/// fragments to `base_url`, in the text= format. Fragments that escape to an
/// empty string are left out. Gives an empty URL if `base_url` is invalid.
///
/// Example: a fragment with the text "only start" is appended as
/// `#:~:text=only%20start`.
pub fn append_fragment_directives(base_url: &GURL, fragments: &[TextFragment]) -> GURL {
    if !base_url.is_valid() {
        return GURL::default();
    }
    let fragment_strings: Vec<Vec<u8>> = fragments
        .iter()
        .map(|fragment| {
            fragment
                .to_escaped_string(EscapedStringFormat::WithTextDirective)
                .into_bytes()
        })
        .filter(|fragment| !fragment.is_empty())
        .collect();
    append_escaped_fragment_directives(base_url, fragment_strings)
}

/// `AppendFragmentDirectives(base_url, directives)`: appends directives that
/// are already escaped. Gives `base_url` as it is when there is nothing to
/// append.
///
/// Example: the directive `text=only%20start`, which is appended as
/// `#:~:text=only%20start`.
pub fn append_escaped_fragment_directives(base_url: &GURL, directives: Vec<Vec<u8>>) -> GURL {
    let fragments_string = join_selectors(&directives);
    if fragments_string.is_empty() {
        return base_url.clone();
    }

    let url = remove_fragment_selector_directives(base_url);
    let mut new_ref = url.get_ref();
    if find(&new_ref, FRAGMENTS_URL_DELIMITER.as_bytes()).is_none() {
        new_ref.extend_from_slice(FRAGMENTS_URL_DELIMITER.as_bytes());
    } else {
        new_ref.extend_from_slice(SELECTOR_JOIN_DELIMETER.as_bytes());
    }
    new_ref.extend(fragments_string);

    let mut replacements =
        Replacements::<u8>::new(url.spec(), url.parsed_for_possibly_invalid_spec());
    replacements.set_ref_str(&new_ref);
    url.replace_components(&Url::default(), &replacements)
}

/// `AppendSelectors`: appends the escaped selectors to `base_url`, each with
/// the `text=` parameter name in front of it. Empty selectors are left out.
/// Gives an empty URL if `base_url` is invalid.
pub fn append_selectors(base_url: &GURL, selectors: Vec<Vec<u8>>) -> GURL {
    if !base_url.is_valid() {
        return GURL::default();
    }
    let fragment_strings: Vec<Vec<u8>> = selectors
        .into_iter()
        .filter(|selector| !selector.is_empty())
        .map(|selector| {
            let mut directive = TEXT_DIRECTIVE_PARAMETER_NAME.as_bytes().to_vec();
            directive.extend(selector);
            directive
        })
        .collect();
    append_escaped_fragment_directives(base_url, fragment_strings)
}
