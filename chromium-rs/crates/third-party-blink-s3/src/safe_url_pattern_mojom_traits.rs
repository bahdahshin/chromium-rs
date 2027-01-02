// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/safe_url_pattern_mojom_traits.cc`: the
//! traits that read `blink::SafeUrlPattern` from its mojom form.
//!
//! Two types have no generated code or library in the tree:
//! - the mojom structs of `third_party/blink/public/mojom/safe_url_pattern.mojom`
//!   are written in [`wire`], with the fields of that file;
//! - `liburlpattern::Part` is a third-party library that is not in the source
//!   tree, so [`Part`] is written with the fields that the traits set. Its
//!   strings are `String` because mojo `string` values are UTF-8.
//!
//! The DataView reads that can fail on a null struct cannot fail here, because
//! the mojom fields are not nullable in Rust.

use third_party_blink_s1::safe_url_pattern::{SafeUrlPattern, SafeUrlPatternOptions};

/// The mojom types of `safe_url_pattern.mojom`.
pub mod wire {
    /// `blink::mojom::SafeUrlPattern`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct SafeUrlPattern {
        pub protocol: Vec<SafeUrlPatternPart>,
        pub username: Vec<SafeUrlPatternPart>,
        pub password: Vec<SafeUrlPatternPart>,
        pub hostname: Vec<SafeUrlPatternPart>,
        pub port: Vec<SafeUrlPatternPart>,
        pub pathname: Vec<SafeUrlPatternPart>,
        pub search: Vec<SafeUrlPatternPart>,
        pub hash: Vec<SafeUrlPatternPart>,
        pub options: SafeUrlPatternOptions,
    }

    /// `blink::mojom::SafeUrlPatternOptions`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct SafeUrlPatternOptions {
        pub ignore_case: bool,
    }

    /// `blink::mojom::FixedPattern`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct FixedPattern {
        pub value: String,
    }

    /// `blink::mojom::WildcardPattern`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct WildcardPattern {
        pub name: String,
        pub prefix: String,
        pub value: String,
        pub suffix: String,
    }

    /// `blink::mojom::PatternTemplate`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum PatternTemplate {
        Fixed(FixedPattern),
        FullWildcard(WildcardPattern),
        SegmentWildcard(WildcardPattern),
    }

    /// `blink::mojom::Modifier`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Modifier {
        ZeroOrMore,
        Optional,
        OneOrMore,
        None,
    }

    /// `blink::mojom::SafeUrlPatternPart`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct SafeUrlPatternPart {
        pub pattern: PatternTemplate,
        pub modifier: Modifier,
    }
}

/// `liburlpattern::PartType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PartType {
    #[default]
    Fixed,
    Regex,
    SegmentWildcard,
    FullWildcard,
}

/// `liburlpattern::Modifier`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modifier {
    ZeroOrMore,
    Optional,
    OneOrMore,
    #[default]
    None,
}

/// `liburlpattern::Part`: the fields that the traits set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub prefix: String,
    pub value: String,
    pub suffix: String,
    pub part_type: PartType,
    pub modifier: Modifier,
}

/// The tag of `blink::mojom::PatternTemplate`, as `GetTag` returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternTemplateTag {
    Fixed,
    FullWildcard,
    SegmentWildcard,
}

/// `EnumTraits<blink::mojom::Modifier, liburlpattern::Modifier>::FromMojom`.
pub fn modifier_from_mojom(data: wire::Modifier) -> Modifier {
    match data {
        wire::Modifier::ZeroOrMore => Modifier::ZeroOrMore,
        wire::Modifier::Optional => Modifier::Optional,
        wire::Modifier::OneOrMore => Modifier::OneOrMore,
        wire::Modifier::None => Modifier::None,
    }
}

/// `StructTraits<FixedPatternDataView, liburlpattern::Part>::Read`.
pub fn fixed_pattern_read(data: &wire::FixedPattern, out: &mut Part) -> bool {
    out.value = data.value.clone();
    true
}

/// `StructTraits<WildcardPatternDataView, liburlpattern::Part>::Read`.
pub fn wildcard_pattern_read(data: &wire::WildcardPattern, out: &mut Part) -> bool {
    out.name = data.name.clone();
    out.prefix = data.prefix.clone();
    out.value = data.value.clone();
    out.suffix = data.suffix.clone();
    true
}

/// `UnionTraits<PatternTemplateDataView, liburlpattern::Part>::GetTag`.
///
/// # Panics
///
/// Panics for a regular expression part, where the C++ `NOTREACHED()` is.
pub fn pattern_template_get_tag(value: &Part) -> PatternTemplateTag {
    match value.part_type {
        PartType::Fixed => PatternTemplateTag::Fixed,
        PartType::FullWildcard => PatternTemplateTag::FullWildcard,
        PartType::SegmentWildcard => PatternTemplateTag::SegmentWildcard,
        PartType::Regex => unreachable!("NOTREACHED: a regular expression part has no tag"),
    }
}

/// `UnionTraits<PatternTemplateDataView, liburlpattern::Part>::Read`. As in
/// C++, `out` is replaced by a new part with the read fields and the type of
/// the tag.
pub fn pattern_template_read(data: &wire::PatternTemplate, out: &mut Part) -> bool {
    let mut part = Part::default();
    match data {
        wire::PatternTemplate::Fixed(fixed) => {
            if !fixed_pattern_read(fixed, &mut part) {
                return false;
            }
            part.part_type = PartType::Fixed;
        }
        wire::PatternTemplate::FullWildcard(wildcard) => {
            if !wildcard_pattern_read(wildcard, &mut part) {
                return false;
            }
            part.part_type = PartType::FullWildcard;
        }
        wire::PatternTemplate::SegmentWildcard(wildcard) => {
            if !wildcard_pattern_read(wildcard, &mut part) {
                return false;
            }
            part.part_type = PartType::SegmentWildcard;
        }
    }
    *out = part;
    true
}

/// `StructTraits<SafeUrlPatternPartDataView, liburlpattern::Part>::Read`.
pub fn safe_url_pattern_part_read(data: &wire::SafeUrlPatternPart, out: &mut Part) -> bool {
    let mut part = Part::default();
    if !pattern_template_read(&data.pattern, &mut part) {
        return false;
    }
    out.name = part.name;
    out.prefix = part.prefix;
    out.value = part.value;
    out.suffix = part.suffix;
    out.part_type = part.part_type;
    out.modifier = modifier_from_mojom(data.modifier);
    true
}

/// Reads one component: the parts replace the old ones, and the first part
/// that fails makes the whole read fail.
fn parts_read(data: &[wire::SafeUrlPatternPart]) -> Option<Vec<Part>> {
    let mut parts = Vec::with_capacity(data.len());
    for item in data {
        let mut part = Part::default();
        if !safe_url_pattern_part_read(item, &mut part) {
            return None;
        }
        parts.push(part);
    }
    Some(parts)
}

/// `StructTraits<SafeUrlPatternDataView, blink::SafeUrlPattern>::Read`. The
/// components are read in the order of the mojom struct, and `out` is changed
/// only where a component reads.
pub fn safe_url_pattern_read(data: &wire::SafeUrlPattern, out: &mut SafeUrlPattern<Part>) -> bool {
    let Some(protocol) = parts_read(&data.protocol) else {
        return false;
    };
    let Some(username) = parts_read(&data.username) else {
        return false;
    };
    let Some(password) = parts_read(&data.password) else {
        return false;
    };
    let Some(hostname) = parts_read(&data.hostname) else {
        return false;
    };
    let Some(port) = parts_read(&data.port) else {
        return false;
    };
    let Some(pathname) = parts_read(&data.pathname) else {
        return false;
    };
    let Some(search) = parts_read(&data.search) else {
        return false;
    };
    let Some(hash) = parts_read(&data.hash) else {
        return false;
    };
    out.protocol = protocol;
    out.username = username;
    out.password = password;
    out.hostname = hostname;
    out.port = port;
    out.pathname = pathname;
    out.search = search;
    out.hash = hash;
    out.options = options_read(&data.options);
    true
}

/// `StructTraits<SafeUrlPatternOptionsDataView, blink::SafeUrlPatternOptions>::Read`.
pub fn options_read(data: &wire::SafeUrlPatternOptions) -> SafeUrlPatternOptions {
    SafeUrlPatternOptions {
        ignore_case: data.ignore_case,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(value: &str) -> wire::SafeUrlPatternPart {
        wire::SafeUrlPatternPart {
            pattern: wire::PatternTemplate::Fixed(wire::FixedPattern {
                value: value.to_owned(),
            }),
            modifier: wire::Modifier::None,
        }
    }

    #[test]
    fn fixed_part_keeps_value_and_modifier() {
        let data = wire::SafeUrlPatternPart {
            pattern: wire::PatternTemplate::Fixed(wire::FixedPattern {
                value: "example.com".to_owned(),
            }),
            modifier: wire::Modifier::Optional,
        };
        let mut out = Part::default();
        assert!(safe_url_pattern_part_read(&data, &mut out));
        assert_eq!(out.value, "example.com");
        assert_eq!(out.part_type, PartType::Fixed);
        assert_eq!(out.modifier, Modifier::Optional);
        assert_eq!(pattern_template_get_tag(&out), PatternTemplateTag::Fixed);
    }

    #[test]
    fn wildcard_part_has_type_and_fields() {
        let wildcard = wire::WildcardPattern {
            name: "id".to_owned(),
            prefix: "/".to_owned(),
            value: "[^/]+?".to_owned(),
            suffix: ".json".to_owned(),
        };
        let data = wire::SafeUrlPatternPart {
            pattern: wire::PatternTemplate::SegmentWildcard(wildcard),
            modifier: wire::Modifier::OneOrMore,
        };
        let mut out = Part::default();
        assert!(safe_url_pattern_part_read(&data, &mut out));
        assert_eq!(out.name, "id");
        assert_eq!(out.prefix, "/");
        assert_eq!(out.suffix, ".json");
        assert_eq!(out.part_type, PartType::SegmentWildcard);
        assert_eq!(out.modifier, Modifier::OneOrMore);
        assert_eq!(
            pattern_template_get_tag(&out),
            PatternTemplateTag::SegmentWildcard
        );
    }

    #[test]
    fn whole_pattern_reads_every_component() {
        let data = wire::SafeUrlPattern {
            protocol: vec![fixed("https")],
            pathname: vec![fixed("/a")],
            options: wire::SafeUrlPatternOptions { ignore_case: true },
            ..Default::default()
        };
        let mut out = SafeUrlPattern::<Part>::default();
        assert!(safe_url_pattern_read(&data, &mut out));
        assert_eq!(out.protocol.len(), 1);
        assert_eq!(out.protocol[0].value, "https");
        assert_eq!(out.pathname[0].value, "/a");
        assert!(out.hostname.is_empty());
        assert!(out.options.ignore_case);
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn regex_part_has_no_tag() {
        let part = Part {
            part_type: PartType::Regex,
            ..Default::default()
        };
        let _ = pattern_template_get_tag(&part);
    }
}
