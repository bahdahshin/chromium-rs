// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/throttling/throttling_network_interceptor.h` and `.cc`.
//!
//! `ThrottlingNetworkInterceptor` delays the callbacks of network operations, so
//! that they look like they went over a slow or offline network. The delays are
//! kept in tables of records, and a timer runs the callbacks that are due.
//!
//! Differences from the C++:
//! - The interceptor takes the `TaskQueue` that runs its timer and gives the
//!   time. In C++ it uses the current sequence and `TimeTicks::Now()`.
//! - The base `OneShotTimer` is a delayed task of the queue that is cancelled
//!   when the timer is restarted or stopped.
//! - The callback is an `Rc<dyn Fn(i32, i64)>`. Two callbacks are the same if they
//!   are the same `Rc`, as C++ compares the callbacks.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_base_s2::net_error_list::{ERR_INTERNET_DISCONNECTED, ERR_IO_PENDING};

use crate::network_conditions::NetworkConditions;

/// The size of a packet, in bytes. It is used to calculate the tick lengths.
const PACKET_SIZE: i64 = 1500;

/// `ThrottlingNetworkInterceptor::ThrottleCallback`: called with the result and
/// the number of bytes.
pub type ThrottleCallback = Rc<dyn Fn(i32, i64)>;

/// `ThrottlingNetworkInterceptor::ThrottleRecord`: one operation that waits for
/// the emulated network.
#[derive(Clone)]
struct ThrottleRecord {
    result: i32,
    bytes: i64,
    /// The time when the real operation finished, in microseconds since the
    /// origin of the `TimeTicks`.
    send_end: i64,
    is_upload: bool,
    callback: ThrottleCallback,
}

/// `CalculateTickLength(double throughput)`. A zero tick length means that the
/// direction is not throttled. A throughput that sends a packet in less than the
/// timer resolution still gives a positive tick length.
fn calculate_tick_length(throughput: f64) -> TimeDelta {
    if throughput != 0.0 {
        let secs = TimeDelta::from_secs_f64(PACKET_SIZE as f64 / throughput);
        let one_micro = TimeDelta::from_micros(1);
        if secs < one_micro {
            one_micro
        } else {
            secs
        }
    } else {
        TimeDelta::from_micros(1)
    }
}

/// The state of the throttling, which changes with each operation.
struct State {
    conditions: NetworkConditions,
    /// Throttables suspended for a "latency" period.
    suspended: Vec<ThrottleRecord>,
    /// Throttables waiting for a certain amount of transfer to be accounted.
    download: Vec<ThrottleRecord>,
    upload: Vec<ThrottleRecord>,
    offset: TimeTicks,
    download_tick_length: TimeDelta,
    upload_tick_length: TimeDelta,
    latency_length: TimeDelta,
    download_last_tick: u64,
    upload_last_tick: u64,
    suspend_when_offline: bool,
}

struct Inner {
    /// The interceptor itself, for the timer task, which holds it weakly.
    this: Weak<Inner>,
    queue: TaskQueue,
    state: RefCell<State>,
    /// The task of the one-shot timer, if it runs.
    timer: RefCell<Option<TaskId>>,
}

impl Drop for Inner {
    /// Stops the timer, as the destructor of the C++ timer does.
    fn drop(&mut self) {
        if let Some(id) = self.timer.get_mut().take() {
            self.queue.cancel(id);
        }
    }
}

/// `ThrottlingNetworkInterceptor`: emulates network conditions for transactions.
pub struct ThrottlingNetworkInterceptor {
    inner: Rc<Inner>,
}

/// `base::WeakPtr<ThrottlingNetworkInterceptor>`. It gives the interceptor while
/// it is alive.
#[derive(Clone)]
pub struct WeakThrottlingNetworkInterceptor {
    inner: Weak<Inner>,
}

impl WeakThrottlingNetworkInterceptor {
    /// Returns the interceptor if it is alive.
    pub fn upgrade(&self) -> Option<ThrottlingNetworkInterceptor> {
        self.inner
            .upgrade()
            .map(|inner| ThrottlingNetworkInterceptor { inner })
    }
}

impl ThrottlingNetworkInterceptor {
    /// `ThrottlingNetworkInterceptor()`. It runs its timer on `queue`.
    pub fn new(queue: TaskQueue) -> Self {
        let zero = TimeTicks::from_origin(TimeDelta::ZERO);
        Self {
            inner: Rc::new_cyclic(|this| Inner {
                this: this.clone(),
                queue,
                state: RefCell::new(State {
                    conditions: NetworkConditions::default(),
                    suspended: Vec::new(),
                    download: Vec::new(),
                    upload: Vec::new(),
                    offset: zero,
                    download_tick_length: TimeDelta::ZERO,
                    upload_tick_length: TimeDelta::ZERO,
                    latency_length: TimeDelta::ZERO,
                    download_last_tick: 0,
                    upload_last_tick: 0,
                    suspend_when_offline: false,
                }),
                timer: RefCell::new(None),
            }),
        }
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> WeakThrottlingNetworkInterceptor {
        WeakThrottlingNetworkInterceptor {
            inner: Rc::downgrade(&self.inner),
        }
    }

    /// `UpdateConditions(const NetworkConditions&)`: applies the emulated
    /// configuration.
    pub fn update_conditions(&self, conditions: &NetworkConditions) {
        let inner = &self.inner;
        let now = inner.queue.now_ticks();
        let throttling = inner.state.borrow().conditions.is_throttling();
        if throttling {
            inner.update_throttled(now);
        }
        let offline = conditions.offline();
        let (download, upload, suspended) = {
            let mut state = inner.state.borrow_mut();
            state.conditions = conditions.clone();
            if offline || !conditions.is_throttling() {
                (
                    std::mem::take(&mut state.download),
                    std::mem::take(&mut state.upload),
                    std::mem::take(&mut state.suspended),
                )
            } else {
                // Throttling: the tables are kept, and the tick lengths are set.
                state.offset = now;
                state.download_last_tick = 0;
                state.download_tick_length =
                    calculate_tick_length(conditions.download_throughput());
                state.upload_last_tick = 0;
                state.upload_tick_length = calculate_tick_length(conditions.upload_throughput());
                state.latency_length = TimeDelta::ZERO;
                let latency = conditions.latency();
                if latency > 0.0 {
                    state.latency_length = TimeDelta::from_micros((latency * 1000.0) as i64);
                }
                (Vec::new(), Vec::new(), Vec::new())
            }
        };
        if offline || !conditions.is_throttling() {
            inner.stop_timer();
            finish_records(download, offline);
            finish_records(upload, offline);
            finish_records(suspended, offline);
            return;
        }
        inner.arm_timer(now);
    }

    /// `StartThrottle(...)`: delays the callback of an operation, if the
    /// emulated network needs it. It returns `ERR_IO_PENDING` when the callback
    /// is delayed, and `result` or `ERR_INTERNET_DISCONNECTED` otherwise. See the
    /// C++ header for the cases.
    pub fn start_throttle(
        &self,
        result: i32,
        bytes: i64,
        send_end: TimeTicks,
        start: bool,
        is_upload: bool,
        callback: ThrottleCallback,
    ) -> i32 {
        let inner = &self.inner;
        if result < 0 {
            return result;
        }
        {
            let state = inner.state.borrow();
            if state.conditions.offline() {
                if !state.suspend_when_offline {
                    return if is_upload {
                        result
                    } else {
                        ERR_INTERNET_DISCONNECTED
                    };
                }
            } else if state.conditions.latency() == 0.0
                && ((is_upload && state.conditions.upload_throughput() == 0.0)
                    || (!is_upload && state.conditions.download_throughput() == 0.0))
            {
                return result;
            }
        }
        let mut record = ThrottleRecord {
            result,
            bytes,
            send_end: 0,
            is_upload,
            callback,
        };
        // The C++ code notes that the upload throughput is not used here yet.
        let now = inner.queue.now_ticks();
        inner.update_throttled(now);
        let suspend = {
            let mut state = inner.state.borrow_mut();
            let suspend = start && state.latency_length != TimeDelta::ZERO;
            if suspend {
                record.send_end = (send_end - TimeTicks::from_origin(TimeDelta::ZERO)).in_micros();
                state.suspended.push(record);
            } else if is_upload {
                state.upload.push(record);
            } else {
                state.download.push(record);
            }
            suspend
        };
        if suspend {
            inner.update_suspended(now);
        }
        inner.arm_timer(now);
        ERR_IO_PENDING
    }

    /// `StopThrottle(const ThrottleCallback&)`: removes the records with this
    /// callback. Their callbacks are not run.
    pub fn stop_throttle(&self, callback: &ThrottleCallback) {
        let mut state = self.inner.state.borrow_mut();
        remove_record(&mut state.download, callback);
        remove_record(&mut state.upload, callback);
        remove_record(&mut state.suspended, callback);
    }

    /// `IsOffline()`: true if the network is emulated as offline.
    pub fn is_offline(&self) -> bool {
        self.inner.state.borrow().conditions.offline()
    }

    /// `SetSuspendWhenOffline(bool)`.
    pub fn set_suspend_when_offline(&self, suspend: bool) {
        self.inner.state.borrow_mut().suspend_when_offline = suspend;
    }

    /// `GetReadBufLen(int)`: the length of the read buffer for a transaction. It
    /// is one packet when download throttling is on, so that the download is
    /// not made faster than it should be.
    pub fn get_read_buf_len(&self, buf_len: i32) -> i32 {
        let state = self.inner.state.borrow();
        if state.conditions.download_throughput() == 0.0 {
            return buf_len;
        }
        buf_len.min(PACKET_SIZE as i32)
    }

    /// `conditions()`.
    pub fn conditions(&self) -> NetworkConditions {
        self.inner.state.borrow().conditions.clone()
    }
}

/// `FinishRecords(ThrottleRecords*, bool offline)`: runs the callbacks of the
/// records, and empties the table. A download fails when offline; an upload
/// keeps its result. The records are passed by value, so no borrow is held
/// while the callbacks run.
fn finish_records(records: Vec<ThrottleRecord>, offline: bool) {
    for record in records {
        let failed = offline && !record.is_upload;
        let result = if failed {
            ERR_INTERNET_DISCONNECTED
        } else {
            record.result
        };
        (record.callback)(result, record.bytes);
    }
}

impl Inner {
    /// `UpdateThrottledRecords(...)`: accounts the transfer since `last_tick` on
    /// `records`, and returns the new tick.
    fn update_throttled_records(
        now: TimeTicks,
        offset: TimeTicks,
        records: &mut [ThrottleRecord],
        last_tick: u64,
        tick_length: TimeDelta,
    ) -> u64 {
        if tick_length == TimeDelta::ZERO {
            debug_assert!(records.is_empty());
            return last_tick;
        }
        let new_tick = (now - offset).in_micros() / tick_length.in_micros();
        // The C++ subtracts an unsigned tick from a signed one, and both wrap.
        let ticks = (new_tick as u64).wrapping_sub(last_tick) as i64;
        let length = records.len() as i64;
        if length == 0 {
            return new_tick as u64;
        }
        let shift = ticks % length;
        for (i, record) in records.iter_mut().enumerate() {
            let i = i as i64;
            let sent = (ticks / length)
                .wrapping_mul(PACKET_SIZE)
                .wrapping_add(if i < shift { PACKET_SIZE } else { 0 });
            record.bytes = record.bytes.wrapping_sub(sent);
        }
        // A negative shift rotates nothing.
        if shift > 0 {
            records.rotate_left(shift as usize);
        }
        new_tick as u64
    }

    /// `UpdateThrottled(now)`: accounts the transfers up to `now`.
    fn update_throttled(&self, now: TimeTicks) {
        let mut state = self.state.borrow_mut();
        if state.conditions.offline() {
            return;
        }
        let offset = state.offset;
        let download_tick_length = state.download_tick_length;
        let upload_tick_length = state.upload_tick_length;
        let download_last_tick = state.download_last_tick;
        let upload_last_tick = state.upload_last_tick;
        let mut download = std::mem::take(&mut state.download);
        let mut upload = std::mem::take(&mut state.upload);
        state.download_last_tick = Self::update_throttled_records(
            now,
            offset,
            &mut download,
            download_last_tick,
            download_tick_length,
        );
        state.upload_last_tick = Self::update_throttled_records(
            now,
            offset,
            &mut upload,
            upload_last_tick,
            upload_tick_length,
        );
        state.download = download;
        state.upload = upload;
        Self::update_suspended_locked(&mut state, now);
    }

    /// `UpdateSuspended(now)`: moves the suspended records whose latency has
    /// passed to the download or upload table.
    fn update_suspended(&self, now: TimeTicks) {
        let mut state = self.state.borrow_mut();
        if state.conditions.offline() {
            return;
        }
        Self::update_suspended_locked(&mut state, now);
    }

    fn update_suspended_locked(state: &mut State, now: TimeTicks) {
        let activation_baseline =
            (now - state.latency_length - TimeTicks::from_origin(TimeDelta::ZERO)).in_micros();
        let mut suspended = Vec::new();
        for record in std::mem::take(&mut state.suspended) {
            if record.send_end <= activation_baseline {
                if record.is_upload {
                    state.upload.push(record);
                } else {
                    state.download.push(record);
                }
            } else {
                suspended.push(record);
            }
        }
        state.suspended = suspended;
    }

    /// `OnTimer()`: the timer is due. The records that are finished run their
    /// callbacks, then the timer is armed again.
    fn on_timer(&self) {
        let now = self.queue.now_ticks();
        self.update_throttled(now);
        let finished = {
            let mut state = self.state.borrow_mut();
            let mut finished = Vec::new();
            collect_finished(&mut state.download, &mut finished);
            collect_finished(&mut state.upload, &mut finished);
            finished
        };
        for record in finished {
            (record.callback)(record.result, record.bytes);
        }
        self.arm_timer(now);
    }

    /// `CalculateDesiredTime(...)`: when the records of one direction need their
    /// next accounting.
    fn calculate_desired_time(
        offset: TimeTicks,
        records: &[ThrottleRecord],
        last_tick: u64,
        tick_length: TimeDelta,
    ) -> TimeTicks {
        let mut min_ticks_left: i64 = 0x10000;
        let count = records.len() as u64;
        for (i, record) in records.iter().enumerate() {
            let packets_left = record.bytes.wrapping_add(PACKET_SIZE - 1) / PACKET_SIZE;
            // The C++ arithmetic is unsigned, and wraps.
            let ticks_left = ((i as u64) + 1)
                .wrapping_add(count.wrapping_mul(packets_left.wrapping_sub(1) as u64))
                as i64;
            if i == 0 || ticks_left < min_ticks_left {
                min_ticks_left = ticks_left;
            }
        }
        let ticks = last_tick.wrapping_add(min_ticks_left as u64) as i64;
        offset + tick_length.mul(ticks)
    }

    /// `ArmTimer(now)`: sets the timer to the earliest time that a record needs.
    /// If nothing is throttled, the timer is left as it is.
    fn arm_timer(&self, now: TimeTicks) {
        let desired_time = {
            let state = self.state.borrow();
            if state.download.is_empty() && state.upload.is_empty() && state.suspended.is_empty() {
                return;
            }
            let mut desired_time = Self::calculate_desired_time(
                state.offset,
                &state.download,
                state.download_last_tick,
                state.download_tick_length,
            );
            let upload_time = Self::calculate_desired_time(
                state.offset,
                &state.upload,
                state.upload_last_tick,
                state.upload_tick_length,
            );
            if upload_time < desired_time {
                desired_time = upload_time;
            }
            if !state.suspended.is_empty() {
                let min_baseline = state
                    .suspended
                    .iter()
                    .map(|record| record.send_end)
                    .min()
                    .unwrap_or(i64::MAX);
                let activation_time = TimeTicks::from_origin(TimeDelta::ZERO)
                    + TimeDelta::from_micros(min_baseline)
                    + state.latency_length;
                if activation_time < desired_time {
                    desired_time = activation_time;
                }
            }
            desired_time
        };
        self.start_timer(desired_time - now);
    }

    /// `timer_.Start(FROM_HERE, delay, OnTimer)`: restarts the timer. A timer that
    /// is already running is stopped first.
    fn start_timer(&self, delay: TimeDelta) {
        self.stop_timer();
        let weak = self.this.clone();
        let id = self.queue.post_delayed(delay, move || {
            if let Some(inner) = weak.upgrade() {
                inner.on_timer();
            }
        });
        *self.timer.borrow_mut() = Some(id);
    }

    /// `timer_.Stop()`.
    fn stop_timer(&self) {
        let id = self.timer.borrow_mut().take();
        if let Some(id) = id {
            self.queue.cancel(id);
        }
    }
}

/// `RemoveRecord(ThrottleRecords*, const ThrottleCallback&)`: removes the
/// records with this callback.
fn remove_record(records: &mut Vec<ThrottleRecord>, callback: &ThrottleCallback) {
    records.retain(|record| !Rc::ptr_eq(&record.callback, callback));
}

/// `collect_finished`: moves the records whose bytes are used up (negative) to
/// `finished`. The others stay in `records`, in order.
fn collect_finished(records: &mut Vec<ThrottleRecord>, finished: &mut Vec<ThrottleRecord>) {
    let mut active = Vec::new();
    for record in std::mem::take(records) {
        if record.bytes < 0 {
            finished.push(record);
        } else {
            active.push(record);
        }
    }
    *records = active;
}
