// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/ime/ash/input_method_ukm.{h,cc}`.
//!
//! The C++ builders `ukm::builders::InputMethod_NonCompliantApi` and
//! `ukm::builders::InputMethod_Assistive_Match` are the
//! [`UkmEntryBuilder`] for the events `InputMethod.NonCompliantApi` and
//! `InputMethod.Assistive.Match`. The generated setters name the metrics
//! `NonCompliantOperation` and `Type`.
//!
//! `ime::mojom::InputMethodApiOperation` is the enum of
//! `chromeos/ash/services/ime/public/mojom/input_method_host.mojom`. No crate
//! has its generated type, so its values are written out here.

use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder;

/// `ime::mojom::InputMethodApiOperation`. The discriminants are the ordinals
/// of the mojom enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum InputMethodApiOperation {
    /// `kUnknown`, the default value.
    Unknown = 0,
    /// `kCommitText`.
    CommitText = 1,
    /// `kSetCompositionText`.
    SetCompositionText = 2,
    /// `kDeleteSurroundingText`.
    DeleteSurroundingText = 3,
    /// `kReplaceSurroundingText`. Mojom version 11 and later.
    ReplaceSurroundingText = 4,
}

/// `RecordUkmNonCompliantApi`. Records `operation` under
/// `InputMethod.NonCompliantApi`. Ignores invalid sources and the `Unknown`
/// operation.
pub fn record_ukm_non_compliant_api(source: SourceId, operation: InputMethodApiOperation) {
    if source == INVALID_SOURCE_ID || operation == InputMethodApiOperation::Unknown {
        return;
    }

    // After this metric was added, a default value of zero was added to
    // ash.ime.mojom.InputMethodApiOperation, which shifted all the values by
    // one. So subtract one to ensure the metric is still correct.
    let value = i64::from(operation as i32 - 1);
    let mut builder = UkmEntryBuilder::new(source, "InputMethod.NonCompliantApi");
    builder.set_metric("NonCompliantOperation", value);
    let recorder = ukm_recorder::get();
    builder.record(recorder.as_deref());
}

/// `RecordUkmAssistiveMatch`. Records `assistive_type`, a value of the
/// `chromeos.AssistiveType` enum, under `InputMethod.Assistive.Match`. Ignores
/// invalid sources.
pub fn record_ukm_assistive_match(source: SourceId, assistive_type: i64) {
    if source == INVALID_SOURCE_ID {
        return;
    }

    let mut builder = UkmEntryBuilder::new(source, "InputMethod.Assistive.Match");
    builder.set_metric("Type", assistive_type);
    let recorder = ukm_recorder::get();
    builder.record(recorder.as_deref());
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::rc::Rc;

    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::observers::ObserverList;
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use services_network_s8::metrics::public::cpp::ukm_recorder::{
        set_delegating_recorder, AppType, Observer, UkmRecorder,
    };
    use services_tracing_s4::ukm_source::NavigationData;
    use url_s2::gurl::GURL;

    use super::*;

    #[derive(Default)]
    struct FakeRecorder {
        observers: ObserverList<dyn Observer>,
        entries: RefCell<Vec<UkmEntry>>,
    }

    impl UkmRecorder for FakeRecorder {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.entries.borrow_mut().push(*entry);
        }
        fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}
        fn update_source_url(&self, _: SourceId, _: &GURL) {}
        fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
        fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
        fn mark_source_for_deletion(&self, _: SourceId) {}
    }

    /// Installs a new recorder on this thread and returns it.
    fn install_recorder() -> Rc<FakeRecorder> {
        let recorder = Rc::new(FakeRecorder::default());
        set_delegating_recorder(Some(recorder.clone()));
        recorder
    }

    #[test]
    fn enum_values_match_the_mojom_ordinals() {
        assert_eq!(0, InputMethodApiOperation::Unknown as i32);
        assert_eq!(1, InputMethodApiOperation::CommitText as i32);
        assert_eq!(2, InputMethodApiOperation::SetCompositionText as i32);
        assert_eq!(3, InputMethodApiOperation::DeleteSurroundingText as i32);
        assert_eq!(4, InputMethodApiOperation::ReplaceSurroundingText as i32);
    }

    #[test]
    fn non_compliant_api_records_the_operation_minus_one() {
        let recorder = install_recorder();
        record_ukm_non_compliant_api(7, InputMethodApiOperation::CommitText);
        record_ukm_non_compliant_api(7, InputMethodApiOperation::ReplaceSurroundingText);
        let entries = recorder.entries.borrow();
        assert_eq!(2, entries.len());
        assert_eq!(7, entries[0].source_id);
        assert_eq!(
            hash_metric_name("InputMethod.NonCompliantApi"),
            entries[0].event_hash
        );
        assert_eq!(
            Some(&0),
            entries[0]
                .metrics
                .get(&hash_metric_name("NonCompliantOperation"))
        );
        assert_eq!(
            Some(&3),
            entries[1]
                .metrics
                .get(&hash_metric_name("NonCompliantOperation"))
        );
    }

    #[test]
    fn invalid_source_or_unknown_operation_records_nothing() {
        let recorder = install_recorder();
        record_ukm_non_compliant_api(INVALID_SOURCE_ID, InputMethodApiOperation::CommitText);
        record_ukm_non_compliant_api(7, InputMethodApiOperation::Unknown);
        record_ukm_assistive_match(INVALID_SOURCE_ID, 2);
        assert!(recorder.entries.borrow().is_empty());
    }

    #[test]
    fn assistive_match_records_the_type() {
        let recorder = install_recorder();
        record_ukm_assistive_match(9, 5);
        let entries = recorder.entries.borrow();
        assert_eq!(1, entries.len());
        assert_eq!(9, entries[0].source_id);
        assert_eq!(
            hash_metric_name("InputMethod.Assistive.Match"),
            entries[0].event_hash
        );
        assert_eq!(Some(&5), entries[0].metrics.get(&hash_metric_name("Type")));
    }

    #[test]
    fn without_a_recorder_nothing_is_recorded_and_nothing_panics() {
        set_delegating_recorder(None);
        record_ukm_non_compliant_api(7, InputMethodApiOperation::CommitText);
        record_ukm_assistive_match(7, 1);
    }
}
