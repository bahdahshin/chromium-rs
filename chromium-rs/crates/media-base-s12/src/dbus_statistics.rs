// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/dbus_statistics.h`: counts of the D-Bus calls that are sent,
//! and of the signals that are received, per service, interface and method.
//!
//! The C++ statistics are one global object. Here they are kept per thread, so
//! that tests on several threads do not share them. A call from a thread that
//! has not called [`initialize`] is ignored, as it is in C++ when there are no
//! statistics. The C++ code also ignores calls from other threads than the one
//! that initialized it; here each thread has its own statistics, so such calls
//! are recorded by that thread's statistics instead.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;

/// `ShowInString`: how much of the names is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShowInString {
    /// Service totals only.
    Service = 0,
    /// Service and interface totals.
    Interface = 1,
    /// Service, interface and method totals.
    Method = 2,
}

/// `FormatString`: which numbers are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatString {
    /// Raw totals only.
    Totals,
    /// Per minute only.
    PerMinute,
    /// Totals and per minute.
    All,
}

/// `StatKey`: the service, interface and method of a statistic. The order is
/// the one of the C++ `std::tie`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StatKey {
    service: String,
    interface: String,
    method: String,
}

/// `StatValue`: the counts of one statistic.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct StatValue {
    sent_method_calls: i32,
    received_signals: i32,
    sent_blocking_method_calls: i32,
}

/// `DBusStatistics::StatType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatType {
    SentMethodCalls,
    ReceivedSignals,
    SentBlockingMethodCalls,
}

/// `DBusStatistics`: the statistics of one thread.
struct DBusStatistics {
    stats: BTreeMap<StatKey, StatValue>,
    start_time: Instant,
}

impl DBusStatistics {
    fn new() -> Self {
        Self {
            stats: BTreeMap::new(),
            start_time: Instant::now(),
        }
    }

    /// `DBusStatistics::AddStat`: adds one to the count of `kind`.
    fn add_stat(&mut self, service: &str, interface: &str, method: &str, kind: StatType) {
        let stat = self.get_stats(service, interface, method, true);
        let Some(stat) = stat else {
            return;
        };
        match kind {
            StatType::SentMethodCalls => {
                stat.sent_method_calls = stat.sent_method_calls.saturating_add(1);
            }
            StatType::ReceivedSignals => {
                stat.received_signals = stat.received_signals.saturating_add(1);
            }
            StatType::SentBlockingMethodCalls => {
                stat.sent_blocking_method_calls = stat.sent_blocking_method_calls.saturating_add(1);
            }
        }
    }

    /// `DBusStatistics::GetStats`: the entry of a statistic. If `add_stat` is
    /// true, a missing entry is added.
    fn get_stats(
        &mut self,
        service: &str,
        interface: &str,
        method: &str,
        add_stat: bool,
    ) -> Option<&mut StatValue> {
        let key = StatKey {
            service: service.to_owned(),
            interface: interface.to_owned(),
            method: method.to_owned(),
        };
        if add_stat {
            Some(self.stats.entry(key).or_default())
        } else {
            self.stats.get_mut(&key)
        }
    }
}

thread_local! {
    /// `g_dbus_statistics`: `None` until [`initialize`] is called.
    static STATISTICS: RefCell<Option<DBusStatistics>> = const { RefCell::new(None) };
}

/// Runs `f` on the statistics of this thread, if there are some.
fn with_statistics<R>(f: impl FnOnce(&mut DBusStatistics) -> R) -> Option<R> {
    STATISTICS.with(|cell| {
        let mut guard = cell.borrow_mut();
        guard.as_mut().map(f)
    })
}

/// `statistics::Initialize`: starts new statistics, and drops the old ones.
pub fn initialize() {
    STATISTICS.with(|cell| {
        *cell.borrow_mut() = Some(DBusStatistics::new());
    });
}

/// `statistics::Shutdown`: drops the statistics.
pub fn shutdown() {
    STATISTICS.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

/// `statistics::AddSentMethodCall`.
pub fn add_sent_method_call(service: &str, interface: &str, method: &str) {
    with_statistics(|stats| {
        stats.add_stat(service, interface, method, StatType::SentMethodCalls);
    });
}

/// `statistics::AddReceivedSignal`.
pub fn add_received_signal(service: &str, interface: &str, method: &str) {
    with_statistics(|stats| {
        stats.add_stat(service, interface, method, StatType::ReceivedSignals);
    });
}

/// `statistics::AddBlockingSentMethodCall`.
pub fn add_blocking_sent_method_call(service: &str, interface: &str, method: &str) {
    with_statistics(|stats| {
        stats.add_stat(
            service,
            interface,
            method,
            StatType::SentBlockingMethodCalls,
        );
    });
}

/// `statistics::GetAsString`: one line per service, interface or method that
/// has calls, in the order of the names. Each line ends with a newline.
pub fn get_as_string(show: ShowInString, format: FormatString) -> String {
    with_statistics(|statistics| format_statistics(statistics, show, format))
        .unwrap_or_else(|| "DBusStatistics not initialized.".to_owned())
}

fn format_statistics(
    statistics: &DBusStatistics,
    show: ShowInString,
    format: FormatString,
) -> String {
    if statistics.stats.is_empty() {
        return "No DBus calls.".to_owned();
    }
    // The minutes are at least one, so that a per-minute number can be made.
    let elapsed = statistics.start_time.elapsed();
    let minutes = elapsed.as_secs() / 60;
    let dminutes = i32::try_from(minutes).unwrap_or(i32::MAX).max(1);

    let mut result = String::new();
    let mut sent: i32 = 0;
    let mut received: i32 = 0;
    let mut sent_blocking: i32 = 0;
    // Stats are in order by service, then interface, then method.
    let entries: Vec<(&StatKey, &StatValue)> = statistics.stats.iter().collect();
    for (index, (stat_key, stat)) in entries.iter().enumerate() {
        sent = sent.saturating_add(stat.sent_method_calls);
        received = received.saturating_add(stat.received_signals);
        sent_blocking = sent_blocking.saturating_add(stat.sent_blocking_method_calls);

        // If this is not the last stat, and the next stat matches this one,
        // the counts continue on to the next stat.
        if let Some((next_key, _)) = entries.get(index + 1) {
            if next_key.service == stat_key.service
                && (show < ShowInString::Interface || next_key.interface == stat_key.interface)
                && (show < ShowInString::Method || next_key.method == stat_key.method)
            {
                continue;
            }
        }
        if sent == 0 && received == 0 && sent_blocking == 0 {
            // No stats were collected for this line, skip it.
            continue;
        }

        // Add a line to the result, and clear the counts.
        let mut line = String::new();
        if show == ShowInString::Service {
            line.push_str(&stat_key.service);
        } else {
            // The interface usually includes the service, so both are not shown.
            line.push_str(&stat_key.interface);
            if show >= ShowInString::Method {
                line.push('.');
                line.push_str(&stat_key.method);
            }
        }
        line.push(':');
        if sent_blocking != 0 {
            line.push_str(" Sent (BLOCKING):");
            push_count(&mut line, format, sent_blocking, dminutes);
        }
        if sent != 0 {
            line.push_str(" Sent:");
            push_count(&mut line, format, sent, dminutes);
        }
        if received != 0 {
            line.push_str(" Received:");
            push_count(&mut line, format, received, dminutes);
        }
        result.push_str(&line);
        result.push('\n');
        sent = 0;
        sent_blocking = 0;
        received = 0;
    }
    result
}

/// Adds a count in the format of `format`: the total, the count per minute, or
/// both.
fn push_count(line: &mut String, format: FormatString, count: i32, dminutes: i32) {
    let per_minute = count / dminutes;
    match format {
        FormatString::Totals => line.push_str(&format!(" {count}")),
        FormatString::PerMinute => line.push_str(&format!(" {per_minute}/min")),
        FormatString::All => line.push_str(&format!(" {count} ({per_minute}/min)")),
    }
}

/// `dbus::statistics::testing`.
pub mod testing {
    use super::{with_statistics, StatValue};

    /// `statistics::testing::GetCalls`: the counts of one statistic, as
    /// `(sent, received, blocking)`. Returns `None` if there are no statistics
    /// or no entry for the names.
    pub fn get_calls(service: &str, interface: &str, method: &str) -> Option<(i32, i32, i32)> {
        let value: Option<StatValue> = with_statistics(|statistics| {
            statistics
                .get_stats(service, interface, method, false)
                .copied()
        })
        .flatten();
        value.map(|stat| {
            (
                stat.sent_method_calls,
                stat.received_signals,
                stat.sent_blocking_method_calls,
            )
        })
    }
}

#[cfg(test)]
#[path = "dbus_statistics_tests.rs"]
mod tests;
