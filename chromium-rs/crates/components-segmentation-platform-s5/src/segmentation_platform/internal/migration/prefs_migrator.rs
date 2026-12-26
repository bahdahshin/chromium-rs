// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/migration/prefs_migrator.{h,cc}`.

use crate::segmentation_platform::internal::database::client_result_prefs::ClientResultPrefs;
use components_prefs_s2::pref_service::PrefService;
use components_segmentation_platform_s1::public::config::Config;
use components_segmentation_platform_s1::public::constants::ADAPTIVE_TOOLBAR_SEGMENTATION_KEY;
use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::{
    SegmentationResultPrefs, SelectedSegment,
};
use components_segmentation_platform_s3::internal::metadata::metadata_utils;

use super::result_migration_utils::{
    create_client_result_from_old_result, get_classifier_type_for_migration, PredictorTypeCase,
};

/// `PrefsMigrator`: migrates the pref entries of the models that support multi
/// output, from the old prefs to the new prefs.
///
/// An entry of a model result is migrated from the old prefs to the new prefs
/// if the new pref has no entry while the old one has one, or if the old pref
/// was updated after the new pref was written.
pub struct PrefsMigrator<'a, 'p> {
    /// Configs for all the registered clients.
    configs: &'a [Box<Config>],
    /// The underlying pref store to read the values from before multi output.
    old_prefs: SegmentationResultPrefs<'p>,
    /// The underlying pref store to read and write the values after multi
    /// output support.
    new_prefs: &'a mut ClientResultPrefs<'p>,
}

impl<'a, 'p> PrefsMigrator<'a, 'p> {
    /// `PrefsMigrator::PrefsMigrator`.
    pub fn new(
        pref_service: &'p PrefService,
        client_prefs: &'a mut ClientResultPrefs<'p>,
        configs: &'a [Box<Config>],
    ) -> Self {
        PrefsMigrator {
            configs,
            old_prefs: SegmentationResultPrefs::new(pref_service),
            new_prefs: client_prefs,
        }
    }

    /// `PrefsMigrator::MigrateOldPrefsToNewPrefs`.
    pub fn migrate_old_prefs_to_new_prefs(&mut self) {
        for config in self.configs {
            if !self.is_pref_migration_required(config) {
                continue;
            }
            let segmentation_key = config.segmentation_key.clone();
            let old_result = self
                .old_prefs
                .read_segmentation_result_from_pref(&segmentation_key);
            // Only the timestamp of the new result is needed. C++ keeps a
            // pointer, which the update below may replace.
            let new_result_timestamp_us = self
                .new_prefs
                .read_client_result_from_prefs(&segmentation_key)
                .map(|result| result.timestamp_us());
            self.update_new_prefs(config, old_result, new_result_timestamp_us);
        }
    }

    /// `PrefsMigrator::IsPrefMigrationRequired`.
    fn is_pref_migration_required(&self, config: &Config) -> bool {
        get_classifier_type_for_migration(&config.segmentation_key)
            == PredictorTypeCase::BinaryClassifier
            || config.segmentation_key == ADAPTIVE_TOOLBAR_SEGMENTATION_KEY
    }

    /// `PrefsMigrator::UpdateNewPrefs`. `new_result_timestamp_us` is `None` when
    /// the new pref has no entry, and otherwise the timestamp of the entry.
    fn update_new_prefs(
        &mut self,
        config: &Config,
        old_result: Option<SelectedSegment>,
        new_result_timestamp_us: Option<i64>,
    ) {
        // Update the new prefs only if:
        // 1. Old pref has an entry and the new pref doesn't.
        // 2. Old pref was updated, after the new prefs was last written.
        let old_pref_entry_absent_in_new_pref =
            new_result_timestamp_us.is_none() && old_result.is_some();
        let old_pref_entry_updated = match (new_result_timestamp_us, &old_result) {
            (Some(timestamp_us), Some(old)) => {
                timestamp_us < old.selection_time.since_origin().in_micros()
            }
            _ => false,
        };
        if !(old_pref_entry_absent_in_new_pref || old_pref_entry_updated) {
            return;
        }
        // Both conditions need the old result, so it is present here.
        let Some(old_result) = old_result else {
            return;
        };
        if let Some(updated_result) = create_client_result_from_old_result(config, &old_result) {
            self.new_prefs
                .save_client_result_to_prefs(&config.segmentation_key, Some(updated_result));
        }
    }

    /// `PrefsMigrator::DeleteOldPrefsEntryIfFullyMigrated`. Like in C++, this is
    /// not called by `migrate_old_prefs_to_new_prefs`.
    pub fn delete_old_prefs_entry_if_fully_migrated(
        &mut self,
        config: &Config,
        old_result: Option<SelectedSegment>,
    ) {
        // If the model has been migrated, delete the entry from the old prefs.
        if !metadata_utils::config_uses_legacy_output(config) && old_result.is_some() {
            // Decide when to delete the old result.
            self.old_prefs
                .save_segmentation_result_to_pref(&config.segmentation_key, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{Time, TimeDelta};
    use chromium_base::value::{Dict, Value};
    use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;
    use components_segmentation_platform_s1::public::constants::{
        ADAPTIVE_TOOLBAR_SEGMENTATION_KEY, SHOPPING_USER_SEGMENTATION_KEY, SHOPPING_USER_UMA_NAME,
    };
    use components_segmentation_platform_s2::internal::constants::SEGMENTATION_CLIENT_RESULT_PREFS;
    use components_segmentation_platform_s2::internal::constants::SEGMENTATION_RESULT_PREF;
    use components_segmentation_platform_s2::internal::selection::segmentation_result_prefs::{
        SegmentationResultPrefs, SelectedSegment,
    };

    use super::*;
    use crate::segmentation_platform::internal::migration::result_migration_utils::now;
    use crate::test_support::migration_test_utils::{
        get_test_config_for_adaptive_toolbar, get_test_config_for_binary_classifier,
        get_test_output_config_for_adaptive_toolbar, get_test_output_config_for_binary_classifier,
    };
    use crate::test_support::{make_pref_service, register_pref};

    const SEARCH_USER_KEY: &str = "search_user";

    // `PrefsMigrator` takes `&[Box<Config>]`, as the C++ takes
    // `std::vector<std::unique_ptr<Config>>`.
    #[allow(clippy::vec_box)]
    struct Fixture {
        pref_service: std::rc::Rc<PrefService>,
        configs: Vec<Box<Config>>,
    }

    fn fixture() -> Fixture {
        let pref_service = make_pref_service(|registry| {
            register_pref(
                registry,
                SEGMENTATION_CLIENT_RESULT_PREFS,
                Value::String(String::new()),
            );
            register_pref(registry, SEGMENTATION_RESULT_PREF, Value::Dict(Dict::new()));
        });
        let configs = vec![
            Box::new(get_test_config_for_binary_classifier(
                SHOPPING_USER_SEGMENTATION_KEY,
                SHOPPING_USER_UMA_NAME,
                SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER,
            )),
            Box::new(get_test_config_for_adaptive_toolbar()),
        ];
        Fixture {
            pref_service,
            configs,
        }
    }

    fn selected(segment_id: SegmentId, rank: f32, selection_time: Time) -> SelectedSegment {
        SelectedSegment {
            segment_id,
            rank: Some(rank),
            selection_time,
            in_use: false,
        }
    }

    #[test]
    fn prefs_migrator_for_binary_classifier() {
        let fixture = fixture();
        let old_result_prefs = SegmentationResultPrefs::new(&fixture.pref_service);
        let mut new_result_prefs = ClientResultPrefs::new(&fixture.pref_service);

        // Model with binary classifier when `segment_id` is selected.
        let result = selected(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER,
            1.0,
            now() - TimeDelta::from_secs(1),
        );
        old_result_prefs
            .save_segmentation_result_to_pref(SHOPPING_USER_SEGMENTATION_KEY, Some(&result));
        {
            let mut migrator = PrefsMigrator::new(
                &fixture.pref_service,
                &mut new_result_prefs,
                &fixture.configs,
            );
            migrator.migrate_old_prefs_to_new_prefs();
        }
        let expected_output_config = get_test_output_config_for_binary_classifier(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHOPPING_USER,
        );
        let in_new_prefs = new_result_prefs
            .read_client_result_from_prefs(SHOPPING_USER_SEGMENTATION_KEY)
            .cloned()
            .expect("the result is migrated");
        let client_result = in_new_prefs.client_result();
        assert_eq!(client_result.output_config(), &expected_output_config);
        assert_eq!(client_result.result, vec![1.0]);
        new_result_prefs
            .save_client_result_to_prefs(SHOPPING_USER_SEGMENTATION_KEY, Some(in_new_prefs));

        // Model with binary classifier when `segment_id` is not selected.
        let result1 = selected(SegmentId::OPTIMIZATION_TARGET_UNKNOWN, 0.0, now());
        old_result_prefs
            .save_segmentation_result_to_pref(SHOPPING_USER_SEGMENTATION_KEY, Some(&result1));
        {
            let mut migrator = PrefsMigrator::new(
                &fixture.pref_service,
                &mut new_result_prefs,
                &fixture.configs,
            );
            migrator.migrate_old_prefs_to_new_prefs();
        }
        let in_new_prefs = new_result_prefs
            .read_client_result_from_prefs(SHOPPING_USER_SEGMENTATION_KEY)
            .cloned()
            .expect("the result is migrated");
        let client_result = in_new_prefs.client_result();
        assert_eq!(client_result.output_config(), &expected_output_config);
        assert_eq!(client_result.result, vec![0.0]);
    }

    #[test]
    fn prefs_migrator_for_adaptive_toolbar() {
        let fixture = fixture();
        let old_result_prefs = SegmentationResultPrefs::new(&fixture.pref_service);
        let mut new_result_prefs = ClientResultPrefs::new(&fixture.pref_service);

        // AdaptiveToolbar model when new tab is selected.
        let result = selected(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_NEW_TAB,
            1.0,
            now(),
        );
        old_result_prefs
            .save_segmentation_result_to_pref(ADAPTIVE_TOOLBAR_SEGMENTATION_KEY, Some(&result));
        {
            let mut migrator = PrefsMigrator::new(
                &fixture.pref_service,
                &mut new_result_prefs,
                &fixture.configs,
            );
            migrator.migrate_old_prefs_to_new_prefs();
        }
        let expected_output_config = get_test_output_config_for_adaptive_toolbar();
        let in_new_prefs = new_result_prefs
            .read_client_result_from_prefs(ADAPTIVE_TOOLBAR_SEGMENTATION_KEY)
            .cloned()
            .expect("the result is migrated");
        let client_result = in_new_prefs.client_result();
        assert_eq!(client_result.output_config(), &expected_output_config);
        assert_eq!(client_result.result, vec![1.0, 0.0, 0.0, 0.0, 0.0]);
        new_result_prefs
            .save_client_result_to_prefs(ADAPTIVE_TOOLBAR_SEGMENTATION_KEY, Some(in_new_prefs));

        // AdaptiveToolbar model when share is selected.
        let result1 = selected(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SHARE,
            1.0,
            now(),
        );
        old_result_prefs
            .save_segmentation_result_to_pref(ADAPTIVE_TOOLBAR_SEGMENTATION_KEY, Some(&result1));
        {
            let mut migrator = PrefsMigrator::new(
                &fixture.pref_service,
                &mut new_result_prefs,
                &fixture.configs,
            );
            migrator.migrate_old_prefs_to_new_prefs();
        }
        let in_new_prefs = new_result_prefs
            .read_client_result_from_prefs(ADAPTIVE_TOOLBAR_SEGMENTATION_KEY)
            .cloned()
            .expect("the result is migrated");
        let client_result = in_new_prefs.client_result();
        assert_eq!(client_result.output_config(), &expected_output_config);
        assert_eq!(client_result.result, vec![0.0, 1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn prefs_migrator_for_other_config() {
        let fixture = fixture();
        let old_result_prefs = SegmentationResultPrefs::new(&fixture.pref_service);
        let mut new_result_prefs = ClientResultPrefs::new(&fixture.pref_service);
        let result = selected(
            SegmentId::OPTIMIZATION_TARGET_SEGMENTATION_SEARCH_USER,
            1.0,
            now(),
        );
        old_result_prefs.save_segmentation_result_to_pref(SEARCH_USER_KEY, Some(&result));
        {
            let mut migrator = PrefsMigrator::new(
                &fixture.pref_service,
                &mut new_result_prefs,
                &fixture.configs,
            );
            migrator.migrate_old_prefs_to_new_prefs();
        }
        assert!(new_result_prefs
            .read_client_result_from_prefs(SEARCH_USER_KEY)
            .is_none());
    }
}
