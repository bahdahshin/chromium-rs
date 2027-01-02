// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/mirroring/service/simulated_network_link.h` and `.cc`.
//!
//! A link that simulates a bottleneck queue, serialization delay, propagation
//! delay with jitter, random loss, loss bursts, and an MTU. Packets are
//! delivered through a task queue, at the times that the model computes.
//!
//! ## Differences from the C++
//!
//! - The clock is an `Rc<dyn Clock>`, and the task runner is a [`TaskQueue`],
//!   whose clock is the one of the link for the posted deliveries. A null
//!   clock, task runner or callback of the C++ constructor cannot be passed.
//! - The stats are shared with the posted deliveries, which update them, so
//!   [`SimulatedNetworkLink::stats`] returns a `Ref` instead of a reference.
//!   A delivery that is due after the link is dropped does nothing, as the
//!   `WeakPtr` of the C++ code makes it.
//! - The delivery callback is called after the stats are updated, with no
//!   borrow of the stats held, so it may read them.
//! - The `CHECK` on `mtu_handling` is not written: the enum has only the two
//!   values that the check allows.
//! - The `Config` and `Stats` types are plain values. The C++ `Config` copy
//!   operations are `Clone`.
//! - The sums of the sizes use `i64` and saturating operations, where the C++
//!   uses `int64_t` products. The values that the tests use do not overflow.

use std::cell::{Ref, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};

/// `SimulatedNetworkLink::MtuHandling`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MtuHandling {
    /// Drop packets whose wire size exceeds `path_mtu_bytes` (MTU black hole).
    #[default]
    DropOversized,
    /// Fragment oversized packets per RFC 791: non-final fragments use
    /// 8-byte-aligned payloads, and the final fragment uses up to
    /// `path_mtu_bytes - ip_header_bytes` bytes (each modeled with
    /// `ip_header_bytes` overhead). Each fragment independently traverses the
    /// bottleneck queue and loss model; any dropped fragment drops the
    /// reassembled packet.
    Fragment,
}

/// `SimulatedNetworkLink::Config`.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Bottleneck capacity, in bits per second.
    pub capacity_bps: i64,
    /// Per-packet overhead added to the payload size when computing
    /// serialization time and queue occupancy (e.g. 28 for IPv4+UDP, 48 for
    /// IPv6+UDP).
    pub per_packet_overhead_bytes: usize,
    /// IP header size included in `per_packet_overhead_bytes` (e.g. 20 for IPv4,
    /// 40 for IPv6). Used when calculating fragment payload sizes if
    /// `path_mtu_bytes` is set.
    pub ip_header_bytes: usize,
    /// Optional path MTU in wire bytes (including IP and UDP headers). When
    /// unset, packets of any size traverse the link as a single datagram.
    pub path_mtu_bytes: Option<usize>,
    /// How packets exceeding `path_mtu_bytes` are handled.
    pub mtu_handling: MtuHandling,
    /// Maximum number of bytes that can be queued at the bottleneck, including
    /// the packet currently being serialized.
    pub queue_limit_bytes: usize,
    /// Fixed one-way propagation delay.
    pub propagation_delay: TimeDelta,
    /// Maximum additional, uniformly distributed, per-packet delay.
    pub max_jitter: TimeDelta,
    /// Probability that any given packet is lost, independently of others.
    pub random_loss_rate: f64,
    /// Average number of loss bursts per second (Poisson process in time).
    pub loss_bursts_per_second: f64,
    /// Maximum number of consecutive packets lost in a single burst. The
    /// burst length is uniformly distributed in [1, max_loss_burst_packets].
    pub max_loss_burst_packets: i32,
    /// A burst only affects packets sent within this long after it starts, so
    /// that bursts model short periods of bad radio conditions rather than
    /// targeting whichever packets happen to be sent next.
    pub loss_burst_duration: TimeDelta,
    /// Seed for the pseudo-random number generator.
    pub seed: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            capacity_bps: 30_000_000,
            per_packet_overhead_bytes: 28,
            ip_header_bytes: 20,
            path_mtu_bytes: None,
            mtu_handling: MtuHandling::DropOversized,
            queue_limit_bytes: 256 * 1024,
            propagation_delay: TimeDelta::from_millis(5),
            max_jitter: TimeDelta::from_millis(20),
            random_loss_rate: 0.0,
            loss_bursts_per_second: 0.0,
            max_loss_burst_packets: 5,
            loss_burst_duration: TimeDelta::from_millis(20),
            seed: 1,
        }
    }
}

/// `SimulatedNetworkLink::Stats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub packets_sent: i64,
    pub packets_delivered: i64,
    /// Packets lost to random or burst loss. If a fragmented packet experiences
    /// both a queue drop on one fragment and random loss on another,
    /// `packets_dropped_by_queue` takes precedence over `packets_lost_randomly`.
    pub packets_lost_randomly: i64,
    /// Packets tail-dropped because the packet (or at least one fragment of a
    /// fragmented packet) exceeded `queue_limit_bytes`.
    pub packets_dropped_by_queue: i64,
    /// Packets dropped because wire size exceeded `path_mtu_bytes` under
    /// `MtuHandling::DropOversized`.
    pub packets_dropped_by_mtu: i64,
    /// Packets exceeding `path_mtu_bytes` that were fragmented under
    /// `MtuHandling::Fragment`.
    pub packets_fragmented: i64,
    /// Total fragments generated for packets exceeding `path_mtu_bytes` under
    /// `MtuHandling::Fragment` (does not count unfragmented datagrams).
    pub fragments_sent: i64,
    pub bytes_sent: i64,
    pub bytes_delivered: i64,
    pub max_queueing_delay: TimeDelta,
}

/// `SimulatedNetworkLink::DeliverCallback`.
pub type DeliverCallback = Box<dyn FnMut(&[u8])>;

/// `SimulatedNetworkLink::TransmitResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TransmitResult {
    dropped_by_queue: bool,
    lost_randomly: bool,
    arrival_time: TimeTicks,
}

/// The state that the posted deliveries share with the link.
struct Shared {
    stats: Stats,
    deliver_cb: DeliverCallback,
}

const MICROSECONDS_PER_SECOND: i64 = 1_000_000;

/// `SimulatedNetworkLink`.
pub struct SimulatedNetworkLink {
    config: Config,
    clock: Rc<dyn Clock>,
    task_queue: TaskQueue,
    shared: Rc<RefCell<Shared>>,
    rng_state: u32,
    // Time at which the bottleneck finishes serializing all queued packets.
    busy_until: TimeTicks,
    // Arrival time of the most recently scheduled packet, used to prevent
    // reordering.
    last_arrival_time: TimeTicks,
    // Time at which the next loss burst begins, if bursts are enabled.
    next_loss_burst_time: TimeTicks,
    // Number of packets still to be lost in the current burst, and when the
    // current burst ends.
    remaining_burst_losses: i32,
    burst_end_time: TimeTicks,
}

impl SimulatedNetworkLink {
    /// `SimulatedNetworkLink(config, clock, task_runner, deliver_cb)`.
    ///
    /// # Panics
    ///
    /// Panics if `config` is not valid, as the `CHECK`s of the C++ constructor
    /// require.
    pub fn new(
        config: Config,
        clock: Rc<dyn Clock>,
        task_queue: TaskQueue,
        deliver_cb: DeliverCallback,
    ) -> Self {
        assert!(config.capacity_bps > 0);
        assert!(config.random_loss_rate >= 0.0);
        assert!(config.random_loss_rate < 1.0);
        assert!(config.loss_bursts_per_second >= 0.0);
        assert!(config.max_loss_burst_packets >= 1);
        assert!(config.max_jitter >= TimeDelta::ZERO);
        assert!(config.propagation_delay >= TimeDelta::ZERO);
        if let Some(path_mtu_bytes) = config.path_mtu_bytes {
            assert!(config.ip_header_bytes <= config.per_packet_overhead_bytes);
            assert!(path_mtu_bytes >= config.ip_header_bytes + 8);
        }

        let seed = config.seed % 2_147_483_647u32;
        let rng_state = if seed == 0 { 1 } else { seed };
        let now = clock.now_ticks();
        let mut link = Self {
            config,
            clock,
            task_queue,
            shared: Rc::new(RefCell::new(Shared {
                stats: Stats::default(),
                deliver_cb,
            })),
            rng_state,
            busy_until: now,
            last_arrival_time: now,
            next_loss_burst_time: TimeTicks::default(),
            remaining_burst_losses: 0,
            burst_end_time: TimeTicks::default(),
        };
        link.schedule_next_loss_burst(now);
        link
    }

    /// `Send(packet)`: enqueues `packet` for transmission over the link.
    pub fn send(&mut self, packet: &[u8]) {
        let now = self.clock.now_ticks();
        let wire_size = packet.len() + self.config.per_packet_overhead_bytes;
        {
            let mut shared = self.shared.borrow_mut();
            shared.stats.packets_sent += 1;
            shared.stats.bytes_sent += packet.len() as i64;
        }

        let oversized = self
            .config
            .path_mtu_bytes
            .is_some_and(|path_mtu_bytes| wire_size > path_mtu_bytes);
        let result = if !oversized {
            self.transmit_wire_unit(now, wire_size)
        } else {
            match self.config.mtu_handling {
                MtuHandling::DropOversized => {
                    self.shared.borrow_mut().stats.packets_dropped_by_mtu += 1;
                    return;
                }
                MtuHandling::Fragment => self.transmit_fragmented(now, wire_size),
            }
        };

        // Queue tail-drops take precedence over random losses if a fragmented
        // packet experiences both across different fragments.
        if result.dropped_by_queue {
            self.shared.borrow_mut().stats.packets_dropped_by_queue += 1;
            return;
        }
        if result.lost_randomly {
            self.shared.borrow_mut().stats.packets_lost_randomly += 1;
            return;
        }

        let shared = Rc::downgrade(&self.shared);
        let packet = packet.to_vec();
        self.task_queue
            .post_delayed(result.arrival_time - now, move || {
                deliver(&shared, packet);
            });
    }

    /// `SetCapacityBps`: updates the bottleneck capacity.
    ///
    /// # Panics
    ///
    /// Panics if `capacity_bps` is not positive.
    pub fn set_capacity_bps(&mut self, capacity_bps: i64) {
        assert!(capacity_bps > 0);
        self.config.capacity_bps = capacity_bps;
    }

    /// `SetRandomLossRate`: updates the probability of random loss.
    ///
    /// # Panics
    ///
    /// Panics if `random_loss_rate` is not in `[0, 1)`.
    pub fn set_random_loss_rate(&mut self, random_loss_rate: f64) {
        assert!(random_loss_rate >= 0.0);
        assert!(random_loss_rate < 1.0);
        self.config.random_loss_rate = random_loss_rate;
    }

    /// `GetQueuedBytes()`: the number of bytes queued at the bottleneck.
    pub fn get_queued_bytes(&self) -> usize {
        let remaining = self.busy_until - self.clock.now_ticks();
        if remaining <= TimeDelta::ZERO {
            return 0;
        }
        let bytes = remaining
            .in_micros()
            .saturating_mul(self.config.capacity_bps)
            / (8 * MICROSECONDS_PER_SECOND);
        bytes as usize
    }

    /// The statistics of the link.
    pub fn stats(&self) -> Ref<'_, Stats> {
        Ref::map(self.shared.borrow(), |shared| &shared.stats)
    }

    /// The configuration of the link.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// `TransmitFragmented`: fragments an oversized packet per RFC 791 and
    /// transmits each fragment with `transmit_wire_unit`.
    fn transmit_fragmented(&mut self, now: TimeTicks, wire_size: usize) -> TransmitResult {
        // The constructor checked that the path MTU is set when this is called.
        let path_mtu_bytes = self.config.path_mtu_bytes.unwrap_or(usize::MAX);
        let max_last_frag_payload = path_mtu_bytes - self.config.ip_header_bytes;
        let max_non_final_payload = (max_last_frag_payload / 8) * 8;
        let mut remaining_ip_payload = wire_size - self.config.ip_header_bytes;
        self.shared.borrow_mut().stats.packets_fragmented += 1;

        let mut result = TransmitResult {
            arrival_time: now,
            ..TransmitResult::default()
        };
        while remaining_ip_payload > 0 {
            let frag_payload = if remaining_ip_payload <= max_last_frag_payload {
                remaining_ip_payload
            } else {
                max_non_final_payload
            };
            remaining_ip_payload -= frag_payload;
            self.shared.borrow_mut().stats.fragments_sent += 1;
            let frag_result =
                self.transmit_wire_unit(now, self.config.ip_header_bytes + frag_payload);
            if frag_result.dropped_by_queue {
                result.dropped_by_queue = true;
            } else if frag_result.lost_randomly {
                result.lost_randomly = true;
            } else {
                result.arrival_time = result.arrival_time.max(frag_result.arrival_time);
            }
        }
        result
    }

    /// `TransmitWireUnit`: enqueues and transmits a single wire datagram or IP
    /// fragment through the bottleneck queue, serialization delay, and loss
    /// model.
    fn transmit_wire_unit(&mut self, now: TimeTicks, wire_size: usize) -> TransmitResult {
        // Tail drop if the queue cannot hold the unit.
        self.busy_until = self.busy_until.max(now);
        if self.get_queued_bytes() + wire_size > self.config.queue_limit_bytes {
            return TransmitResult {
                dropped_by_queue: true,
                ..TransmitResult::default()
            };
        }

        let queueing_delay = self.busy_until - now;
        {
            let mut shared = self.shared.borrow_mut();
            shared.stats.max_queueing_delay = shared.stats.max_queueing_delay.max(queueing_delay);
        }

        // Serialize.
        let serialization_micros = (wire_size as i64)
            .saturating_mul(8)
            .saturating_mul(MICROSECONDS_PER_SECOND)
            / self.config.capacity_bps;
        self.busy_until = self.busy_until + TimeDelta::from_micros(serialization_micros);

        // Lost units still occupy the link.
        if self.should_lose_packet(now) {
            return TransmitResult {
                lost_randomly: true,
                ..TransmitResult::default()
            };
        }

        let jitter = TimeDelta::from_micros(
            (self.config.max_jitter.in_micros() as f64 * self.next_uniform()) as i64,
        );
        let arrival_time =
            (self.busy_until + self.config.propagation_delay + jitter).max(self.last_arrival_time);
        self.last_arrival_time = arrival_time;
        TransmitResult {
            arrival_time,
            ..TransmitResult::default()
        }
    }

    /// `NextUniform`: a value in [0, 1), from the Park-Miller generator.
    fn next_uniform(&mut self) -> f64 {
        const MODULUS: u32 = 2_147_483_647;
        const MULTIPLIER: u64 = 48_271;
        self.rng_state = ((u64::from(self.rng_state) * MULTIPLIER) % u64::from(MODULUS)) as u32;
        f64::from(self.rng_state.wrapping_sub(1)) / f64::from(MODULUS - 1)
    }

    /// `ShouldLosePacket`: returns true if the next packet should be lost.
    fn should_lose_packet(&mut self, now: TimeTicks) -> bool {
        if self.config.loss_bursts_per_second > 0.0 {
            // Skip bursts that ended before this packet was sent.
            while self.next_loss_burst_time + self.config.loss_burst_duration <= now {
                self.schedule_next_loss_burst(self.next_loss_burst_time);
            }
            if now >= self.next_loss_burst_time {
                self.remaining_burst_losses = 1
                    + (self.next_uniform() * f64::from(self.config.max_loss_burst_packets)) as i32;
                self.burst_end_time = self.next_loss_burst_time + self.config.loss_burst_duration;
                self.schedule_next_loss_burst(self.next_loss_burst_time);
            }
        }

        let in_burst = self.remaining_burst_losses > 0 && now < self.burst_end_time;
        let lose = if in_burst {
            true
        } else if self.config.random_loss_rate > 0.0 {
            self.next_uniform() < self.config.random_loss_rate
        } else {
            false
        };
        if !lose {
            return false;
        }
        if in_burst {
            self.remaining_burst_losses -= 1;
        }
        true
    }

    /// `ScheduleNextLossBurst`: the next burst starts after an exponentially
    /// distributed time.
    fn schedule_next_loss_burst(&mut self, after: TimeTicks) {
        if self.config.loss_bursts_per_second <= 0.0 {
            return;
        }
        let seconds = -(1.0 - self.next_uniform()).ln() / self.config.loss_bursts_per_second;
        self.next_loss_burst_time = after + TimeDelta::from_secs_f64(seconds);
    }
}

/// `Deliver`: counts the packet and passes it on. Does nothing if the link
/// has been dropped.
fn deliver(shared: &Weak<RefCell<Shared>>, packet: Vec<u8>) {
    let Some(shared) = shared.upgrade() else {
        return;
    };
    {
        let mut shared = shared.borrow_mut();
        shared.stats.packets_delivered += 1;
        shared.stats.bytes_delivered += packet.len() as i64;
    }
    // The callback is taken out of the shared state while it runs, so that it
    // can read the stats.
    let mut deliver_cb = std::mem::replace(&mut shared.borrow_mut().deliver_cb, Box::new(|_| {}));
    deliver_cb(&packet);
    shared.borrow_mut().deliver_cb = deliver_cb;
}
