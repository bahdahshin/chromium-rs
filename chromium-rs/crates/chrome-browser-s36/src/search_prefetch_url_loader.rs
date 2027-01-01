// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Base of the search prefetch URL loaders. Port of
//! `chrome/browser/preloading/prefetch/search_prefetch/search_prefetch_url_loader.{h,cc}`.
//!
//! The C++ interface has only a type alias and two protected methods that the
//! loaders call. `RequestHandler` is an associated type of the trait here.

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};

/// Name of the histogram of the time from interception to forwarding.
pub const NAVIGATION_INTERCEPTED_TO_FORWARDING_COMPLETE_HISTOGRAM: &str =
    "Omnibox.SearchPrefetch.NavigationInterceptedToForwardingComplete";

/// A search prefetch URL loader. The implementations choose how the handler
/// owns the loader.
pub trait SearchPrefetchUrlLoader {
    /// `SearchPrefetchURLLoader::RequestHandler`: runs when the response should be
    /// served to the user.
    type RequestHandler;
}

/// The state and the two protected methods that the loaders share.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchPrefetchUrlLoaderBase {
    /// The time that the navigation was intercepted. Null until it is recorded.
    interception_time: TimeTicks,
}

impl SearchPrefetchUrlLoaderBase {
    /// Records the time at which the navigation was intercepted.
    pub fn record_interception_time(&mut self, now: TimeTicks) {
        self.interception_time = now;
    }

    /// Records the time from the interception to the end of forwarding, in
    /// milliseconds.
    pub fn on_forwarding_complete(&self, now: TimeTicks, histograms: &Histograms) {
        let elapsed: TimeDelta = now - self.interception_time;
        histograms.record(
            NAVIGATION_INTERCEPTED_TO_FORWARDING_COMPLETE_HISTOGRAM,
            elapsed.in_millis(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_time_from_interception() {
        let mut base = SearchPrefetchUrlLoaderBase::default();
        let start = TimeTicks::default() + TimeDelta::from_millis(10_000);
        base.record_interception_time(start);
        let histograms = Histograms::default();
        base.on_forwarding_complete(start + TimeDelta::from_millis(42), &histograms);
        assert_eq!(
            1,
            histograms.count(NAVIGATION_INTERCEPTED_TO_FORWARDING_COMPLETE_HISTOGRAM, 42)
        );
    }
}
