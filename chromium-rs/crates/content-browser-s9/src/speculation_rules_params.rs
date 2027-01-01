// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/speculation_rules/speculation_rules_params.h`
//! and `.cc`.
//!
//! The two enums of `blink/public/mojom/speculation_rules/speculation_rules.mojom`
//! that this file uses are written here, with the values of that file, since
//! no crate has the generated bindings for that mojom file.

use content_browser_s5::speculation_rules_tags::SpeculationRulesTags;

/// `blink::mojom::SpeculationTargetHint`: the proposed navigable name hint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SpeculationTargetHint {
    /// `kNoHint`.
    #[default]
    NoHint,
    /// `kBlank`.
    Blank,
    /// `kSelf`.
    SelfHint,
}

/// `blink::mojom::SpeculationEagerness`. The values are persisted to logs and
/// are not renumbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SpeculationEagerness {
    /// `kConservative`.
    #[default]
    Conservative = 0,
    /// `kModerate`.
    Moderate = 1,
    /// `kImmediate`.
    Immediate = 2,
    /// `kEager`. It is less eager than `kImmediate`, though it has the larger
    /// number.
    Eager = 3,
}

/// `content::SpeculationRulesParams`: the target hint, eagerness and tags of a
/// speculation rule.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpeculationRulesParams {
    /// The navigable name hint.
    pub target_hint: SpeculationTargetHint,
    /// How eager the speculation is.
    pub eagerness: SpeculationEagerness,
    /// The tags of the rule.
    pub tags: SpeculationRulesTags,
}

impl SpeculationRulesParams {
    /// Creates params with the given target hint, eagerness and tags.
    pub fn new(
        target_hint: SpeculationTargetHint,
        eagerness: SpeculationEagerness,
        tags: SpeculationRulesTags,
    ) -> Self {
        Self {
            target_hint,
            eagerness,
            tags,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let params = SpeculationRulesParams::default();
        assert_eq!(SpeculationTargetHint::NoHint, params.target_hint);
        assert_eq!(SpeculationEagerness::Conservative, params.eagerness);
        assert_eq!(SpeculationRulesTags::default(), params.tags);
    }

    #[test]
    fn eagerness_values_are_stable() {
        assert_eq!(0, SpeculationEagerness::Conservative as i32);
        assert_eq!(1, SpeculationEagerness::Moderate as i32);
        assert_eq!(2, SpeculationEagerness::Immediate as i32);
        assert_eq!(3, SpeculationEagerness::Eager as i32);
    }

    #[test]
    fn constructor_keeps_values() {
        let params = SpeculationRulesParams::new(
            SpeculationTargetHint::Blank,
            SpeculationEagerness::Eager,
            SpeculationRulesTags::new(&[Some("a".to_owned())]),
        );
        assert_eq!(SpeculationTargetHint::Blank, params.target_hint);
        assert_eq!(SpeculationEagerness::Eager, params.eagerness);
        assert_eq!(
            SpeculationRulesTags::new(&[Some("a".to_owned())]),
            params.tags
        );
        assert_ne!(SpeculationRulesParams::default(), params);
    }
}
