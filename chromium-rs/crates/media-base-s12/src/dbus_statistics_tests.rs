// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;

/// `DBusStatisticsTest`: the statistics are started for each test, and dropped
/// at the end of it.
struct Fixture;

impl Fixture {
    fn new() -> Self {
        initialize();
        Self
    }

    fn add_test_method_calls(&self) {
        add_sent_method_call("service1", "service1.interface1", "method1");
        add_received_signal("service1", "service1.interface1", "method1");
        add_blocking_sent_method_call("service1", "service1.interface1", "method1");
        add_sent_method_call("service1", "service1.interface1", "method2");
        add_sent_method_call("service1", "service1.interface1", "method2");
        add_received_signal("service1", "service1.interface1", "method2");
        add_sent_method_call("service1", "service1.interface1", "method3");
        add_sent_method_call("service1", "service1.interface1", "method3");
        add_sent_method_call("service1", "service1.interface1", "method3");
        add_sent_method_call("service1", "service1.interface2", "method1");
        add_sent_method_call("service1", "service1.interface2", "method2");
        add_sent_method_call("service2", "service2.interface1", "method1");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        shutdown();
    }
}

#[test]
fn test_dbus_stats_basic() {
    let _fixture = Fixture::new();

    // Add a sent call.
    add_sent_method_call("service1", "service1.interface1", "method1");
    assert_eq!(
        testing::get_calls("service1", "service1.interface1", "method1"),
        Some((1, 0, 0))
    );

    // Add a received call.
    add_received_signal("service1", "service1.interface1", "method1");
    assert_eq!(
        testing::get_calls("service1", "service1.interface1", "method1"),
        Some((1, 1, 0))
    );

    // Add a blocking call.
    add_blocking_sent_method_call("service1", "service1.interface1", "method1");
    assert_eq!(
        testing::get_calls("service1", "service1.interface1", "method1"),
        Some((1, 1, 1))
    );
}

#[test]
fn test_dbus_stats_multi() {
    let fixture = Fixture::new();

    // Add some more stats, to access several different stats.
    fixture.add_test_method_calls();

    // All entries can be found, and their counts were incremented correctly.
    assert_eq!(
        testing::get_calls("service1", "service1.interface1", "method1"),
        Some((1, 1, 1))
    );
    assert_eq!(
        testing::get_calls("service1", "service1.interface1", "method2"),
        Some((2, 1, 0))
    );
    assert_eq!(
        testing::get_calls("service1", "service1.interface1", "method3"),
        Some((3, 0, 0))
    );
    assert_eq!(
        testing::get_calls("service1", "service1.interface2", "method1"),
        Some((1, 0, 0))
    );
    assert_eq!(
        testing::get_calls("service1", "service1.interface2", "method2"),
        Some((1, 0, 0))
    );
    assert_eq!(
        testing::get_calls("service2", "service2.interface1", "method1"),
        Some((1, 0, 0))
    );
    assert_eq!(
        testing::get_calls("service1", "service1.interface3", "method2"),
        None
    );
}

#[test]
fn test_get_as_string() {
    let fixture = Fixture::new();

    let output_none = get_as_string(ShowInString::Service, FormatString::Totals);
    assert_eq!("No DBus calls.", output_none);

    fixture.add_test_method_calls();

    let output_service = get_as_string(ShowInString::Service, FormatString::Totals);
    let expected_output_service = "service1: Sent (BLOCKING): 1 Sent: 8 Received: 2\n\
                                   service2: Sent: 1\n";
    assert_eq!(expected_output_service, output_service);

    let output_interface = get_as_string(ShowInString::Interface, FormatString::Totals);
    let expected_output_interface = "service1.interface1: Sent (BLOCKING): 1 Sent: 6 Received: 2\n\
                                     service1.interface2: Sent: 2\n\
                                     service2.interface1: Sent: 1\n";
    assert_eq!(expected_output_interface, output_interface);

    let output_per_minute = get_as_string(ShowInString::Interface, FormatString::PerMinute);
    let expected_output_per_minute = "service1.interface1: Sent (BLOCKING): 1/min Sent: 6/min\
                                      \x20Received: 2/min\n\
                                      service1.interface2: Sent: 2/min\n\
                                      service2.interface1: Sent: 1/min\n";
    assert_eq!(expected_output_per_minute, output_per_minute);

    let output_all = get_as_string(ShowInString::Interface, FormatString::All);
    let expected_output_all = "service1.interface1: Sent (BLOCKING): 1 (1/min) Sent: 6 (6/min)\
                               \x20Received: 2 (2/min)\n\
                               service1.interface2: Sent: 2 (2/min)\n\
                               service2.interface1: Sent: 1 (1/min)\n";
    assert_eq!(expected_output_all, output_all);

    let output_method = get_as_string(ShowInString::Method, FormatString::Totals);
    let expected_output_method =
        "service1.interface1.method1: Sent (BLOCKING): 1 Sent: 1 Received: 1\n\
                                  service1.interface1.method2: Sent: 2 Received: 1\n\
                                  service1.interface1.method3: Sent: 3\n\
                                  service1.interface2.method1: Sent: 1\n\
                                  service1.interface2.method2: Sent: 1\n\
                                  service2.interface1.method1: Sent: 1\n";
    assert_eq!(expected_output_method, output_method);
}
