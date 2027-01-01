// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/preloading/speculation_rules/speculation_rules_tags`: the
//! tags of the speculation rules that were triggered. See the explainer:
//! https://github.com/WICG/nav-speculation/blob/main/speculation-rules-tags.md

use std::collections::BTreeSet;

use net_http_s1::structured_headers::{
    serialize_list, BareItem, ParameterizedItem, ParameterizedMember,
};

/// `content::SpeculationRulesTags`. The tags are kept sorted and without
/// duplicates, as `base::flat_set` keeps them. `has_null` records a null tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeculationRulesTags {
    tags: BTreeSet<String>,
    has_null: bool,
}

impl Default for SpeculationRulesTags {
    /// `SpeculationRulesTags()`: the null tag only.
    fn default() -> Self {
        Self {
            tags: BTreeSet::new(),
            has_null: true,
        }
    }
}

impl SpeculationRulesTags {
    /// `SpeculationRulesTags(const std::vector<std::optional<std::string>>& tags)`.
    /// A `None` entry is a null tag.
    pub fn new(tags: &[Option<String>]) -> Self {
        let mut has_null = false;
        let mut set = BTreeSet::new();
        for tag in tags {
            match tag {
                Some(tag) => {
                    set.insert(tag.clone());
                }
                None => has_null = true,
            }
        }
        Self {
            tags: set,
            has_null,
        }
    }

    /// `ConvertStringToHeaderString()`: the tags as a structured-headers list. The
    /// null tag is the token `null`, and each tag is a string.
    ///
    /// # Panics
    ///
    /// Panics when a tag has a character that is not printable ASCII, as the C++
    /// `CHECK` does.
    pub fn convert_string_to_header_string(&self) -> Option<String> {
        let mut tag_list = Vec::with_capacity(self.tags.len() + usize::from(self.has_null));
        if self.has_null {
            tag_list.push(ParameterizedMember::Item(ParameterizedItem {
                item: BareItem::Token("null".to_string()),
                params: Vec::new(),
            }));
        }
        for tag in &self.tags {
            assert!(
                tag.bytes().all(|byte| (b' '..=b'~').contains(&byte)),
                "speculation rules tags must be printable ASCII"
            );
            tag_list.push(ParameterizedMember::Item(ParameterizedItem {
                item: BareItem::String(tag.clone()),
                params: Vec::new(),
            }));
        }
        serialize_list(&tag_list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `TestTags`: the header string of `tags` is `expected`.
    fn test_tags(tags: &[Option<&str>], expected: &str) {
        let tags: Vec<Option<String>> = tags.iter().map(|tag| tag.map(str::to_string)).collect();
        assert_eq!(
            Some(expected.to_string()),
            SpeculationRulesTags::new(&tags).convert_string_to_header_string()
        );
    }

    // Each string tag should be wrapped with double quotes during parsing.
    #[test]
    fn basic() {
        test_tags(&[Some(r"my-rules")], r#""my-rules""#);
        test_tags(
            &[Some(r"my-rules1"), Some(r"my-rules2")],
            r#""my-rules1", "my-rules2""#,
        );
    }

    // No tags should be parsed as null token.
    #[test]
    fn no_tags() {
        test_tags(&[None], r"null");
        test_tags(&[None, Some(r"my-rules")], r#"null, "my-rules""#);
        test_tags(
            &[None, Some(r"my-rules"), Some(r"null")],
            r#"null, "my-rules", "null""#,
        );
    }

    // A double quote should be converted to \" during parsing.
    #[test]
    fn double_quote() {
        test_tags(&[Some(r#"""#)], r#""\"""#);
        test_tags(&[Some(r#""""#)], r#""\"\"""#);
        test_tags(&[Some(r#"my"rules"#)], r#""my\"rules""#);
        test_tags(&[Some(r"my-rules"), Some(r#"""#)], r#""\"", "my-rules""#);
    }

    // A backslash should be converted to \\ during parsing.
    #[test]
    fn back_slash() {
        test_tags(&[Some(r"\")], r#""\\""#);
        test_tags(&[Some(r"\\")], r#""\\\\""#);
        test_tags(&[Some(r"my\rules")], r#""my\\rules""#);
        test_tags(&[Some(r"my-rules"), Some(r"\")], r#""\\", "my-rules""#);
    }

    #[test]
    fn duplicate() {
        test_tags(
            &[None, Some(r"my-rules"), Some(r"my-rules")],
            r#"null, "my-rules""#,
        );
        test_tags(&[None, None, Some(r"my-rules")], r#"null, "my-rules""#);
    }

    #[test]
    fn sort() {
        test_tags(
            &[
                Some(r"def"),
                Some(r"jkl"),
                Some(r"def"),
                Some(r"null"),
                None,
                Some(r"abc"),
                None,
                Some(r"ghi"),
            ],
            r#"null, "abc", "def", "ghi", "jkl", "null""#,
        );
    }

    #[test]
    fn default_has_only_the_null_tag() {
        let tags = SpeculationRulesTags::default();
        assert_eq!(
            Some("null".to_string()),
            tags.convert_string_to_header_string()
        );
    }

    #[test]
    #[should_panic]
    fn non_ascii_tag_panics() {
        let tags = SpeculationRulesTags::new(&[Some("\u{e9}".to_string())]);
        let _ = tags.convert_string_to_header_string();
    }
}
