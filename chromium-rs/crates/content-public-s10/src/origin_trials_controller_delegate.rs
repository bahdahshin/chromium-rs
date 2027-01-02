// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/origin_trials_controller_delegate.h`.

use chromium_base::time::Time;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::origin_trial_status_change_details::OriginTrialStatusChangeDetails;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s3::origin::Origin;

/// `OriginTrialsControllerDelegate::Observer`: a `base::CheckedObserver`.
pub trait OriginTrialsObserver {
    /// `OnStatusChanged(details)`.
    fn on_status_changed(&self, details: &OriginTrialStatusChangeDetails);
    /// `OnPersistedTokensCleared()`.
    fn on_persisted_tokens_cleared(&self);
    /// `trial_name()`.
    fn trial_name(&self) -> String;
}

/// `content::OriginTrialsControllerDelegate`.
pub trait OriginTrialsControllerDelegate {
    /// `blink::mojom::OriginTrialFeature`. The mojom enum is not generated in
    /// this slice, so it is an associated type.
    type Feature: Copy;

    /// `AddObserver(observer)`. The default does nothing, as in C++.
    fn add_observer(&self, _observer: Rc<dyn OriginTrialsObserver>) {}
    /// `RemoveObserver(observer)`. The default does nothing, as in C++.
    fn remove_observer(&self, _observer: &Rc<dyn OriginTrialsObserver>) {}
    /// `PersistTrialsFromTokens(origin, partition_origin, header_tokens,
    /// current_time, source_id)`. The tokens are the bytes of the header values.
    fn persist_trials_from_tokens(
        &self,
        origin: &Origin,
        partition_origin: &Origin,
        header_tokens: &[Vec<u8>],
        current_time: Time,
        source_id: Option<SourceId>,
    );
    /// `PersistAdditionalTrialsFromTokens(...)`.
    fn persist_additional_trials_from_tokens(
        &self,
        origin: &Origin,
        partition_origin: &Origin,
        script_origins: &[Origin],
        tokens: &[Vec<u8>],
        current_time: Time,
        source_id: Option<SourceId>,
    );
    /// `IsFeaturePersistedForOrigin(origin, partition_origin, feature,
    /// current_time)`.
    fn is_feature_persisted_for_origin(
        &self,
        origin: &Origin,
        partition_origin: &Origin,
        feature: Self::Feature,
        current_time: Time,
    ) -> bool;
    /// `GetPersistedTrialsForOrigin(origin, partition_origin, current_time)`.
    fn get_persisted_trials_for_origin(
        &self,
        origin: &Origin,
        partition_origin: &Origin,
        current_time: Time,
    ) -> BTreeSet<String>;
    /// `ClearPersistedTokens()`.
    fn clear_persisted_tokens(&self);
}
