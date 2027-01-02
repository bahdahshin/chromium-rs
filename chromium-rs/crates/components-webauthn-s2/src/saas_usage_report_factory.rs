// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/browser/reporting/saas_usage/saas_usage_report_factory.{h,cc}`.
//!
//! `SaasUsageReportFactory` creates a `SaasUsageReportEvent` from the aggregated
//! data in the pref service, and from the profile information that the delegate
//! gives. The pref service is not owned, as `raw_ref` in C++.

use chromium_proto::components::enterprise::common::proto::synced::saas_usage_report_event::SaasUsageReportEvent;
use components_prefs_s2::pref_service::PrefService;

use crate::saas_usage_aggregation_utils::populate_saas_usage_domain_metrics;

/// Gives the profile-specific information that depends on the platform.
pub trait SaasUsageReportFactoryDelegate {
    /// The id of the profile, or `None` if there is none.
    fn get_profile_id(&mut self) -> Option<String>;
    /// Whether the profile is affiliated with the organization.
    fn is_profile_affiliated(&mut self) -> bool;
}

/// Creates the SaaS usage report from the pref service and the delegate.
pub struct SaasUsageReportFactory<'a> {
    pref_service: &'a PrefService,
    delegate: Box<dyn SaasUsageReportFactoryDelegate + 'a>,
}

impl<'a> SaasUsageReportFactory<'a> {
    /// Creates the factory. `pref_service` must outlive the factory.
    pub fn new(
        pref_service: &'a PrefService,
        delegate: Box<dyn SaasUsageReportFactoryDelegate + 'a>,
    ) -> Self {
        Self {
            pref_service,
            delegate,
        }
    }

    /// Creates the report: the profile id and affiliation when the delegate has
    /// a profile id, and the domain metrics of the pref service.
    pub fn create_report(&mut self) -> SaasUsageReportEvent {
        let mut report = SaasUsageReportEvent::default();
        if let Some(profile_id) = self.delegate.get_profile_id() {
            report.profile_id = profile_id;
            report.profile_affiliated = self.delegate.is_profile_affiliated();
        }
        populate_saas_usage_domain_metrics(self.pref_service, &mut report);
        report
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::{Clock, TestClock};
    use chromium_base::value::{Dict, Value};
    use components_enterprise_s1::common_pref_names::SAAS_USAGE_REPORT;
    use components_prefs_s1::pref_registry::{RegisteredPrefType, NO_REGISTRATION_FLAGS};
    use components_prefs_s2::pref_service::PrefService;

    use super::*;
    use crate::saas_usage_aggregation_utils::record_navigation;

    /// The state that the test changes, shared with the delegate.
    #[derive(Default)]
    struct DelegateState {
        profile_id: RefCell<Option<String>>,
        is_affiliated: Cell<bool>,
    }

    struct FakeDelegate {
        state: Rc<DelegateState>,
    }

    impl SaasUsageReportFactoryDelegate for FakeDelegate {
        fn get_profile_id(&mut self) -> Option<String> {
            self.state.profile_id.borrow().clone()
        }

        fn is_profile_affiliated(&mut self) -> bool {
            self.state.is_affiliated.get()
        }
    }

    struct Fixture {
        pref_service: Rc<PrefService>,
        clock: TestClock,
        delegate: Rc<DelegateState>,
    }

    impl Fixture {
        fn new() -> Self {
            let pref_service = crate::test_prefs::make_prefs(|registry| {
                registry.register_preference(
                    SAAS_USAGE_REPORT,
                    Value::Dict(Dict::new()),
                    NO_REGISTRATION_FLAGS,
                    RegisteredPrefType::Other,
                );
            });
            Self {
                pref_service,
                clock: TestClock::default(),
                delegate: Rc::new(DelegateState::default()),
            }
        }

        fn factory(&self) -> SaasUsageReportFactory<'_> {
            SaasUsageReportFactory::new(
                &self.pref_service,
                Box::new(FakeDelegate {
                    state: Rc::clone(&self.delegate),
                }),
            )
        }
    }

    #[test]
    fn create_report_with_affiliated_profile() {
        let fixture = Fixture::new();
        *fixture.delegate.profile_id.borrow_mut() = Some("profile_id".to_string());
        fixture.delegate.is_affiliated.set(true);

        let report = fixture.factory().create_report();
        assert_eq!(report.profile_id, "profile_id");
        assert!(report.profile_affiliated);
    }

    #[test]
    fn create_report_with_unaffiliated_profile() {
        let fixture = Fixture::new();
        *fixture.delegate.profile_id.borrow_mut() = Some("profile_id".to_string());
        fixture.delegate.is_affiliated.set(false);

        let report = fixture.factory().create_report();
        assert_eq!(report.profile_id, "profile_id");
        assert!(!report.profile_affiliated);
    }

    #[test]
    fn create_report_with_no_profile_info() {
        let fixture = Fixture::new();
        *fixture.delegate.profile_id.borrow_mut() = None;

        let report = fixture.factory().create_report();
        assert_eq!(report.profile_id, "");
    }

    #[test]
    fn create_report_with_domain_metrics() {
        let fixture = Fixture::new();
        record_navigation(
            &fixture.pref_service,
            "google.com",
            "TLS 1.3",
            fixture.clock.now(),
        );
        let expected_time = fixture.clock.now();

        let report = fixture.factory().create_report();
        assert_eq!(report.domain_metrics.len(), 1);
        let domain_metric = &report.domain_metrics[0];
        assert_eq!(domain_metric.domain, "google.com");
        assert_eq!(domain_metric.visit_count, 1);
        assert_eq!(
            domain_metric.encryption_protocols,
            vec!["TLS 1.3".to_string()]
        );
        let expected_millis = (expected_time - chromium_base::time::Time::UNIX_EPOCH).in_millis();
        assert_eq!(domain_metric.start_time_millis, expected_millis);
        assert_eq!(domain_metric.end_time_millis, expected_millis);
    }
}
