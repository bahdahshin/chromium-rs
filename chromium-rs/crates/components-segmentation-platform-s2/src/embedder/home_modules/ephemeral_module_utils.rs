// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/ephemeral_module_utils.{h,cc}`.

use chromium_base::feature::FeatureList;

use super::card_selection_info::ShowResult;
use super::card_selection_signals::EphemeralHomeModuleRank;
use crate::public::features::{
    EPHEMERAL_CARD_RANKER_FORCE_HIDE_CARD_PARAM, EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
    SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
};

/// `GetForcedEphemeralModuleShowResult`: the result of the ephemeral module that
/// is forced to show or to hide, if any. The field trial parameters are read
/// from `features`.
///
/// The C++ Android branch, which places a forced card last, is not ported. This
/// port is for Linux, where a forced card is placed on top.
pub fn get_forced_ephemeral_module_show_result(features: &FeatureList) -> Option<ShowResult> {
    // A parameter that is not set, or a disabled feature, gives "".
    let force_show_param = features
        .param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
        )
        .unwrap_or("");
    if !force_show_param.is_empty() {
        return Some(ShowResult::with_label(
            EphemeralHomeModuleRank::Top,
            force_show_param,
        ));
    }

    let force_hide_param = features
        .param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_HIDE_CARD_PARAM,
        )
        .unwrap_or("");
    if !force_hide_param.is_empty() {
        return Some(ShowResult::with_label(
            EphemeralHomeModuleRank::NotShown,
            force_hide_param,
        ));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_forced_result_without_params() {
        assert_eq!(
            get_forced_ephemeral_module_show_result(&FeatureList::default()),
            None
        );
    }

    #[test]
    fn forced_show_is_on_top_with_its_label() {
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
            "lens_ephemeral_module",
        );
        assert_eq!(
            get_forced_ephemeral_module_show_result(&features),
            Some(ShowResult::with_label(
                EphemeralHomeModuleRank::Top,
                "lens_ephemeral_module"
            ))
        );
    }

    #[test]
    fn forced_hide_is_not_shown_with_its_label() {
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_HIDE_CARD_PARAM,
            "gemini_ephemeral_module",
        );
        assert_eq!(
            get_forced_ephemeral_module_show_result(&features),
            Some(ShowResult::with_label(
                EphemeralHomeModuleRank::NotShown,
                "gemini_ephemeral_module"
            ))
        );
    }

    #[test]
    fn show_wins_over_hide() {
        let mut features = FeatureList::default();
        features.set_enabled(&SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER, true);
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
            "shown",
        );
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_HIDE_CARD_PARAM,
            "hidden",
        );
        assert_eq!(
            get_forced_ephemeral_module_show_result(&features),
            Some(ShowResult::with_label(
                EphemeralHomeModuleRank::Top,
                "shown"
            ))
        );
    }

    #[test]
    fn params_of_a_disabled_feature_are_ignored() {
        // The feature is off by default on Linux, so its parameters are not read.
        let mut features = FeatureList::default();
        features.set_param(
            &SEGMENTATION_PLATFORM_EPHEMERAL_CARD_RANKER,
            EPHEMERAL_CARD_RANKER_FORCE_SHOW_CARD_PARAM,
            "shown",
        );
        assert_eq!(get_forced_ephemeral_module_show_result(&features), None);
    }
}
