// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/reporting/reporting_cache_observer.h` and `.cc`.

use crate::reporting_endpoint::ReportingEndpoint;
use crate::reporting_report::ReportingReport;

/// Observes changes to the reports and clients of a `ReportingCache`.
///
/// Every method has an empty default, as in C++. The methods take `&self`, so
/// an observer that counts calls uses interior mutability.
pub trait ReportingCacheObserver {
    /// Called whenever any change is made to the reports in the ReportingCache.
    fn on_reports_updated(&self) {}

    /// Called whenever a new report is added to the ReportingCache.
    fn on_report_added(&self, _report: &ReportingReport) {}

    /// Called whenever a report in the ReportingCache is updated.
    fn on_report_updated(&self, _report: &ReportingReport) {}

    /// Called whenever any change is made to the client entries in the
    /// ReportingCache.
    fn on_clients_updated(&self) {}

    /// Called when V1 reporting endpoints for an origin are updated in the
    /// ReportingCache.
    fn on_endpoints_updated_for_origin(&self, _endpoints: &[ReportingEndpoint]) {}
}
