// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/preloading/preloading`: the predictors of the content
//! triggering mechanisms, and the names of the preloading types.
//!
//! The values are persisted to logs, so they are never renumbered. The
//! predictors of content are between 50 and 99.

use content_public_s1::preloading::{PreloadingPredictor, PreloadingType};
use content_public_s2::preloading_trigger_type::PreloadingTriggerType;

/// `content_preloading_predictor`: the predictors of the content triggers.
pub mod content_preloading_predictor {
    use content_public_s1::preloading::PreloadingPredictor;

    /// A speculation rule, for the `SpeculationRules` predictor.
    pub const SPECULATION_RULES: PreloadingPredictor =
        PreloadingPredictor::new(50, "SpeculationRules");
    /// A mouse down of the mouse back button.
    pub const MOUSE_BACK_BUTTON: PreloadingPredictor =
        PreloadingPredictor::new(51, "MouseBackButton");
    /// Speculation rules injected from an isolated world, such as an extension.
    pub const SPECULATION_RULES_FROM_ISOLATED_WORLD: PreloadingPredictor =
        PreloadingPredictor::new(52, "SpeculationRulesFromIsolatedWorld");
    /// Speculation rules injected by the browser as part of the auto speculation
    /// rules feature.
    pub const SPECULATION_RULES_FROM_AUTO_SPECULATION_RULES: PreloadingPredictor =
        PreloadingPredictor::new(53, "SpeculationRulesFromAutoSpeculationRules");
}

/// `PreloadingTypeToString`: the name of the preloading type.
pub fn preloading_type_to_string(preloading_type: PreloadingType) -> &'static str {
    match preloading_type {
        PreloadingType::Unspecified => "Unspecified",
        PreloadingType::Preconnect => "Preconnect",
        PreloadingType::Prefetch => "Prefetch",
        PreloadingType::Prerender => "Prerender",
        PreloadingType::NoStatePrefetch => "NoStatePrefetch",
        PreloadingType::PrerenderUntilScript => "PrerenderUntilScript",
    }
}

/// `GetPredictorForPreloadingTriggerType`: the predictor of a trigger type.
///
/// # Panics
///
/// Panics for the embedder trigger, which the speculation rules path does not
/// use, as the C++ `NOTREACHED` does.
pub fn get_predictor_for_preloading_trigger_type(
    trigger_type: PreloadingTriggerType,
) -> PreloadingPredictor {
    match trigger_type {
        PreloadingTriggerType::kSpeculationRule => content_preloading_predictor::SPECULATION_RULES,
        PreloadingTriggerType::kSpeculationRuleFromIsolatedWorld => {
            content_preloading_predictor::SPECULATION_RULES_FROM_ISOLATED_WORLD
        }
        PreloadingTriggerType::kSpeculationRuleFromAutoSpeculationRules => {
            content_preloading_predictor::SPECULATION_RULES_FROM_AUTO_SPECULATION_RULES
        }
        PreloadingTriggerType::kEmbedder => {
            panic!("GetPredictorForPreloadingTriggerType is not used for the embedder trigger")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predictors_keep_their_values() {
        assert_eq!(
            50,
            content_preloading_predictor::SPECULATION_RULES.ukm_value()
        );
        assert_eq!(
            "SpeculationRules",
            content_preloading_predictor::SPECULATION_RULES.name()
        );
        assert_eq!(
            51,
            content_preloading_predictor::MOUSE_BACK_BUTTON.ukm_value()
        );
        assert_eq!(
            52,
            content_preloading_predictor::SPECULATION_RULES_FROM_ISOLATED_WORLD.ukm_value()
        );
        assert_eq!(
            53,
            content_preloading_predictor::SPECULATION_RULES_FROM_AUTO_SPECULATION_RULES.ukm_value()
        );
    }

    #[test]
    fn type_names() {
        assert_eq!(
            "Unspecified",
            preloading_type_to_string(PreloadingType::Unspecified)
        );
        assert_eq!(
            "Preconnect",
            preloading_type_to_string(PreloadingType::Preconnect)
        );
        assert_eq!(
            "Prefetch",
            preloading_type_to_string(PreloadingType::Prefetch)
        );
        assert_eq!(
            "Prerender",
            preloading_type_to_string(PreloadingType::Prerender)
        );
        assert_eq!(
            "NoStatePrefetch",
            preloading_type_to_string(PreloadingType::NoStatePrefetch)
        );
        assert_eq!(
            "PrerenderUntilScript",
            preloading_type_to_string(PreloadingType::PrerenderUntilScript)
        );
    }

    #[test]
    fn trigger_types_map_to_predictors() {
        assert_eq!(
            content_preloading_predictor::SPECULATION_RULES.ukm_value(),
            get_predictor_for_preloading_trigger_type(PreloadingTriggerType::kSpeculationRule)
                .ukm_value()
        );
        assert_eq!(
            52,
            get_predictor_for_preloading_trigger_type(
                PreloadingTriggerType::kSpeculationRuleFromIsolatedWorld
            )
            .ukm_value()
        );
    }

    #[test]
    #[should_panic]
    fn embedder_trigger_panics() {
        let _ = get_predictor_for_preloading_trigger_type(PreloadingTriggerType::kEmbedder);
    }
}
