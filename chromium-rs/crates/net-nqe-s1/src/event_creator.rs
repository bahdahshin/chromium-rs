// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/nqe/event_creator.h` and `.cc`.

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;

use crate::effective_connection_type::{
    get_name_for_effective_connection_type, EffectiveConnectionType,
};
use crate::network_quality::{NetworkQuality, INVALID_RTT_THROUGHPUT};

/// `NetworkQualityChangedNetLogParams`: the parameters of a
/// `NETWORK_QUALITY_CHANGED` net log event.
fn network_quality_changed_net_log_params(
    http_rtt: TimeDelta,
    transport_rtt: TimeDelta,
    downstream_throughput_kbps: i32,
    effective_connection_type: EffectiveConnectionType,
) -> Dict {
    let mut value = Dict::new();
    // static_cast<int>, which wraps around for values outside the int range.
    value.insert(
        "http_rtt_ms".to_string(),
        Value::Int(http_rtt.in_millis() as i32),
    );
    value.insert(
        "transport_rtt_ms".to_string(),
        Value::Int(transport_rtt.in_millis() as i32),
    );
    value.insert(
        "downstream_throughput_kbps".to_string(),
        Value::Int(downstream_throughput_kbps),
    );
    value.insert(
        "effective_connection_type".to_string(),
        Value::from(get_name_for_effective_connection_type(
            effective_connection_type,
        )),
    );
    value
}

/// `MetricChangedMeaningfully`: returns true if a metric changed enough to be
/// worth a net log event. The change must be at least 100 and the ratio of the
/// values at least 1.2. A change from or to an unavailable value always counts.
fn metric_changed_meaningfully(past_value: i32, current_value: i32) -> bool {
    if (past_value == INVALID_RTT_THROUGHPUT) != (current_value == INVALID_RTT_THROUGHPUT) {
        return true;
    }
    if past_value == INVALID_RTT_THROUGHPUT && current_value == INVALID_RTT_THROUGHPUT {
        return false;
    }
    // Create a new entry only if (i) the difference between the two values
    // exceeds the threshold; and, (ii) the ratio of the values also exceeds the
    // threshold.
    const MIN_DIFFERENCE_IN_METRICS: i32 = 100;
    const MIN_RATIO: f32 = 1.2;
    if past_value.wrapping_sub(current_value).wrapping_abs() < MIN_DIFFERENCE_IN_METRICS {
        // The absolute change in the value is not sufficient.
        return false;
    }
    if (past_value as f32) < MIN_RATIO * (current_value as f32)
        && (current_value as f32) < MIN_RATIO * (past_value as f32)
    {
        // The relative change in the value is not sufficient.
        return false;
    }
    true
}

/// `EventCreator`: adds net log events for the network quality estimator.
pub struct EventCreator<'a> {
    net_log: NetLogWithSource<'a>,
    /// The effective connection type when the net log event was last added.
    past_effective_connection_type: EffectiveConnectionType,
    /// The network quality when the net log event was last added.
    past_network_quality: NetworkQuality,
}

impl<'a> EventCreator<'a> {
    /// Creates an event creator that logs to `net_log`.
    pub fn new(net_log: NetLogWithSource<'a>) -> Self {
        Self {
            net_log,
            past_effective_connection_type: EffectiveConnectionType::Unknown,
            past_network_quality: NetworkQuality::default(),
        }
    }

    /// May add a network quality changed event to the net-internals log if
    /// there is a change in the effective connection type, or a meaningful
    /// change in the values of HTTP RTT, transport RTT or bandwidth.
    pub fn maybe_add_network_quality_changed_event_to_net_log(
        &mut self,
        effective_connection_type: EffectiveConnectionType,
        network_quality: &NetworkQuality,
    ) {
        // Check if any of the network quality metrics changed meaningfully.
        let effective_connection_type_changed =
            self.past_effective_connection_type != effective_connection_type;
        let http_rtt_changed = metric_changed_meaningfully(
            self.past_network_quality.http_rtt().in_millis() as i32,
            network_quality.http_rtt().in_millis() as i32,
        );
        let transport_rtt_changed = metric_changed_meaningfully(
            self.past_network_quality.transport_rtt().in_millis() as i32,
            network_quality.transport_rtt().in_millis() as i32,
        );
        let kbps_changed = metric_changed_meaningfully(
            self.past_network_quality.downstream_throughput_kbps(),
            network_quality.downstream_throughput_kbps(),
        );
        if !effective_connection_type_changed
            && !http_rtt_changed
            && !transport_rtt_changed
            && !kbps_changed
        {
            // None of the metrics changed meaningfully.
            return;
        }

        self.past_effective_connection_type = effective_connection_type;
        self.past_network_quality = *network_quality;
        let http_rtt = network_quality.http_rtt();
        let transport_rtt = network_quality.transport_rtt();
        let downstream_throughput_kbps = network_quality.downstream_throughput_kbps();
        self.net_log
            .add_event_with_params(NetLogEventType::NetworkQualityChanged, || {
                network_quality_changed_net_log_params(
                    http_rtt,
                    transport_rtt,
                    downstream_throughput_kbps,
                    effective_connection_type,
                )
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use chromium_base::time::TimeDelta;
    use net_log_s1::net_log::{NetLog, ThreadSafeObserver};
    use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
    use net_log_s1::net_log_entry::NetLogEntry;
    use net_log_s1::net_log_event_type::NetLogEventType;
    use net_log_s1::net_log_source_type::NetLogSourceType;

    /// Records the type of every net log entry, as the C++
    /// `RecordingNetLogObserver` does.
    #[derive(Default)]
    struct RecordingObserver {
        types: Vec<NetLogEventType>,
    }

    impl ThreadSafeObserver for RecordingObserver {
        fn on_add_entry(&mut self, entry: &NetLogEntry) {
            self.types.push(entry.r#type);
        }
    }

    fn network_quality(http_rtt_ms: i64, transport_rtt_ms: i64, kbps: i32) -> NetworkQuality {
        NetworkQuality::new(
            TimeDelta::from_millis(http_rtt_ms),
            TimeDelta::from_millis(transport_rtt_ms),
            kbps,
        )
    }

    /// Verifies that the net log events are recorded correctly.
    #[test]
    fn notified() {
        let net_log = NetLog::new();
        let observer = Arc::new(Mutex::new(RecordingObserver::default()));
        net_log.add_observer(observer.clone(), NetLogCaptureMode::Default);
        let net_log_with_source = NetLogWithSource::make(Some(&net_log), NetLogSourceType::None);
        let mut event_creator = EventCreator::new(net_log_with_source);
        let count = || {
            observer
                .lock()
                .map(|guard| {
                    guard
                        .types
                        .iter()
                        .filter(|type_| **type_ == NetLogEventType::NetworkQualityChanged)
                        .count()
                })
                .unwrap_or(0)
        };

        let network_quality_100 = network_quality(100, 100, 100);
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::TwoG,
            &network_quality_100,
        );
        assert_eq!(count(), 1);

        // No new entry, since the network quality has not changed.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::TwoG,
            &network_quality_100,
        );
        assert_eq!(count(), 1);

        // A new entry, since the effective connection type has changed.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality_100,
        );
        assert_eq!(count(), 2);

        // No new entry, since the HTTP RTT has not changed meaningfully.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality(110, 100, 100),
        );
        assert_eq!(count(), 2);

        // A new entry, since the HTTP RTT has changed meaningfully.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality(300, 100, 100),
        );
        assert_eq!(count(), 3);

        // A new entry, since the transport RTT has changed meaningfully.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality(300, 300, 100),
        );
        assert_eq!(count(), 4);

        // A new entry, since the bandwidth has changed meaningfully.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality(300, 300, 300),
        );
        assert_eq!(count(), 5);

        // No new entry, since the network quality has not changed meaningfully.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality(300, 300, 300),
        );
        assert_eq!(count(), 5);

        // A new entry, since the bandwidth has changed meaningfully.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality(300, 300, 2000),
        );
        assert_eq!(count(), 6);

        // No new entry, since the bandwidth has not changed by more than 20%.
        event_creator.maybe_add_network_quality_changed_event_to_net_log(
            EffectiveConnectionType::ThreeG,
            &network_quality(300, 300, 2200),
        );
        assert_eq!(count(), 6);
    }

    #[test]
    fn metric_change_needs_both_difference_and_ratio() {
        // Unavailable on one side only is always a change.
        assert!(metric_changed_meaningfully(INVALID_RTT_THROUGHPUT, 10));
        assert!(metric_changed_meaningfully(10, INVALID_RTT_THROUGHPUT));
        // Both unavailable is never a change.
        assert!(!metric_changed_meaningfully(
            INVALID_RTT_THROUGHPUT,
            INVALID_RTT_THROUGHPUT
        ));
        // Difference below 100.
        assert!(!metric_changed_meaningfully(1000, 1050));
        // Difference of 100 or more, but ratio below 1.2.
        assert!(!metric_changed_meaningfully(1000, 1150));
        // Difference of 100 or more and ratio of 1.2 or more.
        assert!(metric_changed_meaningfully(1000, 1300));
        assert!(metric_changed_meaningfully(1300, 1000));
    }
}
