// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/error_page/common/net_error_info.{h,cc}`.
//!
//! `RecordEvent` writes to the `chromium_base::metrics::Histograms` that the
//! caller passes in, where the C++ writes to the global UMA histograms.

use chromium_base::metrics::Histograms;

/// The histogram that `record_event` writes to.
pub const NET_ERROR_PAGE_COUNTS_HISTOGRAM: &str = "Net.ErrorPageCounts";

/// `error_page::NetworkErrorPageEvent`: network error page events. The values
/// are mirrored in NetErrorPageEvents in enums.xml. Values that are obsolete
/// keep their numbers and are not listed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NetworkErrorPageEvent {
    /// Error pages shown.
    Shown = 0,
    /// Reload buttons shown.
    ReloadButtonShown = 1,
    /// Reload button clicked.
    ReloadButtonClicked = 2,
    /// Reload button clicked, then an error.
    ReloadButtonError = 3,
    /// "More" button clicked.
    MoreButtonClicked = 7,
    /// Easter egg activated.
    EasterEggActivated = 12,
    /// "Diagnose" button clicked.
    DiagnoseButtonClicked = 17,
    /// "Download" button shown.
    DownloadButtonShown = 22,
    /// "Download" button clicked.
    DownloadButtonClicked = 23,
    /// A list of offline content suggestions was shown expanded.
    OfflineSuggestionsShown = 24,
    /// An item from the offline content suggestions list was clicked.
    OfflineSuggestionClicked = 25,
    /// A link to the downloads page was clicked.
    OfflineDownloadsPageClicked = 26,
    /// A summary of available offline content was shown.
    OfflineContentSummaryShown = 27,
    /// A list of offline content suggestions was shown collapsed.
    OfflineSuggestionsShownCollapsed = 28,
    /// The error page was shown because the device is offline.
    OfflineErrorShown = 29,
    /// "Sign in to network" button clicked.
    PortalSigninButtonClicked = 30,
}

/// `NETWORK_ERROR_PAGE_EVENT_MAX`: one past the last event. It is the
/// histogram boundary.
pub const NETWORK_ERROR_PAGE_EVENT_MAX: i64 = 31;

/// `error_page::DnsProbeStatus`: the status of a DNS probe. The finished
/// statuses are used in histograms, so `FinishedInconclusive` stays the first
/// of them, new finished statuses go at the end, and no status that is not
/// finished is added between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DnsProbeStatus {
    /// A DNS probe may be run. Only the renderer uses this, before it gets a
    /// status from the browser.
    Possible = 0,
    /// No DNS probe will be run for this error page.
    NotRun = 1,
    /// A DNS probe has started. Another status follows once it finishes.
    Started = 2,
    /// The probe was inconclusive.
    FinishedInconclusive = 3,
    /// There is no internet connection.
    FinishedNoInternet = 4,
    /// The DNS configuration is wrong, or the servers are down or broken.
    FinishedBadConfig = 5,
    /// The DNS servers work, so the domain does not exist.
    FinishedNxdomain = 6,
    /// The secure DNS configuration is wrong, or the servers are down or broken.
    FinishedBadSecureConfig = 7,
}

/// `DNS_PROBE_MAX`: one past the last status.
pub const DNS_PROBE_MAX: i32 = 8;

impl DnsProbeStatus {
    /// The status with the value `status`, or `None` if there is none.
    pub fn from_i32(status: i32) -> Option<Self> {
        match status {
            0 => Some(DnsProbeStatus::Possible),
            1 => Some(DnsProbeStatus::NotRun),
            2 => Some(DnsProbeStatus::Started),
            3 => Some(DnsProbeStatus::FinishedInconclusive),
            4 => Some(DnsProbeStatus::FinishedNoInternet),
            5 => Some(DnsProbeStatus::FinishedBadConfig),
            6 => Some(DnsProbeStatus::FinishedNxdomain),
            7 => Some(DnsProbeStatus::FinishedBadSecureConfig),
            _ => None,
        }
    }

    /// The name of the status, as shown on the DNS error page.
    pub fn name(self) -> &'static str {
        match self {
            DnsProbeStatus::Possible => "DNS_PROBE_POSSIBLE",
            DnsProbeStatus::NotRun => "DNS_PROBE_NOT_RUN",
            DnsProbeStatus::Started => "DNS_PROBE_STARTED",
            DnsProbeStatus::FinishedInconclusive => "DNS_PROBE_FINISHED_INCONCLUSIVE",
            DnsProbeStatus::FinishedNoInternet => "DNS_PROBE_FINISHED_NO_INTERNET",
            DnsProbeStatus::FinishedBadConfig => "DNS_PROBE_FINISHED_BAD_CONFIG",
            DnsProbeStatus::FinishedNxdomain => "DNS_PROBE_FINISHED_NXDOMAIN",
            DnsProbeStatus::FinishedBadSecureConfig => "DNS_PROBE_FINISHED_BAD_SECURE_CONFIG",
        }
    }
}

/// `error_page::DnsProbeStatusToString`: the name of the status with the value
/// `status`. An empty string for any other value.
pub fn dns_probe_status_to_string(status: i32) -> &'static str {
    match DnsProbeStatus::from_i32(status) {
        Some(status) => status.name(),
        None => "",
    }
}

/// `error_page::DnsProbeStatusIsFinished`: true for the `Finished` statuses.
pub fn dns_probe_status_is_finished(status: DnsProbeStatus) -> bool {
    status >= DnsProbeStatus::FinishedInconclusive
}

/// `error_page::RecordEvent`: records `event` in "Net.ErrorPageCounts".
pub fn record_event(histograms: &Histograms, event: NetworkErrorPageEvent) {
    histograms.record(NET_ERROR_PAGE_COUNTS_HISTOGRAM, event as i64);
}
