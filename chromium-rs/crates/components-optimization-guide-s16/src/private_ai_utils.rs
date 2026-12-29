// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/private_ai_utils.{h,cc}`.

use chromium_base::feature::FeatureList;
use chromium_proto::components::optimization_guide::proto::model_execution::{
    ExecuteRequest, PrivateExecuteRequest,
};
use chromium_proto::components::private_ai::proto::private_ai::{FeatureName, PaicMessage};
use components_variations_s3::variations_associated_data::{
    IdCollectionKey, IdCollectionKeySet, VariationID,
};

use components_optimization_guide_s7::model_execution_features::PRIVATE_EXECUTE_REQUEST;

/// `PopulatePaicMessage`: sets `feature_name` and `execute_request` on
/// `paic_message`.
///
/// If the `PrivateExecuteRequest` feature is enabled, the request is wrapped in
/// a `PrivateExecuteRequest` with the variation IDs of the web properties
/// collections. Otherwise it is set directly on `execute_request_ext`.
///
/// The variation IDs come from the global `VariationsIdsProvider` instance. When
/// no instance exists, no variation IDs are added.
pub fn populate_paic_message(
    feature_list: &FeatureList,
    feature_name: FeatureName,
    execute_request: &ExecuteRequest,
    paic_message: &mut PaicMessage,
) {
    populate_paic_message_with_variations(
        feature_list,
        feature_name,
        execute_request,
        paic_message,
        &web_properties_variations(),
    );
}

/// The variation IDs of the four web-properties collections, as the C++
/// `VariationsIdsProvider::GetVariationsVector` returns them for
/// `kWebPropertiesKeys`. Empty when no provider instance exists.
fn web_properties_variations() -> Vec<VariationID> {
    let keys: [IdCollectionKey; 4] = [
        IdCollectionKey::GoogleWebPropertiesAnyContext,
        IdCollectionKey::GoogleWebPropertiesFirstParty,
        IdCollectionKey::GoogleWebPropertiesTriggerAnyContext,
        IdCollectionKey::GoogleWebPropertiesTriggerFirstParty,
    ];
    let mut set = IdCollectionKeySet::new();
    for key in keys {
        set.put(key);
    }
    match chromeos_ash_s23::variations_ids_provider::VariationsIdsProvider::get_instance() {
        Some(provider) => provider.get_variations_vector(set),
        None => Vec::new(),
    }
}

/// `PopulatePaicMessage` with the variation IDs given by the caller. The
/// variation IDs are added in the order given.
pub fn populate_paic_message_with_variations(
    feature_list: &FeatureList,
    feature_name: FeatureName,
    execute_request: &ExecuteRequest,
    paic_message: &mut PaicMessage,
    variations: &[VariationID],
) {
    paic_message.feature_name = Some(feature_name);
    if feature_list.is_enabled(&PRIVATE_EXECUTE_REQUEST) {
        let private_execute_request = paic_message
            .private_execute_request_ext
            .get_or_insert_with(PrivateExecuteRequest::default);
        private_execute_request.request = Some(execute_request.clone());
        for variation in variations {
            private_execute_request.variations.push(*variation);
        }
    } else {
        paic_message.execute_request_ext = Some(execute_request.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ExecuteRequest {
        ExecuteRequest::default()
    }

    #[test]
    fn wraps_request_when_feature_enabled() {
        let features = FeatureList::default();
        let mut paic = PaicMessage::default();
        populate_paic_message_with_variations(
            &features,
            FeatureName::default(),
            &request(),
            &mut paic,
            &[1, 2],
        );
        assert!(paic.execute_request_ext.is_none());
        let wrapped = paic
            .private_execute_request_ext
            .as_ref()
            .expect("wrapped in PrivateExecuteRequest");
        assert_eq!(wrapped.request.as_ref(), Some(&request()));
        assert_eq!(wrapped.variations, vec![1, 2]);
    }

    #[test]
    fn sets_request_directly_when_feature_disabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&PRIVATE_EXECUTE_REQUEST, false);
        let mut paic = PaicMessage::default();
        populate_paic_message_with_variations(
            &features,
            FeatureName::default(),
            &request(),
            &mut paic,
            &[7],
        );
        assert!(paic.private_execute_request_ext.is_none());
        assert_eq!(paic.execute_request_ext, Some(request()));
    }

    #[test]
    fn sets_feature_name() {
        let features = FeatureList::default();
        let mut paic = PaicMessage::default();
        populate_paic_message_with_variations(
            &features,
            FeatureName::default(),
            &request(),
            &mut paic,
            &[],
        );
        assert_eq!(paic.feature_name, Some(FeatureName::default()));
    }
}
