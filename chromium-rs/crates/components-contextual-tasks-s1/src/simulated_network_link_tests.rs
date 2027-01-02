// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `components/mirroring/service/simulated_network_link_unittest.cc`.
//!
//! The C++ fixture runs the link on a mock clock and task runner. Here the
//! clock and the task queue are one [`TaskQueue`], which the fixture advances
//! with `fast_forward_by`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::simulated_network_link::{Config, DeliverCallback, MtuHandling, SimulatedNetworkLink};

/// `SimulatedNetworkLinkTest::DeliveredPacket`.
#[derive(Clone, Debug, PartialEq)]
struct DeliveredPacket {
    data: Vec<u8>,
    arrival_time: TimeTicks,
}

type Log = Rc<RefCell<Vec<DeliveredPacket>>>;

/// The fixture `SimulatedNetworkLinkTest`.
struct Fixture {
    queue: TaskQueue,
}

impl Fixture {
    fn new() -> Self {
        Self {
            queue: TaskQueue::default(),
        }
    }

    /// Makes a link with the fixture's clock and task queue.
    fn link(&self, config: Config, deliver_cb: DeliverCallback) -> SimulatedNetworkLink {
        SimulatedNetworkLink::new(
            config,
            Rc::new(self.queue.clone()),
            self.queue.clone(),
            deliver_cb,
        )
    }

    /// A callback that records each packet with the time it arrived.
    fn recording(&self, log: &Log) -> DeliverCallback {
        let queue = self.queue.clone();
        let log = Rc::clone(log);
        Box::new(move |packet: &[u8]| {
            log.borrow_mut().push(DeliveredPacket {
                data: packet.to_vec(),
                arrival_time: queue.now_ticks(),
            });
        })
    }

    fn fast_forward(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }

    fn now(&self) -> TimeTicks {
        self.queue.now_ticks()
    }
}

fn new_log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

fn sizes(log: &Log) -> Vec<usize> {
    log.borrow().iter().map(|p| p.data.len()).collect()
}

fn micros(value: i64) -> TimeDelta {
    TimeDelta::from_micros(value)
}

#[test]
fn serializes_packets_and_tail_drops_when_queue_exceeds_limit() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 1_000_000,
        per_packet_overhead_bytes: 28,
        queue_limit_bytes: 2500,
        propagation_delay: TimeDelta::from_millis(5),
        max_jitter: TimeDelta::ZERO,
        ..Config::default()
    };

    let delivered = new_log();
    let start_time = f.now();
    let mut link = f.link(config, f.recording(&delivered));

    // Each packet adds 1028 bytes on the wire (1000 payload + 28 overhead). At
    // 1 Mbps that takes 8224 us to serialize. Two fit in the 2500-byte queue
    // (2056 bytes), and the third exceeds it (3084 > 2500) and is tail-dropped.
    let packet1 = vec![1u8; 1000];
    let packet2 = vec![2u8; 1000];
    let packet3 = vec![3u8; 1000];
    link.send(&packet1);
    link.send(&packet2);
    link.send(&packet3);

    assert_eq!(link.stats().packets_sent, 3);
    assert_eq!(link.stats().packets_dropped_by_queue, 1);
    assert_eq!(link.get_queued_bytes(), 2056);

    f.fast_forward(TimeDelta::from_millis(50));

    let delivered = delivered.borrow();
    assert_eq!(delivered.len(), 2);
    assert_eq!(delivered[0].data[0], 1);
    assert_eq!(delivered[1].data[0], 2);
    assert_eq!(delivered[0].arrival_time - start_time, micros(13224));
    assert_eq!(delivered[1].arrival_time - start_time, micros(21448));
    assert_eq!(link.stats().packets_delivered, 2);
    assert_eq!(link.stats().bytes_delivered, 2000);
    assert_eq!(link.stats().max_queueing_delay, micros(8224));
}

#[test]
fn jitter_never_reorders_packets() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 100_000_000,
        propagation_delay: TimeDelta::from_millis(5),
        max_jitter: TimeDelta::from_millis(25),
        seed: 123,
        ..Config::default()
    };

    let delivered = new_log();
    let mut link = f.link(config, f.recording(&delivered));

    const NUM_PACKETS: usize = 40;
    for i in 0..NUM_PACKETS {
        let payload = i as u8;
        link.send(&[payload]);
    }

    f.fast_forward(TimeDelta::from_secs(1));

    let delivered = delivered.borrow();
    assert_eq!(delivered.len(), NUM_PACKETS);
    for i in 0..NUM_PACKETS {
        assert_eq!(delivered[i].data, vec![i as u8]);
        if i > 0 {
            assert!(delivered[i].arrival_time >= delivered[i - 1].arrival_time);
        }
    }
}

#[test]
fn deterministic_seeded_loss_and_dynamic_updates() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 10_000_000,
        propagation_delay: TimeDelta::from_millis(2),
        max_jitter: TimeDelta::ZERO,
        random_loss_rate: 0.05,
        loss_bursts_per_second: 10.0,
        max_loss_burst_packets: 4,
        loss_burst_duration: TimeDelta::from_millis(20),
        seed: 7,
        ..Config::default()
    };

    let delivered_a: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let delivered_b: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let record = |log: &Rc<RefCell<Vec<u8>>>| -> DeliverCallback {
        let log = Rc::clone(log);
        Box::new(move |packet: &[u8]| log.borrow_mut().push(packet[0]))
    };
    let mut link_a = f.link(config.clone(), record(&delivered_a));
    let mut link_b = f.link(config, record(&delivered_b));

    const NUM_PACKETS: usize = 200;
    for i in 0..NUM_PACKETS {
        let payload = i as u8;
        link_a.send(&[payload]);
        link_b.send(&[payload]);
        f.fast_forward(TimeDelta::from_millis(5));
    }
    f.fast_forward(TimeDelta::from_millis(50));

    assert!(link_a.stats().packets_lost_randomly > 0);
    assert!(delivered_a.borrow().len() < NUM_PACKETS);
    assert_eq!(*delivered_a.borrow(), *delivered_b.borrow());

    // Verify dynamic capacity and random loss updates take effect cleanly.
    let dynamic_config = Config {
        capacity_bps: 5_000_000,
        propagation_delay: TimeDelta::from_millis(2),
        max_jitter: TimeDelta::ZERO,
        random_loss_rate: 0.5,
        seed: 9,
        ..Config::default()
    };

    let dynamic_delivered = Rc::new(Cell::new(0i32));
    let count = {
        let dynamic_delivered = Rc::clone(&dynamic_delivered);
        Box::new(move |_packet: &[u8]| dynamic_delivered.set(dynamic_delivered.get() + 1))
    };
    let mut dynamic_link = f.link(dynamic_config, count);

    for i in 0..40 {
        let payload = i as u8;
        dynamic_link.send(&[payload]);
    }
    f.fast_forward(TimeDelta::from_millis(50));

    assert!(dynamic_link.stats().packets_lost_randomly > 0);
    let losses_before_update = dynamic_link.stats().packets_lost_randomly;
    let delivered_before_update = dynamic_delivered.get();
    dynamic_link.set_random_loss_rate(0.0);
    dynamic_link.set_capacity_bps(50_000_000);
    for i in 0..20 {
        let payload = i as u8;
        dynamic_link.send(&[payload]);
    }
    f.fast_forward(TimeDelta::from_millis(50));

    assert_eq!(
        dynamic_link.stats().packets_lost_randomly,
        losses_before_update
    );
    assert_eq!(dynamic_delivered.get() - delivered_before_update, 20);
}

#[test]
fn drops_oversized_packets_when_mtu_handling_is_drop() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 10_000_000,
        propagation_delay: TimeDelta::from_millis(2),
        max_jitter: TimeDelta::ZERO,
        path_mtu_bytes: Some(1420),
        mtu_handling: MtuHandling::DropOversized,
        ..Config::default()
    };

    let delivered = new_log();
    let mut link = f.link(config, f.recording(&delivered));

    // Wire sizes = payload + 28 bytes overhead (1028, 1420, 1421, 1500).
    link.send(&vec![1u8; 1000]);
    link.send(&vec![2u8; 1392]);
    link.send(&vec![3u8; 1393]);
    link.send(&vec![4u8; 1472]);
    f.fast_forward(TimeDelta::from_millis(50));

    assert_eq!(link.stats().packets_sent, 4);
    assert_eq!(link.stats().packets_dropped_by_mtu, 2);
    assert_eq!(link.stats().packets_fragmented, 0);
    assert_eq!(link.stats().fragments_sent, 0);
    assert_eq!(link.stats().packets_delivered, 2);
    assert_eq!(sizes(&delivered), vec![1000, 1392]);
}

#[test]
fn fragments_at_exact_mtu_boundary() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 10_000_000,
        propagation_delay: TimeDelta::from_millis(2),
        max_jitter: TimeDelta::ZERO,
        path_mtu_bytes: Some(1420),
        mtu_handling: MtuHandling::Fragment,
        ..Config::default()
    };

    let delivered = new_log();
    let mut link = f.link(config, f.recording(&delivered));

    // 1392 + 28 == 1420 (exact MTU, unfragmented); 1393 + 28 == 1421 (2 frags).
    link.send(&vec![1u8; 1392]);
    assert_eq!(link.stats().packets_fragmented, 0);
    assert_eq!(link.stats().fragments_sent, 0);

    link.send(&vec![2u8; 1393]);
    f.fast_forward(TimeDelta::from_millis(50));

    assert_eq!(link.stats().packets_sent, 2);
    assert_eq!(link.stats().packets_dropped_by_mtu, 0);
    assert_eq!(link.stats().packets_fragmented, 1);
    assert_eq!(link.stats().fragments_sent, 2);
    assert_eq!(link.stats().packets_delivered, 2);
    assert_eq!(sizes(&delivered), vec![1392, 1393]);
}

#[test]
fn aligns_non_final_fragments_to_eight_bytes_per_rfc791() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 1_000_000,
        propagation_delay: TimeDelta::from_millis(5),
        max_jitter: TimeDelta::ZERO,
        ip_header_bytes: 20,
        per_packet_overhead_bytes: 28,
        path_mtu_bytes: Some(1425),
        mtu_handling: MtuHandling::Fragment,
        ..Config::default()
    };

    let delivered = new_log();
    let first_send_time = f.now();
    let mut link = f.link(config, f.recording(&delivered));

    // `max_last_frag_payload` = 1425 - 20 = 1405 B, while
    // `max_non_final_payload` = (1405 / 8) * 8 = 1400 B. A 2793 B UDP payload
    // has 2801 B of IP payload (2793 + 8 UDP), so it fits in 2 fragments (1400
    // + 1401 IP payload -> 1420 + 1421 = 2841 wire bytes -> 22728 us at 1 Mbps +
    // 5000 us propagation = 27728 us).
    let two_frag_packet = vec![0x5a_u8; 2793];
    link.send(&two_frag_packet);
    f.fast_forward(TimeDelta::from_millis(50));

    assert_eq!(link.stats().packets_fragmented, 1);
    assert_eq!(link.stats().fragments_sent, 2);
    {
        let delivered = delivered.borrow();
        assert_eq!(delivered.len(), 1);
        assert_eq!(delivered[0].data, two_frag_packet);
        assert_eq!(delivered[0].arrival_time - first_send_time, micros(27728));
    }

    // A 2798 B UDP payload has 2806 B of IP payload, so the remainder after the
    // first 1400 B fragment (1406 B) exceeds 1405 B and forces 3 fragments (1420
    // + 1420 + 26 = 2866 wire bytes -> 22928 us + 5000 us = 27928 us).
    let second_send_time = f.now();
    let three_frag_packet = vec![0x6b_u8; 2798];
    link.send(&three_frag_packet);
    f.fast_forward(TimeDelta::from_millis(50));

    assert_eq!(link.stats().packets_fragmented, 2);
    assert_eq!(link.stats().fragments_sent, 5);
    let delivered = delivered.borrow();
    assert_eq!(delivered.len(), 2);
    assert_eq!(delivered[1].data, three_frag_packet);
    assert_eq!(delivered[1].arrival_time - second_send_time, micros(27928));
}

#[test]
fn supports_ipv6_header_overhead_and_mtu_checks() {
    let f = Fixture::new();

    // 1. kDropOversized with IPv6+UDP overhead (48 B) and 1500 B path MTU:
    //    1452 B payload == 1500 wire B (passes); 1453 B and 1472 B drop.
    {
        let config = Config {
            capacity_bps: 10_000_000,
            propagation_delay: TimeDelta::from_millis(2),
            max_jitter: TimeDelta::ZERO,
            per_packet_overhead_bytes: 48,
            ip_header_bytes: 40,
            path_mtu_bytes: Some(1500),
            mtu_handling: MtuHandling::DropOversized,
            ..Config::default()
        };

        let delivered = new_log();
        let mut link = f.link(config, f.recording(&delivered));

        link.send(&vec![1u8; 1452]);
        link.send(&vec![2u8; 1453]);
        link.send(&vec![3u8; 1472]);
        f.fast_forward(TimeDelta::from_millis(50));

        assert_eq!(link.stats().packets_sent, 3);
        assert_eq!(link.stats().packets_dropped_by_mtu, 2);
        assert_eq!(link.stats().packets_delivered, 1);
        assert_eq!(sizes(&delivered), vec![1452]);
    }

    // 2. kFragment with IPv6 overhead (40 B IP, 48 B IP+UDP, 1500 B MTU):
    //    `max_frag_payload` rounds down to an 8-byte boundary (matching RFC 8200
    //    / RFC 791 fragment offset alignment): ((1500 - 40) / 8) * 8 = 1456 B,
    //    with `ip_header_bytes` (40 B) modeled per fragment. A 1472 B payload
    //    (1480 B IP payload) splits into 1496 B + 64 B = 1560 wire bytes.
    {
        let config = Config {
            capacity_bps: 1_000_000,
            propagation_delay: TimeDelta::from_millis(5),
            max_jitter: TimeDelta::ZERO,
            per_packet_overhead_bytes: 48,
            ip_header_bytes: 40,
            path_mtu_bytes: Some(1500),
            mtu_handling: MtuHandling::Fragment,
            ..Config::default()
        };

        let delivered = new_log();
        let mut link = f.link(config, f.recording(&delivered));

        link.send(&vec![4u8; 1452]);
        f.fast_forward(TimeDelta::from_millis(50));

        assert_eq!(link.stats().packets_fragmented, 0);
        assert_eq!(link.stats().fragments_sent, 0);
        let frag_send_time = f.now();
        link.send(&vec![5u8; 1472]);
        f.fast_forward(TimeDelta::from_millis(50));

        assert_eq!(link.stats().packets_fragmented, 1);
        assert_eq!(link.stats().fragments_sent, 2);
        assert_eq!(link.stats().packets_delivered, 2);
        let delivered = delivered.borrow();
        assert_eq!(delivered.len(), 2);
        assert_eq!(delivered[1].data.len(), 1472);
        // 1560 wire bytes at 1 Mbps = 12480 us + 5000 us propagation = 17480 us.
        assert_eq!(delivered[1].arrival_time - frag_send_time, micros(17480));
    }
}

#[test]
fn queue_tail_drop_on_any_fragment_drops_entire_packet_with_precedence() {
    let f = Fixture::new();

    // 1472 B payload over 1420 B MTU produces 1420 B + 100 B fragments.
    // A 1450 B queue accepts fragment 0 (1420 B) and tail-drops fragment 1
    // (1420 + 100 = 1520 > 1450), dropping the entire reassembled packet.
    {
        let config = Config {
            capacity_bps: 1_000_000,
            propagation_delay: TimeDelta::from_millis(5),
            max_jitter: TimeDelta::ZERO,
            queue_limit_bytes: 1450,
            path_mtu_bytes: Some(1420),
            mtu_handling: MtuHandling::Fragment,
            ..Config::default()
        };

        let delivered = new_log();
        let mut link = f.link(config, f.recording(&delivered));

        link.send(&vec![0x11u8; 1472]);
        f.fast_forward(TimeDelta::from_millis(50));

        assert_eq!(link.stats().packets_fragmented, 1);
        assert_eq!(link.stats().fragments_sent, 2);
        assert_eq!(link.stats().packets_dropped_by_queue, 1);
        assert_eq!(link.stats().packets_lost_randomly, 0);
        assert_eq!(link.stats().packets_delivered, 0);
        assert_eq!(delivered.borrow().len(), 0);
    }

    // If fragment 0 suffers random loss (consuming queue space) and fragment 1
    // overflows the queue, `packets_dropped_by_queue` takes precedence over
    // `packets_lost_randomly`.
    {
        let config = Config {
            capacity_bps: 1_000_000,
            propagation_delay: TimeDelta::from_millis(5),
            max_jitter: TimeDelta::ZERO,
            queue_limit_bytes: 1450,
            random_loss_rate: 0.999999,
            seed: 1,
            path_mtu_bytes: Some(1420),
            mtu_handling: MtuHandling::Fragment,
            ..Config::default()
        };

        let delivered = new_log();
        let mut link = f.link(config, f.recording(&delivered));

        link.send(&vec![0x22u8; 1472]);
        f.fast_forward(TimeDelta::from_millis(50));

        assert_eq!(link.stats().packets_fragmented, 1);
        assert_eq!(link.stats().fragments_sent, 2);
        assert_eq!(link.stats().packets_dropped_by_queue, 1);
        assert_eq!(link.stats().packets_lost_randomly, 0);
        assert_eq!(link.stats().packets_delivered, 0);
        assert_eq!(delivered.borrow().len(), 0);
    }
}

#[test]
fn fragments_oversized_packets_and_amplifies_loss() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 1_000_000,
        propagation_delay: TimeDelta::from_millis(5),
        max_jitter: TimeDelta::ZERO,
        path_mtu_bytes: Some(1420),
        mtu_handling: MtuHandling::Fragment,
        ..Config::default()
    };

    let delivered = new_log();
    let start_time = f.now();
    let mut link = f.link(config, f.recording(&delivered));

    // 1472 B UDP payload + 20 B IP + 8 B UDP = 1500 B datagram (1480 B IP
    // payload). Over a 1420 B MTU (max 8-byte-aligned payload 1400 B), this
    // splits into 1420 B + 100 B = 1520 wire bytes (12160 us at 1 Mbps) + 5000 us
    // delay.
    link.send(&vec![0xabu8; 1472]);
    f.fast_forward(TimeDelta::from_millis(50));

    assert_eq!(link.stats().packets_fragmented, 1);
    assert_eq!(link.stats().fragments_sent, 2);
    {
        let delivered = delivered.borrow();
        assert_eq!(delivered.len(), 1);
        assert_eq!(delivered[0].data.len(), 1472);
        assert_eq!(delivered[0].arrival_time - start_time, micros(17160));
    }

    const NUM_PACKETS: i64 = 1000;
    const LOSS_RATE: f64 = 0.05;
    let measure_losses = |path_mtu_bytes: usize, expected_fragments: i64| -> i64 {
        let lossy_config = Config {
            capacity_bps: 100_000_000_000,
            propagation_delay: TimeDelta::from_millis(1),
            max_jitter: TimeDelta::ZERO,
            queue_limit_bytes: 16 * 1024 * 1024,
            random_loss_rate: LOSS_RATE,
            seed: 42,
            path_mtu_bytes: Some(path_mtu_bytes),
            mtu_handling: MtuHandling::Fragment,
            ..Config::default()
        };
        let mut lossy_link = f.link(lossy_config, Box::new(|_packet: &[u8]| {}));

        let packet = vec![0xcdu8; 1472];
        for _ in 0..NUM_PACKETS {
            lossy_link.send(&packet);
        }
        f.fast_forward(TimeDelta::from_millis(100));

        assert_eq!(lossy_link.stats().packets_dropped_by_queue, 0);
        assert_eq!(
            lossy_link.stats().fragments_sent,
            expected_fragments * NUM_PACKETS
        );
        let lost = lossy_link.stats().packets_lost_randomly;
        lost
    };

    // Unfragmented (1500 B MTU -> 1 unit), 2-frag (1420 B MTU -> max 1400 B),
    // 3-frag (720 B MTU -> max 696 B -> 696 + 696 + 88).
    let loss_1 = measure_losses(1500, 0);
    let loss_2 = measure_losses(1420, 2);
    let loss_3 = measure_losses(720, 3);
    let rate_1 = loss_1 as f64 / NUM_PACKETS as f64;
    let rate_2 = loss_2 as f64 / NUM_PACKETS as f64;
    let rate_3 = loss_3 as f64 / NUM_PACKETS as f64;
    assert!((rate_1 - (1.0 - (1.0 - LOSS_RATE).powi(1))).abs() <= 0.02);
    assert!((rate_2 - (1.0 - (1.0 - LOSS_RATE).powi(2))).abs() <= 0.025);
    assert!((rate_3 - (1.0 - (1.0 - LOSS_RATE).powi(3))).abs() <= 0.025);
    assert!(loss_2 > loss_1 * 3 / 2);
    assert!(loss_3 > loss_2);
}

#[test]
fn allows_zero_overhead_when_path_mtu_is_unset() {
    let f = Fixture::new();
    let config = Config {
        capacity_bps: 10_000_000,
        propagation_delay: TimeDelta::from_millis(2),
        max_jitter: TimeDelta::ZERO,
        per_packet_overhead_bytes: 0,
        ..Config::default()
    };

    let delivered = new_log();
    let mut link = f.link(config, f.recording(&delivered));

    link.send(&vec![0x77u8; 1500]);
    f.fast_forward(TimeDelta::from_millis(20));

    assert_eq!(link.stats().packets_delivered, 1);
    assert_eq!(sizes(&delivered), vec![1500]);
}
