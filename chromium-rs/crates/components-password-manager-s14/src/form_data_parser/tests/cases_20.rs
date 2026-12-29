// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `FormParserTest`: model predictions, and the metrics about masked
//! password fields, which are recorded as histograms and as UKM entries.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::metrics_hashes::hash_metric_name;
use chromium_base::observers::ObserverList;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::FormControlType;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use components_autofill_s4::field_types::FieldType;
use services_metrics_s1::ukm_source_id::SourceId;
use services_network_s8::metrics::public::cpp::ukm_recorder::{
    self, AppType, Observer, UkmRecorder,
};
use services_tracing_s4::ukm_source::NavigationData;
use url_s2::gurl::GURL;

use super::fixture::{ElementRole, FieldDataDescription, FormParserFixture, FormParsingTestCase};

/// A UKM recorder that keeps the entries that the parser adds.
#[derive(Default)]
struct TestUkmRecorder {
    observers: ObserverList<dyn Observer>,
    entries: RefCell<Vec<UkmEntry>>,
}

impl UkmRecorder for TestUkmRecorder {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn add_entry(&self, entry: Box<UkmEntry>) {
        self.entries.borrow_mut().push(*entry);
    }

    // The form parser only adds entries. The other calls are not made by it.
    fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}
    fn update_source_url(&self, _: SourceId, _: &GURL) {}
    fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
    fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
    fn mark_source_for_deletion(&self, _: SourceId) {}
}

impl TestUkmRecorder {
    /// The metrics of each entry of the event `name`, in the order of recording.
    fn metrics_of(&self, name: &str) -> Vec<BTreeMap<u64, i64>> {
        let hash = hash_metric_name(name);
        self.entries
            .borrow()
            .iter()
            .filter(|entry| entry.event_hash == hash)
            .map(|entry| entry.metrics.clone())
            .collect()
    }
}

/// Makes `recorder` the UKM recorder of this thread, and returns it.
fn install_ukm_recorder() -> Rc<TestUkmRecorder> {
    let recorder = Rc::new(TestUkmRecorder::default());
    let as_dyn: Rc<dyn UkmRecorder> = recorder.clone();
    ukm_recorder::set_delegating_recorder(Some(as_dyn));
    recorder
}

#[test]
fn model_predictions_have_priority() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "Model predictions have priority over the server predictions.",
            fields: vec![FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                model_predicted_type: Some(FieldType::PASSWORD),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Model predictions have priority over the server predictions, even when the server says the field is not password related.",
            fields: vec![FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                server_predicted_type: Some(FieldType::CREDIT_CARD_VERIFICATION_CODE),
                model_predicted_type: Some(FieldType::PASSWORD),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Model predictions have priority over autocomplete attributes.",
            fields: vec![FieldDataDescription {
                role: ElementRole::CurrentPassword,
                autocomplete_attribute: Some("new-password"),
                value: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                model_predicted_type: Some(FieldType::PASSWORD),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Model predictions have priority over local heuristics.",
            fields: vec![
                FieldDataDescription {
                    role: ElementRole::NewPassword,
                    value: Some("new_password"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("repeated_otp"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                    ..Default::default()
                },
                FieldDataDescription {
                    value: Some("repeated_otp"),
                    form_control_type: FormControlType::kInputPassword,
                    model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ]);
}

#[test]
fn model_predictions_clear_text_password_fields() {
    FormParserFixture::default().check_test_data(&[
        FormParsingTestCase {
            description_for_logging: "New password field model prediction is used.",
            fields: vec![FieldDataDescription {
                role: ElementRole::NewPassword,
                value: Some("new_password"),
                form_control_type: FormControlType::kInputText,
                model_predicted_type: Some(FieldType::ACCOUNT_CREATION_PASSWORD),
                ..Default::default()
            }],
            ..Default::default()
        },
        FormParsingTestCase {
            description_for_logging: "Current password field prediction is ignored.",
            fields: vec![FieldDataDescription {
                value: Some("old_password"),
                form_control_type: FormControlType::kInputText,
                model_predicted_type: Some(FieldType::PASSWORD),
                ..Default::default()
            }],
            ..Default::default()
        },
    ]);
}

#[test]
fn password_field_is_masked_metric_recorded() {
    let recorder = install_ukm_recorder();
    let mut fixture = FormParserFixture::default();
    fixture.check_test_data(&[FormParsingTestCase {
        fields: vec![FieldDataDescription {
            role: ElementRole::CurrentPassword,
            value: Some("password"),
            form_control_type: FormControlType::kInputPassword,
            model_predicted_type: Some(FieldType::PASSWORD),
            ..Default::default()
        }],
        ..Default::default()
    }]);
    let name = "PasswordManager.Parsing.PasswordField.IsMasked";
    assert_eq!(fixture.histograms.total(name), 1);
    assert_eq!(fixture.histograms.count(name, 1), 1);

    let entries = recorder.metrics_of("PasswordManager.Parsing");
    assert_eq!(1, entries.len());
    assert_eq!(
        Some(&1),
        entries[0].get(&hash_metric_name("PasswordField.IsMasked"))
    );
}

#[test]
fn password_field_is_masked_metric_not_recorded() {
    let recorder = install_ukm_recorder();
    let mut fixture = FormParserFixture::default();
    fixture.check_test_data(&[FormParsingTestCase {
        fields: vec![FieldDataDescription {
            value: Some("maybe_password_idk"),
            form_control_type: FormControlType::kInputPassword,
            model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
            ..Default::default()
        }],
        ..Default::default()
    }]);
    // No password field prediction, no metric.
    let name = "PasswordManager.Parsing.PasswordField.IsMasked";
    assert_eq!(fixture.histograms.total(name), 0);

    let entries = recorder.metrics_of("PasswordManager.Parsing");
    assert_eq!(1, entries.len());
    assert!(!entries[0].contains_key(&hash_metric_name("PasswordField.IsMasked")));
}

#[test]
fn unrelated_fields_any_field_is_masked_metric_recorded() {
    let recorder = install_ukm_recorder();
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        fields: vec![
            FieldDataDescription {
                value: Some("whatever1"),
                form_control_type: FormControlType::kInputText,
                model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                ..Default::default()
            },
            FieldDataDescription {
                value: Some("whatever2"),
                form_control_type: FormControlType::kInputPassword,
                model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                ..Default::default()
            },
            FieldDataDescription {
                value: Some("whatever3"),
                form_control_type: FormControlType::kInputText,
                model_predicted_type: Some(FieldType::UNKNOWN_TYPE),
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);

    let entries = recorder.metrics_of("PasswordManager.Parsing");
    assert_eq!(1, entries.len());
    assert_eq!(
        Some(&1),
        entries[0].get(&hash_metric_name("UnrelatedFields.AnyFieldIsMasked"))
    );
}

#[test]
fn unrelated_fields_any_field_is_masked_metric_not_recorded() {
    let recorder = install_ukm_recorder();
    FormParserFixture::default().check_test_data(&[FormParsingTestCase {
        fields: vec![
            FieldDataDescription {
                role: ElementRole::Username,
                value: Some("username"),
                form_control_type: FormControlType::kInputText,
                model_predicted_type: Some(FieldType::USERNAME),
                ..Default::default()
            },
            FieldDataDescription {
                role: ElementRole::CurrentPassword,
                value: Some("password"),
                form_control_type: FormControlType::kInputPassword,
                model_predicted_type: Some(FieldType::PASSWORD),
                ..Default::default()
            },
        ],
        ..Default::default()
    }]);

    let entries = recorder.metrics_of("PasswordManager.Parsing");
    assert_eq!(1, entries.len());
    assert!(!entries[0].contains_key(&hash_metric_name("UnrelatedFields.AnyFieldIsMasked")));
}
