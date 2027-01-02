// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_image_service/metrics_util.h` and `.cc`.

use chromium_base::metrics::Histograms;

/// The histogram of the backend that served a request.
pub const BACKEND_HISTOGRAM_NAME: &str = "PageImageService.Backend";

/// The histogram of the result of the OptimizationGuide backend.
pub const BACKEND_OPTIMIZATION_GUIDE_RESULT_HISTOGRAM_NAME: &str =
    "PageImageService.Backend.OptimizationGuide.Result";

/// The histogram of the result of the Suggest backend.
pub const BACKEND_SUGGEST_RESULT_HISTOGRAM_NAME: &str = "PageImageService.Backend.Suggest.Result";

/// The histogram of the consent status.
pub const CONSENT_STATUS_HISTOGRAM_NAME: &str = "PageImageService.ConsentStatus";

/// `page_image_service::PageImageServiceBackend`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageImageServiceBackend {
    NoValidBackend = 0,
    Suggest = 1,
    OptimizationGuide = 2,
}

impl PageImageServiceBackend {
    /// `kMaxValue`.
    pub const MAX_VALUE: PageImageServiceBackend = PageImageServiceBackend::OptimizationGuide;
}

/// `page_image_service::PageImageServiceResult`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageImageServiceResult {
    Success = 0,
    ResponseMissing = 1,
    NoImage = 2,
    ResponseMalformed = 3,
}

impl PageImageServiceResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: PageImageServiceResult = PageImageServiceResult::ResponseMalformed;
}

/// `page_image_service::PageImageServiceConsentStatus`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageImageServiceConsentStatus {
    Success = 0,
    Failure = 1,
    TimedOut = 2,
}

impl PageImageServiceConsentStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: PageImageServiceConsentStatus = PageImageServiceConsentStatus::TimedOut;
}

/// `mojom::ClientId`, from `page_image_service.mojom`. No crate generates it yet,
/// so it is written out here with the same values.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientId {
    Journeys = 0,
    JourneysSidePanel = 1,
    NtpRealbox = 2,
    NtpQuests = 3,
    Bookmarks = 4,
    NtpTabResumption = 5,
    HistoryEmbeddings = 6,
    ContextHubTopics = 7,
}

/// `ClientIdToString()`. The match has no default case, so a new client is a
/// compile error until it has a name, as the C++ switch forces.
pub fn client_id_to_string(client_id: ClientId) -> &'static str {
    match client_id {
        ClientId::Journeys => "Journeys",
        ClientId::JourneysSidePanel => "JourneysSidePanel",
        ClientId::NtpRealbox => "NtpRealbox",
        ClientId::NtpQuests => "NtpQuests",
        ClientId::Bookmarks => "Bookmarks",
        ClientId::NtpTabResumption => "NtpTabResumption",
        ClientId::HistoryEmbeddings => "HistoryEmbeddings",
        ClientId::ContextHubTopics => "ContextHubTopics",
    }
}

/// A value that `base::UmaHistogramEnumeration` records: its enum number.
pub trait HistogramEnumeration: Copy {
    /// The number of the enum value.
    fn sample(self) -> i64;
}

impl HistogramEnumeration for PageImageServiceBackend {
    fn sample(self) -> i64 {
        i64::from(self as i32)
    }
}

impl HistogramEnumeration for PageImageServiceResult {
    fn sample(self) -> i64 {
        i64::from(self as i32)
    }
}

impl HistogramEnumeration for PageImageServiceConsentStatus {
    fn sample(self) -> i64 {
        i64::from(self as i32)
    }
}

/// `UmaHistogramEnumerationForClient()`: records `sample` in the histogram
/// `name`, and in the same histogram with the client's name appended.
pub fn uma_histogram_enumeration_for_client<T: HistogramEnumeration>(
    histograms: &Histograms,
    name: &str,
    sample: T,
    client_id: ClientId,
) {
    // Record it in the unsliced histogram.
    histograms.record(name, sample.sample());
    // Now record it for the sliced by client equivalent.
    let client_suffix = client_id_to_string(client_id);
    debug_assert!(!client_suffix.is_empty());
    histograms.record(&format!("{name}.{client_suffix}"), sample.sample());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_names() {
        assert_eq!(client_id_to_string(ClientId::Journeys), "Journeys");
        assert_eq!(
            client_id_to_string(ClientId::ContextHubTopics),
            "ContextHubTopics"
        );
    }

    #[test]
    fn records_unsliced_and_sliced() {
        let histograms = Histograms::default();
        uma_histogram_enumeration_for_client(
            &histograms,
            BACKEND_HISTOGRAM_NAME,
            PageImageServiceBackend::Suggest,
            ClientId::Bookmarks,
        );
        assert_eq!(histograms.samples(BACKEND_HISTOGRAM_NAME), vec![1]);
        assert_eq!(
            histograms.samples("PageImageService.Backend.Bookmarks"),
            vec![1]
        );
    }
}
