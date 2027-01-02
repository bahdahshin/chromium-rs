// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_content_annotations/core/page_content_annotations_metrics.{h,cc}`.
//!
//! `RecordCategoryClassifierMetrics` records, for each category that the
//! classifier scored: a UMA percentage, a RAPPOR-noised value in the
//! `PageContentAnnotations2` UKM event when there is one, and an optional
//! debug message of the optimization guide logger.
//!
//! Differences from the C++: the UMA histograms, the UKM recorder
//! (`ukm::UkmRecorder::Get()`) and the feature list, which C++ reads from
//! globals, are passed in. A missing recorder records nothing, as a null
//! recorder does in C++.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use components_critical_actions_s1::page_content_annotation_type::{Category, CategoryType};
use components_critical_actions_s1::page_content_annotations_common::generate_rappor_noised_score;
use components_optimization_guide_s1::optimization_guide_logger::{
    LogMessageBuilder, OptimizationGuideLogger,
};
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;
use url_s2::gurl::GURL;

/// The source file of the debug messages, as the C++ `__FILE__` of the
/// `OPTIMIZATION_GUIDE_LOGGER` call.
const SOURCE_FILE: &str =
    "components/page_content_annotations/core/page_content_annotations_metrics.cc";

/// The source line of the `OPTIMIZATION_GUIDE_LOGGER` call in the C++ file.
const SOURCE_LINE: i32 = 34;

/// The name of the UMA histogram of each category.
fn uma_histogram_name(category_type: CategoryType) -> &'static str {
    match category_type {
        CategoryType::Education => {
            "OptimizationGuide.PageContentAnnotations.CategoryClassifier.EducationScore"
        }
        CategoryType::Shopping => {
            "OptimizationGuide.PageContentAnnotations.CategoryClassifier.ShoppingScore"
        }
        CategoryType::Travel => {
            "OptimizationGuide.PageContentAnnotations.CategoryClassifier.TravelScore"
        }
    }
}

/// The metric of the `PageContentAnnotations2` UKM entry of each category. The
/// generated setters `SetCategoryClassifier_*` name these metrics.
fn ukm_metric_name(category_type: CategoryType) -> &'static str {
    match category_type {
        CategoryType::Education => "CategoryClassifier.EducationScore",
        CategoryType::Shopping => "CategoryClassifier.ShoppingScore",
        CategoryType::Travel => "CategoryClassifier.TravelScore",
    }
}

/// `page_content_annotations::RecordCategoryClassifierMetrics`.
///
/// `features` is the feature list that the RAPPOR parameters are read from.
/// `histograms` receives the UMA percentages.
pub fn record_category_classifier_metrics(
    url: &GURL,
    source_id: SourceId,
    categories: &[Category],
    optimization_guide_logger: Option<&Rc<OptimizationGuideLogger>>,
    ukm_recorder: Option<&dyn UkmRecorder>,
    features: &FeatureList,
    histograms: &Histograms,
) {
    let mut builder = UkmEntryBuilder::new(source_id, "PageContentAnnotations2");
    let mut has_ukm = false;

    for category in categories {
        // `base::ClampRound(category.score * 100)`, in float arithmetic.
        let score = (category.score * 100.0).round() as i64;
        let noisy_score = generate_rappor_noised_score(features, f64::from(category.score));

        if let Some(logger) = optimization_guide_logger {
            if logger.should_enable_debug_logs() {
                let mut message = LogMessageBuilder::new(
                    LogSource::PAGE_CONTENT_ANNOTATIONS,
                    SOURCE_FILE,
                    SOURCE_LINE,
                    Some(logger),
                );
                message.push("URL: ").push(url).push(format!(
                    ", Category classifier result (CategoryType, score): ({}, {:.6})",
                    category.category_type as i32, category.score
                ));
            }
        }

        histograms.record(uma_histogram_name(category.category_type), score);
        builder.set_metric(ukm_metric_name(category.category_type), noisy_score);
        has_ukm = true;
    }

    if has_ukm {
        builder.record(ukm_recorder);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_base::command_line::CommandLine;
    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::observers::ObserverList;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use components_optimization_guide_s1::optimization_guide_logger::Observer as LoggerObserver;
    use components_page_content_annotations_s1::page_content_annotations_features::PAGE_CONTENT_ANNOTATIONS_VALIDATION;
    use services_metrics_s1::ukm_source_id::{convert_to_source_id, SourceIdType};
    use services_network_s8::metrics::public::cpp::ukm_recorder::{
        AppType, Observer as UkmObserver, UkmRecorder,
    };
    use services_tracing_s4::ukm_source::NavigationData;

    use super::*;

    /// `ukm::TestAutoSetUkmRecorder`: keeps the recorded entries.
    #[derive(Default)]
    struct FakeUkmRecorder {
        observers: ObserverList<dyn UkmObserver>,
        entries: RefCell<Vec<UkmEntry>>,
    }

    impl FakeUkmRecorder {
        /// `GetEntriesByName(name)`.
        fn entries_by_name(&self, name: &str) -> Vec<UkmEntry> {
            let hash = hash_metric_name(name);
            self.entries
                .borrow()
                .iter()
                .filter(|entry| entry.event_hash == hash)
                .cloned()
                .collect()
        }
    }

    impl UkmRecorder for FakeUkmRecorder {
        fn observers(&self) -> &ObserverList<dyn UkmObserver> {
            &self.observers
        }

        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.entries.borrow_mut().push(*entry);
        }

        fn record_web_dx_features(
            &self,
            _source_id: services_metrics_s1::ukm_source_id::SourceId,
            _features: &std::collections::BTreeSet<i32>,
            _max_feature_value: usize,
        ) {
        }

        fn update_source_url(
            &self,
            _source_id: services_metrics_s1::ukm_source_id::SourceId,
            _url: &GURL,
        ) {
        }

        fn update_app_url(
            &self,
            _source_id: services_metrics_s1::ukm_source_id::SourceId,
            _url: &GURL,
            _app_type: AppType,
        ) {
        }

        fn record_navigation(
            &self,
            _source_id: services_metrics_s1::ukm_source_id::SourceId,
            _navigation_data: &NavigationData,
        ) {
        }

        fn mark_source_for_deletion(
            &self,
            _source_id: services_metrics_s1::ukm_source_id::SourceId,
        ) {
        }
    }

    /// `ExpectEntryMetric`-style lookup: the value of a metric of an entry.
    fn metric(entry: &UkmEntry, name: &str) -> Option<i64> {
        entry.metrics.get(&hash_metric_name(name)).copied()
    }

    /// The messages of `PAGE_CONTENT_ANNOTATIONS` that a logger observer gets.
    #[derive(Default)]
    struct MessageObserver {
        messages: RefCell<Vec<String>>,
    }

    impl LoggerObserver for MessageObserver {
        fn on_log_message_added(
            &self,
            _event_time: chromium_base::time::Time,
            log_source: LogSource,
            _source_file: &str,
            _source_line: i32,
            message: &[u8],
        ) {
            if log_source == LogSource::PAGE_CONTENT_ANNOTATIONS {
                self.messages
                    .borrow_mut()
                    .push(String::from_utf8_lossy(message).into_owned());
            }
        }
    }

    #[test]
    fn records_uma_and_ukm_for_all_categories() {
        let mut features = FeatureList::default();
        // Disable RAPPOR noise so bucketed UKM values are deterministic:
        // 4 bits -> 16 buckets, bucket size = 100.0 / 16 = 6.25.
        features.set_enabled(&PAGE_CONTENT_ANNOTATIONS_VALIDATION, true);
        features.set_param(
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "num_bits_for_rappor_metrics",
            "4",
        );
        features.set_param(
            &PAGE_CONTENT_ANNOTATIONS_VALIDATION,
            "noise_prob_for_rappor_metrics",
            "0.0",
        );

        let histograms = Histograms::default();
        let recorder = FakeUkmRecorder::default();
        let source_id = convert_to_source_id(1, SourceIdType::NavigationId);

        let categories = [
            Category {
                category_type: CategoryType::Education,
                score: 0.37,
            },
            Category {
                category_type: CategoryType::Shopping,
                score: 0.99,
            },
            Category {
                category_type: CategoryType::Travel,
                score: 0.65,
            },
        ];

        record_category_classifier_metrics(
            &url_parse_s1::gurl("https://example.com/"),
            source_id,
            &categories,
            None,
            Some(&recorder),
            &features,
            &histograms,
        );

        assert_eq!(
            histograms.samples(uma_histogram_name(CategoryType::Education)),
            vec![37]
        );
        assert_eq!(
            histograms.samples(uma_histogram_name(CategoryType::Shopping)),
            vec![99]
        );
        assert_eq!(
            histograms.samples(uma_histogram_name(CategoryType::Travel)),
            vec![65]
        );

        let entries = recorder.entries_by_name("PageContentAnnotations2");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source_id, source_id);
        // floor(37 / 6.25) = 5, floor(99 / 6.25) = 15, floor(65 / 6.25) = 10.
        assert_eq!(
            metric(&entries[0], "CategoryClassifier.EducationScore"),
            Some(5)
        );
        assert_eq!(
            metric(&entries[0], "CategoryClassifier.ShoppingScore"),
            Some(15)
        );
        assert_eq!(
            metric(&entries[0], "CategoryClassifier.TravelScore"),
            Some(10)
        );
    }

    #[test]
    fn records_single_category_only() {
        let features = FeatureList::default();
        let histograms = Histograms::default();
        let recorder = FakeUkmRecorder::default();
        let source_id = convert_to_source_id(2, SourceIdType::NavigationId);

        let categories = [Category {
            category_type: CategoryType::Education,
            score: 0.5,
        }];

        record_category_classifier_metrics(
            &url_parse_s1::gurl("https://example.com/"),
            source_id,
            &categories,
            None,
            Some(&recorder),
            &features,
            &histograms,
        );

        assert_eq!(
            histograms.samples(uma_histogram_name(CategoryType::Education)),
            vec![50]
        );
        assert_eq!(
            histograms.total(uma_histogram_name(CategoryType::Shopping)),
            0
        );
        assert_eq!(
            histograms.total(uma_histogram_name(CategoryType::Travel)),
            0
        );

        let entries = recorder.entries_by_name("PageContentAnnotations2");
        assert_eq!(entries.len(), 1);
        assert!(metric(&entries[0], "CategoryClassifier.EducationScore").is_some());
        assert!(metric(&entries[0], "CategoryClassifier.ShoppingScore").is_none());
        assert!(metric(&entries[0], "CategoryClassifier.TravelScore").is_none());
    }

    #[test]
    fn empty_categories_does_not_record_metrics() {
        let features = FeatureList::default();
        let histograms = Histograms::default();
        let recorder = FakeUkmRecorder::default();
        let source_id = convert_to_source_id(3, SourceIdType::NavigationId);

        record_category_classifier_metrics(
            &url_parse_s1::gurl("https://example.com/"),
            source_id,
            &[],
            None,
            Some(&recorder),
            &features,
            &histograms,
        );

        assert_eq!(
            histograms.total(uma_histogram_name(CategoryType::Education)),
            0
        );
        assert_eq!(
            histograms.total(uma_histogram_name(CategoryType::Shopping)),
            0
        );
        assert_eq!(
            histograms.total(uma_histogram_name(CategoryType::Travel)),
            0
        );
        assert!(recorder
            .entries_by_name("PageContentAnnotations2")
            .is_empty());
    }

    #[test]
    fn logs_debug_messages_when_logger_enabled() {
        let logger = OptimizationGuideLogger::new(&CommandLine::default());
        let observer_for_messages = Rc::new(MessageObserver::default());
        let observer_dyn: Rc<dyn LoggerObserver> = observer_for_messages.clone();
        logger.add_observer(&observer_dyn);

        let categories = [
            Category {
                category_type: CategoryType::Education,
                score: 0.25,
            },
            Category {
                category_type: CategoryType::Shopping,
                score: 0.75,
            },
            Category {
                category_type: CategoryType::Travel,
                score: 0.5,
            },
        ];

        record_category_classifier_metrics(
            &url_parse_s1::gurl("https://example.com/page"),
            convert_to_source_id(4, SourceIdType::NavigationId),
            &categories,
            Some(&logger),
            None,
            &FeatureList::default(),
            &Histograms::default(),
        );

        let messages = observer_for_messages.messages.borrow();
        assert_eq!(messages.len(), 3);
        for (index, message) in messages.iter().enumerate() {
            assert!(message.contains("https://example.com/page"), "{message}");
            assert!(message.contains(&format!("({index}, ")), "{message}");
        }

        logger.remove_observer(&observer_dyn);
    }
}
