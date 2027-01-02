// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/preloading/preloading_trigger_type_impl.{h,cc}`.

use content_public_s2::preloading_trigger_type::PreloadingTriggerType;

/// `blink::mojom::SpeculationInjectionType`. The blink mojom enum is not in
/// `chromium-mojom`, so it is defined here with the C++ names and order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum SpeculationInjectionType {
    kNone,
    kMainWorldScript,
    kIsolatedWorldScript,
    kAutoSpeculationRules,
}

/// `PreloadingTriggerTypeFromSpeculationInjectionType`.
pub fn preloading_trigger_type_from_speculation_injection_type(
    injection_type: SpeculationInjectionType,
) -> PreloadingTriggerType {
    match injection_type {
        SpeculationInjectionType::kNone | SpeculationInjectionType::kMainWorldScript => {
            PreloadingTriggerType::kSpeculationRule
        }
        SpeculationInjectionType::kIsolatedWorldScript => {
            PreloadingTriggerType::kSpeculationRuleFromIsolatedWorld
        }
        SpeculationInjectionType::kAutoSpeculationRules => {
            PreloadingTriggerType::kSpeculationRuleFromAutoSpeculationRules
        }
    }
}

/// `IsSpeculationRuleType`: true for the three `kSpeculationRule*` types.
pub fn is_speculation_rule_type(r#type: PreloadingTriggerType) -> bool {
    match r#type {
        PreloadingTriggerType::kSpeculationRule
        | PreloadingTriggerType::kSpeculationRuleFromIsolatedWorld
        | PreloadingTriggerType::kSpeculationRuleFromAutoSpeculationRules => true,
        PreloadingTriggerType::kEmbedder => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_each_injection_type() {
        assert_eq!(
            preloading_trigger_type_from_speculation_injection_type(
                SpeculationInjectionType::kNone
            ),
            PreloadingTriggerType::kSpeculationRule
        );
        assert_eq!(
            preloading_trigger_type_from_speculation_injection_type(
                SpeculationInjectionType::kMainWorldScript
            ),
            PreloadingTriggerType::kSpeculationRule
        );
        assert_eq!(
            preloading_trigger_type_from_speculation_injection_type(
                SpeculationInjectionType::kIsolatedWorldScript
            ),
            PreloadingTriggerType::kSpeculationRuleFromIsolatedWorld
        );
        assert_eq!(
            preloading_trigger_type_from_speculation_injection_type(
                SpeculationInjectionType::kAutoSpeculationRules
            ),
            PreloadingTriggerType::kSpeculationRuleFromAutoSpeculationRules
        );
    }

    #[test]
    fn only_speculation_rule_types_are_speculation_rules() {
        assert!(is_speculation_rule_type(
            PreloadingTriggerType::kSpeculationRule
        ));
        assert!(is_speculation_rule_type(
            PreloadingTriggerType::kSpeculationRuleFromIsolatedWorld
        ));
        assert!(is_speculation_rule_type(
            PreloadingTriggerType::kSpeculationRuleFromAutoSpeculationRules
        ));
        assert!(!is_speculation_rule_type(PreloadingTriggerType::kEmbedder));
    }
}
