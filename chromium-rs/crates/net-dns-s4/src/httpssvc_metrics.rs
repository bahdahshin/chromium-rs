// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/httpssvc_metrics.{h,cc}`: aggregation of HTTPS RR metrics.
//!
//! The C++ code records to UMA. Here the samples go to a
//! [`Histograms`] that the caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use net_cert_s2::dns_protocol::{
    RCODE_FORMERR, RCODE_NOERROR, RCODE_NOTIMP, RCODE_NXDOMAIN, RCODE_REFUSED, RCODE_SERVFAIL,
};

/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused. (See HttpssvcDnsRcode in
/// tools/metrics/histograms/enums.xml.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpssvcDnsRcode {
    TimedOut = 0,
    UnrecognizedRcode = 1,
    MissingDnsResponse = 2,
    NoError = 3,
    FormErr = 4,
    ServFail = 5,
    NxDomain = 6,
    NotImp = 7,
    Refused = 8,
}

impl HttpssvcDnsRcode {
    /// The largest value, `kMaxValue` in C++.
    pub const MAX_VALUE: HttpssvcDnsRcode = HttpssvcDnsRcode::Refused;

    /// The persisted value, as recorded in an enumeration histogram.
    pub fn value(self) -> i64 {
        i64::from(self as u8)
    }
}

/// Translates an RCODE value to the [`HttpssvcDnsRcode`] enum, which is used
/// for HTTPSSVC experimentation. The goal is to keep these values in a small,
/// contiguous range in order to satisfy the UMA enumeration function's
/// requirements. This function never returns `TimedOut`,
/// `UnrecognizedRcode` or `MissingDnsResponse`.
pub fn translate_dns_rcode_for_httpssvc_experiment(rcode: u8) -> HttpssvcDnsRcode {
    match rcode {
        RCODE_NOERROR => HttpssvcDnsRcode::NoError,
        RCODE_FORMERR => HttpssvcDnsRcode::FormErr,
        RCODE_SERVFAIL => HttpssvcDnsRcode::ServFail,
        RCODE_NXDOMAIN => HttpssvcDnsRcode::NxDomain,
        RCODE_NOTIMP => HttpssvcDnsRcode::NotImp,
        RCODE_REFUSED => HttpssvcDnsRcode::Refused,
        _ => HttpssvcDnsRcode::UnrecognizedRcode,
    }
}

/// Tool for aggregating HTTPS RR metrics. Accumulates metrics via the `save_*`
/// methods. Records metrics on drop, as the C++ destructor does.
///
/// Upstream note (crbug.com/40239736): this class will be reworked once the
/// HTTPS rollouts are finished.
#[derive(Debug)]
pub struct HttpssvcMetrics {
    histograms: Histograms,
    secure: bool,
    /// `record_metrics` does nothing when `disqualified` is true.
    disqualified: bool,
    already_recorded: bool,
    rcode_https: Option<HttpssvcDnsRcode>,
    num_https_records: usize,
    is_https_parsable: Option<bool>,
    /// We never make multiple HTTPS queries per DnsTask, so only one TimeDelta
    /// is needed for the HTTPS query.
    https_resolve_time: Option<TimeDelta>,
    address_resolve_times: Vec<TimeDelta>,
}

impl HttpssvcMetrics {
    /// Creates a metrics collector. `histograms` is where the samples go.
    pub fn new(secure: bool, histograms: Histograms) -> Self {
        Self {
            histograms,
            secure,
            disqualified: false,
            already_recorded: false,
            rcode_https: None,
            num_https_records: 0,
            is_https_parsable: None,
            https_resolve_time: None,
            address_resolve_times: Vec::new(),
        }
    }

    /// May be called many times.
    pub fn save_for_address_query(&mut self, resolve_time: TimeDelta, rcode: HttpssvcDnsRcode) {
        self.address_resolve_times.push(resolve_time);
        if rcode != HttpssvcDnsRcode::NoError {
            self.disqualified = true;
        }
    }

    /// Must only be called once.
    pub fn save_for_https(
        &mut self,
        rcode: HttpssvcDnsRcode,
        condensed_records: &[bool],
        https_resolve_time: TimeDelta,
    ) {
        debug_assert!(self.rcode_https.is_none());
        self.rcode_https = Some(rcode);
        self.num_https_records = condensed_records.len();

        // We only record one "parsable" sample per HTTPS query. In case multiple
        // matching records are present in the response, we combine their
        // parsable values with logical AND.
        let parsable = !condensed_records.contains(&false);
        debug_assert!(self.is_https_parsable.is_none());
        self.is_https_parsable = Some(parsable);

        debug_assert!(self.https_resolve_time.is_none());
        self.https_resolve_time = Some(https_resolve_time);
    }

    pub fn build_metric_name(&self, leaf_name: &str) -> String {
        let type_str = "RecordHttps";
        let secure = if self.secure { "Secure" } else { "Insecure" };
        // This part is just a legacy from old experiments but now meaningless.
        let expectation = "ExpectNoerror";
        // Example metric name:
        // Net.DNS.HTTPSSVC.RecordHttps.Secure.ExpectNoerror.DnsRcode
        ["Net.DNS.HTTPSSVC", type_str, secure, expectation, leaf_name].join(".")
    }

    /// Records a time, as `UmaHistogramMediumTimes` does: in milliseconds.
    fn record_time(&self, name: &str, time: TimeDelta) {
        self.histograms.record(name, time.in_millis());
    }

    /// Records all the aggregated metrics.
    pub fn record_metrics(&mut self) {
        debug_assert!(!self.already_recorded);
        self.already_recorded = true;

        // We really have no metrics to record without an HTTPS query resolve
        // time and `address_resolve_times`. If this object is in an inconsistent
        // state, disqualify any metrics from being recorded.
        if self.https_resolve_time.is_none() || self.address_resolve_times.is_empty() {
            self.disqualified = true;
        }
        if self.disqualified {
            return;
        }
        // Both values are present, as the check above shows.
        let Some(https_resolve_time) = self.https_resolve_time else {
            return;
        };

        self.record_time(
            &self.build_metric_name("ResolveTimeExperimental"),
            https_resolve_time,
        );

        // Record the address resolve times.
        let metric_resolve_time_address_record = self.build_metric_name("ResolveTimeAddress");
        for resolve_time_other in &self.address_resolve_times {
            self.record_time(&metric_resolve_time_address_record, *resolve_time_other);
        }

        // ResolveTimeRatio is the HTTPS query resolve time divided by the slower
        // of the A or AAAA resolve times. Arbitrarily choosing precision at two
        // decimal places.
        let Some(slowest_address_resolve) = self
            .address_resolve_times
            .iter()
            .copied()
            .max_by_key(|t| t.in_micros())
        else {
            return;
        };

        // It's possible to get here with a zero resolve time in tests. Avoid
        // divide-by-zero below by returning early; this data point is invalid
        // anyway.
        if slowest_address_resolve.in_micros() == 0 {
            return;
        }

        // Compute a percentage showing how much larger the HTTPS query resolve
        // time was compared to the slowest A or AAAA query.
        //
        // Then scale the value of the percent by dividing by `PERCENT_SCALE`.
        // Sample values are bounded between 1 and 20 in C++, where the exact
        // linear histogram stops at 20. A recorded sample of 10 means that the
        // HTTPS query resolve time took 100% of the slower A/AAAA resolve time.
        // A sample of 20 means that the HTTPS query resolve time was 200%
        // relative to the A/AAAA resolve time, twice as long.
        const PERCENT_SCALE: i64 = 10;
        // `TimeDelta / TimeDelta` is a double, as in C++, and the result is
        // clamped by floor, as `base::ClampFloor<int64_t>` does.
        let ratio =
            https_resolve_time.in_micros() as f64 / slowest_address_resolve.in_micros() as f64;
        let resolve_time_percent = (ratio * 100.0).floor() as i64;
        self.histograms.record(
            &self.build_metric_name("ResolveTimeRatio"),
            resolve_time_percent / PERCENT_SCALE,
        );

        if self.num_https_records > 0 {
            debug_assert!(self.rcode_https.is_some());
            if let Some(rcode_https) = self.rcode_https {
                if rcode_https == HttpssvcDnsRcode::NoError {
                    self.histograms.record(
                        &self.build_metric_name("Parsable"),
                        i64::from(self.is_https_parsable.unwrap_or(false)),
                    );
                } else {
                    // Record boolean indicating whether we received an HTTPS record
                    // and an error simultaneously.
                    self.histograms
                        .record(&self.build_metric_name("RecordWithError"), 1);
                }
            }
        }

        if let Some(rcode_https) = self.rcode_https {
            self.histograms
                .record(&self.build_metric_name("DnsRcode"), rcode_https.value());
        }
    }
}

impl Drop for HttpssvcMetrics {
    fn drop(&mut self) {
        self.record_metrics();
    }
}

#[cfg(test)]
mod tests;
