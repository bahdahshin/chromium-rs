// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `SocketWatcher` from `net/nqe/socket_watcher.h` and `socket_watcher.cc`.
//!
//! A socket watcher receives the RTT observations of one socket. It passes the
//! observations on to the network quality estimator, at most once per
//! minimum notification interval. The callback runs on the task runner that
//! the watcher is given, as the C++ posts it there.

use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_base_s1::ip_address::IPAddress;
use net_nqe_s1::network_quality_estimator_util::IPHash;
use net_nqe_s1::socket_watcher_factory::OnUpdatedRttAvailableCallback;
use net_socket_s1::socket_performance_watcher::SocketPerformanceWatcher;
use net_socket_s1::socket_performance_watcher_factory::Protocol;

/// `ShouldNotifyRTTCallback`: whether an RTT observation should be notified
/// now, whatever the minimum interval says. Called with the current time.
pub type ShouldNotifyRttCallback = Rc<dyn Fn(TimeTicks) -> bool>;

/// The task runner that the watcher posts its callbacks to. The watcher needs
/// two things of it: whether the current code runs on it, and posting a task.
pub trait TaskRunner {
    /// `RunsTasksInCurrentSequence`.
    fn runs_tasks_in_current_sequence(&self) -> bool;

    /// `PostTask`: runs `task` on the runner, after the tasks posted before it.
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// `CalculateIPHash`: a number for the remote host. For IPv4 it is the first
/// four bytes, for IPv6 the first eight, and for an IPv4-mapped IPv6 address
/// the last four bytes of the address.
fn calculate_ip_hash(ip_addr: &IPAddress) -> Option<IPHash> {
    let bytes = ip_addr.bytes().data();
    // For IPv4, the first four bytes are taken. For IPv6, the first 8 bytes are
    // taken. For IPv4MappedIPv6, the last 4 bytes are taken.
    let (index_min, index_max) = if ip_addr.is_ipv4_mapped_ipv6() {
        (12, 16)
    } else if ip_addr.is_ipv4() {
        (0, 4)
    } else {
        (0, 8)
    };
    let mut result: IPHash = 0;
    for index in index_min..index_max {
        let byte = bytes.get(index).copied().unwrap_or(0);
        result = (result << 8) | IPHash::from(byte);
    }
    Some(result)
}

/// `nqe::internal::SocketWatcher`: watches the RTT of one socket.
pub struct SocketWatcher<'a> {
    /// Transport layer protocol used by the socket that `this` is watching.
    protocol: Protocol,
    task_runner: Rc<dyn TaskRunner>,
    /// Called every time a new RTT observation is available.
    updated_rtt_observation_callback: OnUpdatedRttAvailableCallback,
    /// Called to determine if the RTT notification should be notified.
    should_notify_rtt_callback: ShouldNotifyRttCallback,
    /// Minimum interval between consecutive incoming notifications.
    rtt_notifications_minimum_interval: TimeDelta,
    /// True if the RTT of sockets to private addresses can be used.
    allow_rtt_private_address: bool,
    /// True if the RTT observations of this socket can be notified.
    run_rtt_callback: bool,
    /// When this was last notified of an updated RTT. Null at first.
    last_rtt_notification: TimeTicks,
    tick_clock: &'a dyn Clock,
    /// True once the first RTT notification from a QUIC connection was received.
    first_quic_rtt_notification_received: bool,
    /// An identifier for the remote host that this socket connects to.
    host: Option<IPHash>,
}

impl<'a> SocketWatcher<'a> {
    /// Creates a socket watcher for a socket of `protocol` that connects to
    /// `address`. `min_notification_interval` is the least time between two
    /// notifications. `allow_rtt_private_address` allows the RTT of sockets to
    /// private addresses.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        protocol: Protocol,
        address: &IPAddress,
        min_notification_interval: TimeDelta,
        allow_rtt_private_address: bool,
        task_runner: Rc<dyn TaskRunner>,
        updated_rtt_observation_callback: OnUpdatedRttAvailableCallback,
        should_notify_rtt_callback: ShouldNotifyRttCallback,
        tick_clock: &'a dyn Clock,
    ) -> Self {
        Self {
            protocol,
            task_runner,
            updated_rtt_observation_callback,
            should_notify_rtt_callback,
            rtt_notifications_minimum_interval: min_notification_interval,
            allow_rtt_private_address,
            run_rtt_callback: allow_rtt_private_address || address.is_publicly_routable(),
            last_rtt_notification: TimeTicks::default(),
            tick_clock,
            first_quic_rtt_notification_received: false,
            host: calculate_ip_hash(address),
        }
    }
}

impl SocketPerformanceWatcher for SocketWatcher<'_> {
    fn should_notify_updated_rtt(&self) -> bool {
        if !self.run_rtt_callback {
            return false;
        }

        let now = self.tick_clock.now_ticks();
        if self.task_runner.runs_tasks_in_current_sequence() {
            // Lets the watcher send more frequent RTT observations when very few
            // sockets are receiving data.
            if (self.should_notify_rtt_callback)(now) {
                return true;
            }
        }

        // Do not allow incoming notifications if the last one was more recent
        // than the minimum interval. This reduces the overhead of obtaining the
        // RTT values. A watcher may still notify once per interval, so that no
        // watcher starves.
        now - self.last_rtt_notification >= self.rtt_notifications_minimum_interval
    }

    fn on_updated_rtt_available(&mut self, rtt: TimeDelta) {
        // tcp_socket_posix may report an RTT of 1 microsecond when the RTT was
        // actually invalid. Connections to private addresses, such as localhost,
        // typically have a small RTT, so they are allowed through.
        if !self.allow_rtt_private_address && rtt <= TimeDelta::from_micros(1) {
            return;
        }

        if !self.first_quic_rtt_notification_received && self.protocol == Protocol::Quic {
            // The first RTT sample from a QUIC connection may be generated
            // synthetically, and may not reflect the network quality.
            self.first_quic_rtt_notification_received = true;
            return;
        }

        self.last_rtt_notification = self.tick_clock.now_ticks();
        let callback = Rc::clone(&self.updated_rtt_observation_callback);
        let protocol = self.protocol;
        let host = self.host;
        self.task_runner
            .post_task(Box::new(move || callback(protocol, rtt, host)));
    }

    fn on_connection_changed(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    /// A task runner whose tasks run when the test calls `run_until_idle`, as
    /// `RunLoop().RunUntilIdle()`. The current code always runs on it.
    #[derive(Default)]
    struct TestTaskRunner {
        tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    }

    impl TestTaskRunner {
        fn run_until_idle(&self) {
            loop {
                let task = self.tasks.borrow_mut().pop_front();
                let Some(task) = task else { break };
                task();
            }
        }
    }

    impl TaskRunner for TestTaskRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            true
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push_back(task);
        }
    }

    /// The parameters that the RTT callback saw, and whether it ran.
    #[derive(Default)]
    struct CallbackParams {
        rtt: TimeDelta,
        host: Option<IPHash>,
        executed: bool,
    }

    /// The test state of a socket watcher: the callbacks and the runner.
    struct Fixture {
        runner: Rc<TestTaskRunner>,
        params: Rc<RefCell<CallbackParams>>,
        should_notify: Rc<Cell<bool>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                runner: Rc::new(TestTaskRunner::default()),
                params: Rc::new(RefCell::new(CallbackParams::default())),
                should_notify: Rc::new(Cell::new(false)),
            }
        }

        /// `OnUpdatedRTTAvailableStoreParams`: stores the parameters. The previous
        /// call must have been checked first.
        fn store_params_callback(&self) -> OnUpdatedRttAvailableCallback {
            let params = Rc::clone(&self.params);
            Rc::new(move |_protocol, rtt, host| {
                let mut params = params.borrow_mut();
                assert!(!params.executed);
                params.rtt = rtt;
                params.host = host;
                params.executed = true;
            })
        }

        /// `OnUpdatedRTTAvailable`: only records that it ran.
        fn executed_callback(&self) -> OnUpdatedRttAvailableCallback {
            let params = Rc::clone(&self.params);
            Rc::new(move |_protocol, _rtt, _host| {
                let mut params = params.borrow_mut();
                assert!(!params.executed);
                params.executed = true;
            })
        }

        /// `ShouldNotifyRTTCallback`: the value of `should_notify`.
        fn should_notify_callback(&self) -> ShouldNotifyRttCallback {
            let should_notify = Rc::clone(&self.should_notify);
            Rc::new(move |_now| should_notify.get())
        }

        fn reset_params(&self) {
            *self.params.borrow_mut() = CallbackParams::default();
            self.should_notify.set(false);
        }
    }

    fn address(literal: &str) -> IPAddress {
        let mut ip_address = IPAddress::new(&[]);
        assert!(ip_address.assign_from_ip_literal(literal));
        ip_address
    }

    #[test]
    fn notifications_throttled() {
        let tick_clock = TestClock::default();
        let fixture = Fixture::new();
        // Use a public IP address so that the socket watcher runs the RTT callback.
        let ip_address = address("157.0.0.1");
        let mut socket_watcher = SocketWatcher::new(
            Protocol::Tcp,
            &ip_address,
            TimeDelta::from_millis(2000),
            false,
            fixture.runner.clone(),
            fixture.executed_callback(),
            fixture.should_notify_callback(),
            &tick_clock,
        );
        assert!(socket_watcher.should_notify_updated_rtt());
        socket_watcher.on_updated_rtt_available(TimeDelta::from_secs(10));
        fixture.runner.run_until_idle();
        fixture.reset_params();
        assert!(!socket_watcher.should_notify_updated_rtt());

        tick_clock.advance(TimeDelta::from_millis(1000));
        // The minimum interval between consecutive notifications is 2000 msec.
        assert!(!socket_watcher.should_notify_updated_rtt());

        // Advance the clock by 1000 msec more, so that the current time is at
        // least 2000 msec after the last notification.
        tick_clock.advance(TimeDelta::from_millis(1000));
        assert!(socket_watcher.should_notify_updated_rtt());
        fixture.reset_params();
        socket_watcher.on_updated_rtt_available(TimeDelta::from_secs(10));
        assert!(!socket_watcher.should_notify_updated_rtt());

        // The global check allows an RTT notification.
        fixture.should_notify.set(true);
        assert!(socket_watcher.should_notify_updated_rtt());
    }

    #[test]
    fn quic_first_notification_dropped() {
        let tick_clock = TestClock::default();
        let fixture = Fixture::new();
        // Use a public IP address so that the socket watcher runs the RTT callback.
        let ip_address = address("157.0.0.1");
        let mut socket_watcher = SocketWatcher::new(
            Protocol::Quic,
            &ip_address,
            TimeDelta::from_millis(2000),
            false,
            fixture.runner.clone(),
            fixture.store_params_callback(),
            fixture.should_notify_callback(),
            &tick_clock,
        );
        assert!(socket_watcher.should_notify_updated_rtt());
        socket_watcher.on_updated_rtt_available(TimeDelta::from_secs(10));
        fixture.runner.run_until_idle();

        // The first notification from a QUIC connection is dropped, and the
        // watcher may notify again.
        assert_eq!(TimeDelta::default(), fixture.params.borrow().rtt);
        assert!(!fixture.params.borrow().executed);
        assert!(socket_watcher.should_notify_updated_rtt());

        socket_watcher.on_updated_rtt_available(TimeDelta::from_secs(2));
        fixture.runner.run_until_idle();
        assert_eq!(TimeDelta::from_secs(2), fixture.params.borrow().rtt);
        fixture.reset_params();

        assert!(!socket_watcher.should_notify_updated_rtt());
        tick_clock.advance(TimeDelta::from_millis(1000));
        // The minimum interval between consecutive notifications is 2000 msec.
        assert!(!socket_watcher.should_notify_updated_rtt());

        // Advance the clock by 1000 msec more, so that the current time is at
        // least 2000 msec after the last notification.
        tick_clock.advance(TimeDelta::from_millis(1000));
        assert!(socket_watcher.should_notify_updated_rtt());
    }

    #[test]
    fn private_address_rtt_not_notified() {
        let tick_clock = TestClock::default();
        let tests = [
            ("157.0.0.1", true),
            ("127.0.0.1", false),
            ("192.168.0.1", false),
            ("::1", false),
            ("0.0.0.0", false),
            ("2607:f8b0:4006:819::200e", true),
        ];
        for (literal, expect_should_notify_rtt) in tests {
            let fixture = Fixture::new();
            let ip_address = address(literal);
            let mut socket_watcher = SocketWatcher::new(
                Protocol::Tcp,
                &ip_address,
                TimeDelta::from_millis(2000),
                false,
                fixture.runner.clone(),
                fixture.executed_callback(),
                fixture.should_notify_callback(),
                &tick_clock,
            );
            assert_eq!(
                expect_should_notify_rtt,
                socket_watcher.should_notify_updated_rtt(),
                "address {literal}"
            );
            socket_watcher.on_updated_rtt_available(TimeDelta::from_secs(10));
            fixture.runner.run_until_idle();
            fixture.reset_params();
            assert!(!socket_watcher.should_notify_updated_rtt());
        }
    }

    #[test]
    fn remote_host_ip_hash_computed_correctly() {
        let tick_clock = TestClock::default();
        let tests = [
            // IPv4.
            ("112.112.112.100", 0x0000_0000_7070_7064_u64),
            ("112.112.112.250", 0x0000_0000_7070_70fa_u64),
            // IPv6.
            (
                "2001:0db8:85a3:0000:0000:8a2e:0370:7334",
                0x2001_0db8_85a3_0000_u64,
            ),
            // Shortened IPv6.
            ("2001:db8:85a3::8a2e:370:7334", 0x2001_0db8_85a3_0000_u64),
        ];
        for (literal, host) in tests {
            let fixture = Fixture::new();
            let ip_address = address(literal);
            let mut socket_watcher = SocketWatcher::new(
                Protocol::Tcp,
                &ip_address,
                TimeDelta::from_millis(2000),
                false,
                fixture.runner.clone(),
                fixture.store_params_callback(),
                fixture.should_notify_callback(),
                &tick_clock,
            );
            assert!(socket_watcher.should_notify_updated_rtt());
            socket_watcher.on_updated_rtt_available(TimeDelta::from_secs(10));
            fixture.runner.run_until_idle();
            {
                let params = fixture.params.borrow();
                assert!(params.executed, "address {literal}");
                assert_eq!(TimeDelta::from_secs(10), params.rtt);
                assert_eq!(Some(host), params.host, "address {literal}");
            }
            assert!(!socket_watcher.should_notify_updated_rtt());
        }
    }
}
