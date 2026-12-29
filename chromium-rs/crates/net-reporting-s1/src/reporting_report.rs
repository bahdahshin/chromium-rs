// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_report.h` and `.cc`.

use chromium_base::time::TimeTicks;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_base::value::Dict;
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::reporting_endpoint::ReportingEndpointGroupKey;
use crate::reporting_target_type::ReportingTargetType;

/// `ReportingReport::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportingReportStatus {
    /// Report has been queued and no attempt has been made to deliver it yet,
    /// or the previous upload attempt failed (impermanently).
    Queued,
    /// There is an ongoing attempt to upload this report.
    Pending,
    /// Deletion of this report was requested while it was pending, so it should
    /// be removed after the attempted upload completes.
    Doomed,
    /// Similar to `Doomed`, except that the upload was already successful.
    Success,
}

/// An undelivered report.
#[derive(Clone, Debug)]
pub struct ReportingReport {
    /// The reporting source token for the document or worker which triggered
    /// this report, or `None` if it cannot be associated with one. (Not
    /// included in the delivered report.)
    pub reporting_source: Option<UnguessableToken>,
    /// The NAK of the request that triggered this report. (Not included in the
    /// delivered report.)
    pub network_anonymization_key: NetworkAnonymizationKey,
    /// The id of the report, used by DevTools to identify and tell apart
    /// individual reports.
    pub id: UnguessableToken,
    /// The URL of the document that triggered the report. (Included in the
    /// delivered report.)
    pub url: GURL,
    /// The User-Agent header that was used for the request.
    pub user_agent: String,
    /// The endpoint group that should be used to deliver the report. (Not
    /// included in the delivered report.)
    pub group: String,
    /// The type of the report. (Included in the delivered report.)
    pub report_type: String,
    /// The body of the report. (Included in the delivered report.)
    pub body: Dict,
    /// How many uploads deep the related request was: 0 if the related request
    /// was not an upload (or there was no related request), or n+1 if it was an
    /// upload reporting on requests of at most depth n.
    pub depth: i32,
    /// When the report was queued. (Included in the delivered report as an age
    /// relative to the time of the delivery attempt.)
    pub queued: TimeTicks,
    /// The number of delivery attempts made so far, not including an active
    /// attempt. (Not included in the delivered report.)
    pub attempts: i32,
    /// Whether the report is queued, pending, doomed or successful.
    pub status: ReportingReportStatus,
    /// Distinguishes web developer and enterprise entities.
    pub target_type: ReportingTargetType,
}

impl ReportingReport {
    /// `ReportingReport(reporting_source, network_anonymization_key, url,
    /// user_agent, group, type, body, depth, queued, target_type)`.
    ///
    /// The `id` is a new random token. The C++ DCHECK that a present
    /// `reporting_source` is not empty holds by construction here.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        reporting_source: Option<UnguessableToken>,
        network_anonymization_key: NetworkAnonymizationKey,
        url: &GURL,
        user_agent: &str,
        group: &str,
        report_type: &str,
        body: Dict,
        depth: i32,
        queued: TimeTicks,
        target_type: ReportingTargetType,
    ) -> Self {
        Self {
            reporting_source,
            network_anonymization_key,
            id: UnguessableToken::create(&SystemRandom),
            url: url.clone(),
            user_agent: user_agent.to_string(),
            group: group.to_string(),
            report_type: report_type.to_string(),
            body,
            depth,
            queued,
            attempts: 0,
            status: ReportingReportStatus::Queued,
            target_type,
        }
    }

    /// Bundles together the NAK, reporting source, origin of the report URL,
    /// group name, and target type. Enterprise reports have no origin.
    pub fn get_group_key(&self) -> ReportingEndpointGroupKey {
        if self.target_type == ReportingTargetType::Enterprise {
            ReportingEndpointGroupKey::new(
                self.network_anonymization_key.clone(),
                None,
                &self.group,
                self.target_type,
            )
        } else {
            ReportingEndpointGroupKey::new_with_source(
                self.network_anonymization_key.clone(),
                self.reporting_source,
                Some(Origin::create(&Url::default(), &self.url)),
                &self.group,
                self.target_type,
            )
        }
    }

    /// Whether the report is part of an ongoing delivery attempt.
    pub fn is_upload_pending(&self) -> bool {
        matches!(
            self.status,
            ReportingReportStatus::Pending
                | ReportingReportStatus::Doomed
                | ReportingReportStatus::Success
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    fn report(target_type: ReportingTargetType, url: &str) -> ReportingReport {
        ReportingReport::new(
            None,
            NetworkAnonymizationKey::default(),
            &gurl(url),
            "agent",
            "default",
            "network-error",
            Dict::new(),
            0,
            TimeTicks::default(),
            target_type,
        )
    }

    #[test]
    fn new_report_is_queued_with_no_attempts() {
        let report = report(ReportingTargetType::Developer, "https://example.com/a");
        assert_eq!(report.status, ReportingReportStatus::Queued);
        assert_eq!(report.attempts, 0);
        assert_eq!(report.report_type, "network-error");
        assert!(!report.is_upload_pending());
    }

    #[test]
    fn new_report_gets_a_fresh_id() {
        let a = report(ReportingTargetType::Developer, "https://example.com/a");
        let b = report(ReportingTargetType::Developer, "https://example.com/a");
        assert_ne!(a.id, b.id);
    }

    #[test]
    fn upload_pending_for_pending_doomed_and_success() {
        let mut report = report(ReportingTargetType::Developer, "https://example.com/a");
        for (status, pending) in [
            (ReportingReportStatus::Queued, false),
            (ReportingReportStatus::Pending, true),
            (ReportingReportStatus::Doomed, true),
            (ReportingReportStatus::Success, true),
        ] {
            report.status = status;
            assert_eq!(report.is_upload_pending(), pending, "{status:?}");
        }
    }

    #[test]
    fn group_key_of_developer_report_uses_origin_of_url() {
        let report = report(
            ReportingTargetType::Developer,
            "https://user:pw@example.com/a?q#frag",
        );
        let key = report.get_group_key();
        assert_eq!(
            key.origin,
            Some(Origin::create(
                &Url::default(),
                &gurl("https://example.com/")
            ))
        );
        assert_eq!(key.group_name, "default");
        assert_eq!(key.target_type, ReportingTargetType::Developer);
        assert_eq!(key.reporting_source, None);
    }

    #[test]
    fn group_key_of_enterprise_report_has_no_origin() {
        let report = report(ReportingTargetType::Enterprise, "https://example.com/a");
        let key = report.get_group_key();
        assert_eq!(key.origin, None);
        assert_eq!(key.target_type, ReportingTargetType::Enterprise);
        assert!(key.is_enterprise_endpoint());
    }
}
