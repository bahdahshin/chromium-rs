// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/card_selection_info.{h,cc}`.

use std::collections::BTreeMap;

use components_prefs_s2::pref_service::PrefService;

use super::card_selection_signals::{CardSelectionSignals, EphemeralHomeModuleRank, SignalKey};
use crate::internal::metadata::feature_query::FeatureQuery;

/// `CardSelectionInfo::ShowResult`: where the card is placed, and the label of
/// its variation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowResult {
    /// Where the position of the card should be placed.
    pub position: EphemeralHomeModuleRank,
    /// The label of the variation of the card. When it is `None`, the backend
    /// uses the card name.
    pub result_label: Option<String>,
}

impl Default for ShowResult {
    /// The default position is `NotShown`, and the label is absent.
    fn default() -> Self {
        Self {
            position: EphemeralHomeModuleRank::NotShown,
            result_label: None,
        }
    }
}

impl ShowResult {
    /// Selects a position for the default label, the card name.
    pub fn with_position(position: EphemeralHomeModuleRank) -> Self {
        Self {
            position,
            result_label: None,
        }
    }

    /// Selects a position with the card label variation `result_label`.
    pub fn with_label(position: EphemeralHomeModuleRank, result_label: &str) -> Self {
        Self {
            position,
            result_label: Some(result_label.to_owned()),
        }
    }
}

/// `CardSelectionInfo`: the interface that each ephemeral card of the home
/// modules stack implements.
///
/// The C++ base class stores the card name. Here each card returns its name
/// from `card_name()`.
pub trait CardSelectionInfo {
    /// The name of the card, as given to the constructor in C++.
    fn card_name(&self) -> &str;

    /// The output labels, one for each variation of the card. By default the
    /// card name is the only label.
    fn output_labels(&mut self) -> Vec<String> {
        vec![self.card_name().to_owned()]
    }

    /// The feature queries of each signal key. They are processed and sent to
    /// `compute_card_result` to decide whether the card is shown.
    fn get_inputs(&mut self) -> BTreeMap<SignalKey, FeatureQuery>;

    /// The logic that decides whether the card is shown on the home modules.
    fn compute_card_result(&self, signals: &CardSelectionSignals<'_>) -> ShowResult;

    /// Called when the card is shown to the user. Cards override it to log the
    /// impression. The prefs may be absent.
    fn on_show(
        &mut self,
        _profile_prefs: Option<&PrefService>,
        _local_state: Option<&PrefService>,
    ) {
    }

    /// Called when the user interacts with the card, for example by a tap.
    /// Cards override it to record the interaction. The prefs may be absent.
    fn on_interact(
        &mut self,
        _profile_prefs: Option<&PrefService>,
        _local_state: Option<&PrefService>,
    ) {
    }
}
