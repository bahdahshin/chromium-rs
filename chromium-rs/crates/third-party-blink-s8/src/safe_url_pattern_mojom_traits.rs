// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The write side of `third_party/blink/public/common/safe_url_pattern_mojom_traits.h`.
//!
//! The read side is `third_party_blink_s3::safe_url_pattern_mojom_traits`. This
//! module holds the getters that the C++ `StructTraits` and `EnumTraits` use to
//! write a pattern to mojom: each string is cut to the first 4 KiB of bytes
//! (`internal::TruncateString`), and the modifier is mapped to its mojom value.

use third_party_blink_s1::safe_url_pattern::{SafeUrlPattern, SafeUrlPatternOptions};
use third_party_blink_s3::safe_url_pattern_mojom_traits::{
    wire, Modifier, Part, PatternTemplateTag,
};

/// `internal::TruncateString`: the first 4 * 1024 bytes of `string`.
///
/// The C++ returns a `std::string_view`, which can end inside a UTF-8 sequence.
/// The port returns bytes for the same reason.
pub fn truncate_string(string: &str) -> &[u8] {
    const MAX_BYTES: usize = 4 * 1024;
    let bytes = string.as_bytes();
    &bytes[..bytes.len().min(MAX_BYTES)]
}

/// `EnumTraits<blink::mojom::Modifier, liburlpattern::Modifier>::ToMojom`.
pub fn modifier_to_mojom(modifier: Modifier) -> wire::Modifier {
    match modifier {
        Modifier::ZeroOrMore => wire::Modifier::ZeroOrMore,
        Modifier::Optional => wire::Modifier::Optional,
        Modifier::OneOrMore => wire::Modifier::OneOrMore,
        Modifier::None => wire::Modifier::None,
    }
}

/// `StructTraits<SafeUrlPatternPartDataView, liburlpattern::Part>::pattern`:
/// the part itself, which is the pattern template.
pub fn safe_url_pattern_part_pattern(part: &Part) -> &Part {
    part
}

/// `StructTraits<SafeUrlPatternPartDataView, liburlpattern::Part>::modifier`.
pub fn safe_url_pattern_part_modifier(part: &Part) -> Modifier {
    part.modifier
}

/// `UnionTraits<PatternTemplateDataView, liburlpattern::Part>::GetTag`.
pub fn pattern_template_tag(part: &Part) -> PatternTemplateTag {
    third_party_blink_s3::safe_url_pattern_mojom_traits::pattern_template_get_tag(part)
}

/// `StructTraits<FixedPatternDataView, liburlpattern::Part>::value`.
pub fn fixed_pattern_value(part: &Part) -> &[u8] {
    truncate_string(&part.value)
}

/// `StructTraits<WildcardPatternDataView, liburlpattern::Part>::name`.
pub fn wildcard_pattern_name(part: &Part) -> &[u8] {
    truncate_string(&part.name)
}

/// `StructTraits<WildcardPatternDataView, liburlpattern::Part>::prefix`.
pub fn wildcard_pattern_prefix(part: &Part) -> &[u8] {
    truncate_string(&part.prefix)
}

/// `StructTraits<WildcardPatternDataView, liburlpattern::Part>::value`.
pub fn wildcard_pattern_value(part: &Part) -> &[u8] {
    truncate_string(&part.value)
}

/// `StructTraits<WildcardPatternDataView, liburlpattern::Part>::suffix`.
pub fn wildcard_pattern_suffix(part: &Part) -> &[u8] {
    truncate_string(&part.suffix)
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::protocol`.
pub fn protocol(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.protocol
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::username`.
pub fn username(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.username
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::password`.
pub fn password(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.password
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::hostname`.
pub fn hostname(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.hostname
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::port`.
pub fn port(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.port
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::pathname`.
pub fn pathname(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.pathname
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::search`.
pub fn search(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.search
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::hash`.
pub fn hash(pattern: &SafeUrlPattern<Part>) -> &[Part] {
    &pattern.hash
}

/// `StructTraits<SafeUrlPatternDataView, SafeUrlPattern>::options`.
pub fn options(pattern: &SafeUrlPattern<Part>) -> &SafeUrlPatternOptions {
    &pattern.options
}

/// `StructTraits<SafeUrlPatternOptionsDataView, SafeUrlPatternOptions>::ignore_case`.
pub fn ignore_case(options: &SafeUrlPatternOptions) -> bool {
    options.ignore_case
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_string_keeps_short_strings() {
        assert_eq!(b"abc", truncate_string("abc"));
    }

    #[test]
    fn truncate_string_cuts_at_4_kib() {
        let long = "a".repeat(5000);
        assert_eq!(4096, truncate_string(&long).len());
    }

    #[test]
    fn truncate_string_cuts_bytes_not_chars() {
        // "€" is three bytes, so the 4096 byte cut ends inside a character.
        let long = "€".repeat(3000);
        assert_eq!(4096, truncate_string(&long).len());
    }

    #[test]
    fn modifier_maps_each_value() {
        assert_eq!(
            wire::Modifier::ZeroOrMore,
            modifier_to_mojom(Modifier::ZeroOrMore)
        );
        assert_eq!(
            wire::Modifier::Optional,
            modifier_to_mojom(Modifier::Optional)
        );
        assert_eq!(
            wire::Modifier::OneOrMore,
            modifier_to_mojom(Modifier::OneOrMore)
        );
        assert_eq!(wire::Modifier::None, modifier_to_mojom(Modifier::None));
    }
}
