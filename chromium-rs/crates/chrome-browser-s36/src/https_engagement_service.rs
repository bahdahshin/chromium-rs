// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Time spent on HTTP and HTTPS pages. Port of
//! `chrome/browser/page_load_metrics/observers/https_engagement_metrics/https_engagement_service.{h,cc}`.
//!
//! The C++ class is a `KeyedService`, which has no members and only a virtual
//! destructor. It is not a trait here: `Drop` covers the destructor.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// Name of the histogram of the percentage of time on HTTPS.
pub const HTTPS_ENGAGEMENT_SESSION_PERCENTAGE: &str = "Navigation.EngagementTime.Ratio";

/// `HttpsEngagementService::PageScheme`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageScheme {
    Http,
    Https,
    Other,
}

/// Collects the foreground time on HTTP and HTTPS pages for one session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HttpsEngagementService {
    time_on_https: TimeDelta,
    time_on_http: TimeDelta,
}

impl HttpsEngagementService {
    /// `HttpsEngagementService()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Saves that the user spent `foreground_time` on either HTTPS or HTTP.
    /// `PageScheme::Other` is not counted.
    pub fn record_time_on_page(&mut self, foreground_time: TimeDelta, scheme: PageScheme) {
        match scheme {
            PageScheme::Https => self.time_on_https += foreground_time,
            PageScheme::Http => self.time_on_http += foreground_time,
            PageScheme::Other => {}
        }
    }

    /// Stores the current state with the histograms, and resets the state. The
    /// state is kept if no time was recorded.
    pub fn store_metrics_and_clear(&mut self, histograms: &Histograms) {
        let total_time = self.time_on_https + self.time_on_http;
        if total_time.in_micros() == 0 {
            return;
        }
        // `TimeDelta / TimeDelta` is the ratio of the microseconds.
        let https_ratio =
            100.0 * (self.time_on_https.in_micros() as f64 / total_time.in_micros() as f64);
        // The C++ converts the double to an int, which truncates.
        histograms.record(HTTPS_ENGAGEMENT_SESSION_PERCENTAGE, https_ratio as i64);
        self.time_on_https = TimeDelta::default();
        self.time_on_http = TimeDelta::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_the_https_percentage_and_clears() {
        let mut service = HttpsEngagementService::new();
        let histograms = Histograms::default();
        service.store_metrics_and_clear(&histograms);
        assert_eq!(0, histograms.total(HTTPS_ENGAGEMENT_SESSION_PERCENTAGE));

        service.record_time_on_page(TimeDelta::from_secs(30), PageScheme::Https);
        service.record_time_on_page(TimeDelta::from_secs(10), PageScheme::Http);
        service.record_time_on_page(TimeDelta::from_secs(100), PageScheme::Other);
        service.store_metrics_and_clear(&histograms);
        assert_eq!(1, histograms.count(HTTPS_ENGAGEMENT_SESSION_PERCENTAGE, 75));
        assert_eq!(HttpsEngagementService::new(), service);
    }
}
