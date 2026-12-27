// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `variations_seed_processor_unittest.cc`, part two: the layers with
//! bad or duplicate parts, the features shared by two studies, and the
//! low anonymity of the studies with Google Groups and enterprise filters.

use super::*;
use chromium_proto::components::variations::proto::study::{Study_ActivationType, Study_Platform};

use crate::variations_layers::InvalidLayerReason;

typed_test!(layer_with_default_entropy, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 8000);
    // Member which should get chosen by the default high entropy source (which
    // defaults to half of the num_slots in tests).
    {
        let mut member = new_member(0xDEAD);
        member.slots.push(slot(0, 7900));
        layer.members.push(member);
    }
    // Member with few slots.
    {
        let mut member = new_member(0xBEEF);
        member.slots.push(slot(7901, 7999));
        layer.members.push(member);
    }
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[0xDEAD]));
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    if f.has_high_entropy() {
        // The high entropy source should select slot 0, which should select the
        // member 0xDEAD and activate the study.
        assert!(f.is_trial_active("Study1"));
    } else {
        // The low entropy source should select slot 7999, which should NOT
        // select the member 0xDEAD, so the study will be inactive.
        assert!(!f.is_trial_active("Study1"));
    }
});

typed_test!(layer_with_no_members, |f| {
    let mut seed = VariationsSeed::default();
    seed.layers.push(Layer {
        id: Some(1),
        num_slots: Some(1),
        salt: Some(0xBEEF),
        ..Layer::default()
    });
    // Layer should be rejected and not crash.
    f.reset_histograms();
    f.create(&seed);
    assert_eq!(
        vec![InvalidLayerReason::NoMembers as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
});

typed_test!(layer_with_no_slots, |f| {
    let mut seed = VariationsSeed::default();
    seed.layers.push(Layer {
        id: Some(1),
        salt: Some(0xBEEF),
        ..Layer::default()
    });
    // Layer should be rejected and not crash.
    f.reset_histograms();
    f.create(&seed);
    assert_eq!(
        vec![InvalidLayerReason::NoSlots as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
});

typed_test!(layer_with_no_id, |f| {
    let mut seed = VariationsSeed::default();
    seed.layers.push(Layer {
        salt: Some(0xBEEF),
        ..Layer::default()
    });
    // Layer should be rejected and not crash.
    f.reset_histograms();
    f.create(&seed);
    assert_eq!(
        vec![InvalidLayerReason::InvalidId as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
});

typed_test!(empty_layer, |f| {
    let mut seed = VariationsSeed::default();
    seed.layers.push(Layer::default());
    // Layer should be rejected and not crash.
    f.reset_histograms();
    f.create(&seed);
    assert_eq!(
        vec![InvalidLayerReason::InvalidId as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
});

typed_test!(layers_with_duplicate_id, |f| {
    let mut seed = VariationsSeed::default();
    for _ in 0..2 {
        let mut layer = Layer {
            id: Some(1),
            salt: Some(0xBEEF),
            num_slots: Some(1),
            ..Layer::default()
        };
        let mut member = new_member(82);
        member.slots.push(slot(0, 0));
        layer.members.push(member);
        seed.layers.push(layer);
    }
    // The duplicate layer should be rejected and not crash.
    f.create(&seed);
});

typed_test!(study_with_layer_member_without_id, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 1);
    // A member with no ID set.
    let mut member = Layer_LayerMember::default();
    member.slots.push(slot(0, 0));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(LayerMemberReference {
        layer_id: Some(42),
        ..LayerMemberReference::default()
    });
    add_plain_experiment(&mut study, "A", 1);
    seed.study.push(study);
    f.create(&seed);
    // The layer only has the single member but that member has no ID set. The
    // LayerMembership also has no member_id set. The study should then *not* be
    // chosen (i.e. a default initialized ID of 0 should not be seen as valid.)
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(study_with_lower_entropy_than_layer, |f| {
    let mut seed = VariationsSeed::default();
    let mut layer = new_layer(42, 1);
    let mut member = new_member(82);
    member.slots.push(slot(0, 0));
    layer.members.push(member);
    seed.layers.push(layer);

    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_experiment(&mut study, "A", 1, Some(EXPERIMENT_ID));
    seed.study.push(study);
    f.create(&seed);
    // Since the study will use the low entropy source and the layer the default
    // one, the study should be rejected.
    assert!(!f.is_trial_active("Study1"));
});

typed_test!(studies_with_overlapping_enabled_features, |f| {
    const FEATURE: Feature = Feature {
        name: "FeatureName",
        default_enabled: true,
    };
    let mut seed = VariationsSeed::default();
    // Create two studies that enable `FEATURE`.
    let mut flags_study = new_study("FlagsStudy");
    flags_study.default_experiment_name = Some("A".to_owned());
    flags_study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    let index = add_plain_experiment(&mut flags_study, "A", 1);
    feature_association(exp(&mut flags_study, index))
        .enable_feature
        .push(FEATURE.name.to_owned());
    seed.study.push(flags_study);

    let mut server_side_study = new_study("ServerSideStudy");
    server_side_study.default_experiment_name = Some("A".to_owned());
    server_side_study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_google_group_filter(&mut server_side_study);
    let index = add_plain_experiment(&mut server_side_study, "A", 1);
    feature_association(exp(&mut server_side_study, index))
        .enable_feature
        .push(FEATURE.name.to_owned());
    seed.study.push(server_side_study);

    let mut features = FakeFeatures::default();
    f.create_trials_from_seed(&seed, &mut features);
    // Verify that FlagsStudy was created and activated, and that the "A"
    // experiment group was selected.
    assert!(f.is_trial_active("FlagsStudy"));
    assert_eq!("A", f.find_full_name("FlagsStudy"));
    // Verify that ServerSideStudy was created and activated, but that the
    // feature conflict group was forcibly selected due to the study being
    // associated with the feature (which is already associated with trial
    // FlagsStudy).
    assert!(f.is_trial_active("ServerSideStudy"));
    assert_eq!(
        internal::FEATURE_CONFLICT_GROUP_NAME,
        f.find_full_name("ServerSideStudy")
    );
    // Only one of the studies is returned by the default field trial list (as
    // the second is low-anonymity).
    assert_eq!(f.field_trials.active_field_trial_groups(false).len(), 1);
    // Both studies are returned by in the full list including low anonymity.
    assert_eq!(f.field_trials.active_field_trial_groups(true).len(), 2);
});

typed_test!(studies_with_overlapping_disabled_features, |f| {
    const FEATURE: Feature = Feature {
        name: "FeatureName",
        default_enabled: true,
    };
    let mut seed = VariationsSeed::default();
    // Create two studies that disable `FEATURE`.
    let mut flags_study = new_study("FlagsStudy");
    flags_study.default_experiment_name = Some("A".to_owned());
    flags_study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    let index = add_plain_experiment(&mut flags_study, "A", 1);
    feature_association(exp(&mut flags_study, index))
        .disable_feature
        .push(FEATURE.name.to_owned());
    seed.study.push(flags_study);

    let mut server_side_study = new_study("ServerSideStudy");
    server_side_study.default_experiment_name = Some("A".to_owned());
    server_side_study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_google_group_filter(&mut server_side_study);
    let index = add_plain_experiment(&mut server_side_study, "A", 1);
    feature_association(exp(&mut server_side_study, index))
        .disable_feature
        .push(FEATURE.name.to_owned());
    seed.study.push(server_side_study);

    let mut features = FakeFeatures::default();
    f.create_trials_from_seed(&seed, &mut features);
    // Verify that FlagsStudy was created and activated, and that the "A"
    // experiment group was selected.
    assert!(f.is_trial_active("FlagsStudy"));
    assert_eq!("A", f.find_full_name("FlagsStudy"));
    // Verify that ServerSideStudy was created and activated, but that the
    // feature conflict group was forcibly selected.
    assert!(f.is_trial_active("ServerSideStudy"));
    assert_eq!(
        internal::FEATURE_CONFLICT_GROUP_NAME,
        f.find_full_name("ServerSideStudy")
    );
    // Only one of the studies is returned by the default field trial list (as
    // the second is low-anonymity).
    assert_eq!(f.field_trials.active_field_trial_groups(false).len(), 1);
    // Both studies are returned by in the full list including low anonymity.
    assert_eq!(f.field_trials.active_field_trial_groups(true).len(), 2);
});

typed_test!(out_of_bounds_layer, |f| {
    let mut seed = VariationsSeed::default();
    // Define an invalid layer with out of bounds slots.
    let mut layer = new_layer(42, 8000);
    let mut member = new_member(82);
    member.slots.push(slot(0, 0x7fff_ffff));
    layer.members.push(member);
    seed.layers.push(layer);

    // Add a study that uses it with remainder entropy.
    let mut study = new_study("Study1");
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    study.layer = Some(layer_reference(42, &[82]));
    add_experiment(&mut study, "A", 1, Some(EXPERIMENT_ID));
    add_plain_experiment(&mut study, "B", 1);
    seed.study.push(study);

    // Layer should be rejected and not crash or timeout.
    f.reset_histograms();
    f.create(&seed);
    assert_eq!(
        vec![InvalidLayerReason::InvalidSlotBounds as i64],
        f.histograms.samples("Variations.InvalidLayerReason")
    );
});

typed_test!(study_with_google_group_filter_is_low_anonymity, |f| {
    let mut seed = VariationsSeed::default();
    let mut study = new_study("A");
    study.default_experiment_name = Some("Default".to_owned());
    study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
    add_plain_experiment(&mut study, "AA", 100);
    add_plain_experiment(&mut study, "Default", 0);
    add_google_group_filter(&mut study);
    seed.study.push(study);
    f.create(&seed);
    // This study should be marked as low anonymity, and therefore only returned
    // by the list including low anonymity.
    assert_eq!(f.field_trials.active_field_trial_groups(false).len(), 0);
    assert_eq!(f.field_trials.active_field_trial_groups(true).len(), 1);
});

// Tests that studies with filters with a `google_groups` parameter generate a
// field trial parameter that contains the Google Groups ids for that study.
typed_test!(
    study_with_google_group_filter_generates_field_trial_param,
    |f| {
        let mut seed = VariationsSeed::default();
        let mut study = new_study("A");
        study.default_experiment_name = Some("Default".to_owned());
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        add_plain_experiment(&mut study, "AA", 100);
        add_plain_experiment(&mut study, "Default", 0);
        add_google_group_filter(&mut study);
        seed.study.push(study);
        f.create(&seed);
        assert_eq!(
            EXAMPLE_GOOGLE_GROUP.to_string(),
            f.param_value("A", internal::GOOGLE_GROUP_FEATURE_PARAM_NAME)
        );
    }
);

typed_test!(
    study_with_exclude_google_group_filter_is_not_low_anonymity,
    |f| {
        let mut seed = VariationsSeed::default();
        let mut study = new_study("A");
        study.default_experiment_name = Some("Default".to_owned());
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        add_plain_experiment(&mut study, "AA", 100);
        add_plain_experiment(&mut study, "Default", 0);
        // Add a study filter that excludes a Google group, which this client is not
        // a member of (i.e. the client does select this study).
        let filter = filter(&mut study);
        filter.exclude_google_group.push(987654);
        // Also add a platform filter that matches both the environments we're
        // testing in the typed tests.
        filter.platform.push(Study_Platform::PLATFORM_ANDROID);
        filter
            .platform
            .push(Study_Platform::PLATFORM_ANDROID_WEBVIEW);
        seed.study.push(study);
        f.create(&seed);
        // This study should not be marked as low anonymity, and therefore is
        // returned by both lists.
        assert_eq!(f.field_trials.active_field_trial_groups(false).len(), 1);
        assert_eq!(f.field_trials.active_field_trial_groups(true).len(), 1);
    }
);

typed_test!(
    study_with_include_enterprise_group_filter_is_low_anonymity,
    |f| {
        let mut seed = VariationsSeed::default();
        let mut study = new_study("A");
        study.default_experiment_name = Some("Default".to_owned());
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        add_plain_experiment(&mut study, "AA", 100);
        add_plain_experiment(&mut study, "Default", 0);
        let filter = filter(&mut study);
        filter
            .enterprise_group
            .push(EXAMPLE_ENTERPRISE_GROUP.to_owned());
        filter.platform.push(Study_Platform::PLATFORM_ANDROID);
        filter
            .platform
            .push(Study_Platform::PLATFORM_ANDROID_WEBVIEW);
        seed.study.push(study);
        f.create(&seed);
        // This study should be marked as low anonymity, and therefore only returned
        // by the list including low anonymity.
        assert_eq!(f.field_trials.active_field_trial_groups(false).len(), 0);
        assert_eq!(f.field_trials.active_field_trial_groups(true).len(), 1);
    }
);

typed_test!(
    study_with_exclude_enterprise_group_filter_is_not_low_anonymity,
    |f| {
        let mut seed = VariationsSeed::default();
        let mut study = new_study("A");
        study.default_experiment_name = Some("Default".to_owned());
        study.activation_type = Some(Study_ActivationType::ACTIVATE_ON_STARTUP);
        add_plain_experiment(&mut study, "AA", 100);
        add_plain_experiment(&mut study, "Default", 0);
        let filter = filter(&mut study);
        filter
            .exclude_enterprise_group
            .push("excluded_customers".to_owned());
        filter.platform.push(Study_Platform::PLATFORM_ANDROID);
        filter
            .platform
            .push(Study_Platform::PLATFORM_ANDROID_WEBVIEW);
        seed.study.push(study);
        f.create(&seed);
        // This study should not be marked as low anonymity, and therefore is
        // returned by both lists.
        assert_eq!(f.field_trials.active_field_trial_groups(false).len(), 1);
        assert_eq!(f.field_trials.active_field_trial_groups(true).len(), 1);
    }
);
