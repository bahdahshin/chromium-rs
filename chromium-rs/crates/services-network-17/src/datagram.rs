// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The Datagram scheduler of `WebTransport`: queue limits, the choice of which
//! writable sends next, and the expiry of queued Datagrams.
//!
//! The scheduler owns no Mojo pipe and no QUIC session. The caller passes the
//! session in when a pump runs, and runs the completion callbacks that the
//! scheduler returns. Callbacks are returned instead of run, so no method ever
//! calls back into the scheduler.

use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::services::network::public::mojom::web_transport::WebTransportStreamPriority;

/// Most writables one session may hold at a time. `CreateDatagramWritable()`
/// rejects the next one.
pub const MAX_DATAGRAM_WRITABLES: usize = 1024;
/// Most Datagrams queued across all writables of one session.
pub const MAX_PENDING_DATAGRAMS: usize = 4096;
/// Most payload bytes queued across all writables of one session.
pub const MAX_PENDING_DATAGRAM_BYTES: usize = 16 * 1024 * 1024;
/// Datagrams handed to the session in one pump run. The rest wait for the next
/// run, so that one busy writable cannot hold the task queue.
const MAX_DATAGRAMS_PER_PUMP: usize = 64;
/// The floor of the default expiration duration.
const MIN_DEFAULT_EXPIRATION_DURATION: TimeDelta = TimeDelta::from_millis(4);
/// The largest expiration duration a renderer may set. The upper bound keeps
/// the sum of a queue time and this duration representable.
const MAX_OUTGOING_EXPIRATION_DURATION: TimeDelta = TimeDelta::from_micros(i64::MAX / 2);

/// Identifies one writable inside a scheduler. Identifiers are never reused.
pub type WritableId = u64;

/// Priority of a writable. Its fields match `webtransport::StreamPriority`.
/// A missing send group is passed in as `0`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamPriority {
    pub send_group_id: u64,
    pub send_order: i64,
}

/// What the session reports for one `SendOrQueueDatagram()` call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatagramStatus {
    /// The Datagram was sent.
    Success,
    /// The session cannot take more Datagrams now. The result comes later
    /// through `on_datagram_processed()`.
    Blocked,
    /// The Datagram was not sent, and the session has no more to say about it.
    Failed,
}

/// The part of the QUIC session that the scheduler needs.
pub trait DatagramSession {
    /// Sends the Datagram, or queues it in the session.
    fn send_or_queue_datagram(&mut self, data: &[u8]) -> DatagramStatus;
}

/// A callback that the scheduler has finished with. The caller runs it.
#[derive(Debug, PartialEq, Eq)]
pub struct Completion<C> {
    pub callback: C,
    /// The value the callback is run with.
    pub sent: bool,
}

/// What a scheduler call asks its owner to do.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome<C> {
    /// Callbacks to run, in order.
    pub completions: Vec<Completion<C>>,
    /// True when the owner should post a task that calls
    /// `maybe_send_datagrams()`.
    pub post_pump: bool,
}

impl<C> Outcome<C> {
    fn empty(post_pump: bool) -> Self {
        Self {
            completions: Vec::new(),
            post_pump,
        }
    }
}

/// `create_writable()` refused the writable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateWritableError {
    /// The session is closing or torn down. No writable is created.
    Closed,
    /// The session already holds `MAX_DATAGRAM_WRITABLES` writables. The
    /// caller closes the new pipe with a reason, and the session keeps going.
    LimitReached,
}

struct PendingDatagram<C> {
    data: Vec<u8>,
    queued_at: TimeTicks,
    callback: C,
}

struct Writable<C> {
    id: WritableId,
    priority: StreamPriority,
    pending: VecDeque<PendingDatagram<C>>,
    // Nonempty writables in the same send group share this order. Lower values
    // are selected first to give round-robin fairness across groups.
    group_schedule_order: u64,
    // Breaks ties between equal-priority writables in a group. Lower values are
    // selected first, and refreshed after each Datagram is processed.
    writable_schedule_order: u64,
}

/// The Datagram scheduler of one session. `C` is the type of the completion
/// callback that each queued Datagram carries.
pub struct DatagramScheduler<C> {
    // In creation order. The order breaks ties in the scheduling, so it must
    // stay stable. Removal keeps the order of the remaining entries.
    writables: Vec<Writable<C>>,
    next_writable_id: WritableId,
    legacy_writable: Option<WritableId>,
    // The writable whose Datagram the session has accepted but not finished.
    in_flight_writable: Option<WritableId>,
    // Callbacks of Datagrams handed to the session, in the order the session
    // reports them.
    in_flight_callbacks: VecDeque<C>,
    // Zero means "use the default" (see `expiration_duration()`).
    outgoing_expiration_duration: TimeDelta,
    expired_pending_datagram_count: u64,
    next_schedule_order: u64,
    pending_count: usize,
    pending_bytes: usize,
    blocked: bool,
    pump_scheduled: bool,
    closing: bool,
    torn_down: bool,
}

impl<C> Default for DatagramScheduler<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> DatagramScheduler<C> {
    pub fn new() -> Self {
        Self {
            writables: Vec::new(),
            next_writable_id: 1,
            legacy_writable: None,
            in_flight_writable: None,
            in_flight_callbacks: VecDeque::new(),
            outgoing_expiration_duration: TimeDelta::ZERO,
            expired_pending_datagram_count: 0,
            next_schedule_order: 0,
            pending_count: 0,
            pending_bytes: 0,
            blocked: false,
            pump_scheduled: false,
            closing: false,
            torn_down: false,
        }
    }

    /// Marks the session as closing. Later calls refuse new work, as the
    /// session does after `Close()`.
    pub fn set_closing(&mut self) {
        self.closing = true;
    }

    /// Marks the session as torn down.
    pub fn set_torn_down(&mut self) {
        self.torn_down = true;
    }

    /// Number of writables that are registered, including the legacy one.
    pub fn writable_count(&self) -> usize {
        self.writables.len()
    }

    /// Number of Datagrams queued in all writables. Datagrams already handed
    /// to the session are not counted.
    pub fn pending_count(&self) -> usize {
        self.pending_count
    }

    /// Payload bytes queued in all writables.
    pub fn pending_bytes(&self) -> usize {
        self.pending_bytes
    }

    /// Number of Datagrams that expired while queued.
    pub fn expired_pending_datagram_count(&self) -> u64 {
        self.expired_pending_datagram_count
    }

    /// Creates a writable. `CreateDatagramWritable()` in the C++ also closes
    /// the renderer's pipe on `LimitReached`, and the caller does that part.
    pub fn create_writable(
        &mut self,
        priority: StreamPriority,
    ) -> Result<WritableId, CreateWritableError> {
        if self.torn_down || self.closing {
            return Err(CreateWritableError::Closed);
        }
        if self.writables.len() >= MAX_DATAGRAM_WRITABLES {
            return Err(CreateWritableError::LimitReached);
        }
        Ok(self.add_writable(priority))
    }

    fn add_writable(&mut self, priority: StreamPriority) -> WritableId {
        let id = self.next_writable_id;
        self.next_writable_id += 1;
        self.writables.push(Writable {
            id,
            priority,
            pending: VecDeque::new(),
            group_schedule_order: 0,
            writable_schedule_order: 0,
        });
        id
    }

    /// The expiration duration in effect. `min_rtt` is the session's minimum
    /// RTT, or `None` when there is no session.
    pub fn expiration_duration(&self, min_rtt: Option<TimeDelta>) -> TimeDelta {
        if self.outgoing_expiration_duration != TimeDelta::ZERO {
            return self.outgoing_expiration_duration;
        }
        match min_rtt {
            None => MIN_DEFAULT_EXPIRATION_DURATION,
            Some(min_rtt) => {
                // Match QuicDatagramQueue's default of 1.25 minimum RTTs with a
                // four millisecond floor. The multiplication saturates, as
                // base::TimeDelta's does.
                let scaled = TimeDelta::from_micros(min_rtt.in_micros().saturating_mul(5) / 4);
                scaled.max(MIN_DEFAULT_EXPIRATION_DURATION)
            }
        }
    }

    /// Sets the expiration duration that the renderer asked for. The value is
    /// clamped to `[0, MAX_OUTGOING_EXPIRATION_DURATION]`. Returns the clamped
    /// value, which the caller passes to the session, or `None` when the
    /// session is closing and the request is ignored.
    pub fn set_outgoing_expiration_duration(&mut self, duration: TimeDelta) -> Option<TimeDelta> {
        if self.torn_down || self.closing {
            return None;
        }
        let clamped = duration
            .max(TimeDelta::ZERO)
            .min(MAX_OUTGOING_EXPIRATION_DURATION);
        self.outgoing_expiration_duration = clamped;
        Some(clamped)
    }

    /// Queues a Datagram on the legacy writable, which `SendDatagram()` uses.
    /// The writable is created on first use, with the default priority. It is
    /// not subject to the writable limit.
    ///
    /// Returns `Err(callback)` when the Datagram is refused. The caller then
    /// runs the callback with `false`.
    pub fn queue_legacy_datagram(
        &mut self,
        data: &[u8],
        callback: C,
        now: TimeTicks,
    ) -> Result<Outcome<C>, C> {
        if self.torn_down || self.closing {
            return Err(callback);
        }
        let writable = match self.legacy_writable {
            Some(id) => id,
            None => {
                // The legacy writable takes the same default priority as a
                // createWritable() writable with a null send group and a zero
                // send order.
                let id = self.add_writable(StreamPriority::default());
                self.legacy_writable = Some(id);
                id
            }
        };
        self.queue_datagram(writable, data, callback, now)
    }

    /// Queues a Datagram on a writable. Returns `Err(callback)` when the
    /// session is closing or a queue limit would be exceeded. The caller then
    /// runs the callback with `false`.
    pub fn queue_datagram(
        &mut self,
        writable: WritableId,
        data: &[u8],
        callback: C,
        now: TimeTicks,
    ) -> Result<Outcome<C>, C> {
        // Datagrams which cannot be handed to the session any more are
        // discarded, which is a valid outcome for a Datagram write.
        if self.torn_down || self.closing {
            return Err(callback);
        }
        if self.pending_count >= MAX_PENDING_DATAGRAMS
            || self.pending_bytes >= MAX_PENDING_DATAGRAM_BYTES
            || data.len() > MAX_PENDING_DATAGRAM_BYTES - self.pending_bytes
        {
            return Err(callback);
        }
        let Some(index) = self.index_of(writable) else {
            return Err(callback);
        };
        let Some(entry) = self.writables.get_mut(index) else {
            return Err(callback);
        };
        let was_empty = entry.pending.is_empty();
        entry.pending.push_back(PendingDatagram {
            data: data.to_vec(),
            queued_at: now,
            callback,
        });
        self.pending_count += 1;
        // Safe because the limit check above bounds the sum.
        self.pending_bytes += data.len();
        if was_empty {
            self.schedule_writable(writable);
        }
        let post_pump = self.schedule_pump();
        Ok(Outcome::empty(post_pump))
    }

    /// Changes the priority of a writable. A writable that moves to another
    /// send group gets a new place in the schedule, if it has Datagrams queued.
    pub fn set_priority(&mut self, writable: WritableId, priority: StreamPriority) -> Outcome<C> {
        if self.torn_down || self.closing {
            return Outcome::empty(false);
        }
        if let Some(index) = self.index_of(writable) {
            let Some(entry) = self.writables.get_mut(index) else {
                return Outcome::empty(false);
            };
            if priority != entry.priority {
                let send_group_changed = priority.send_group_id != entry.priority.send_group_id;
                let has_pending = !entry.pending.is_empty();
                entry.priority = priority;
                if send_group_changed && has_pending {
                    self.schedule_writable(writable);
                }
            }
        }
        let post_pump = self.schedule_pump();
        Outcome::empty(post_pump)
    }

    /// Removes a writable whose renderer pipe went away. Its queued Datagrams
    /// are dropped without running their callbacks. A Datagram the session
    /// already holds keeps its callback, so the session's completion order
    /// still lines up.
    pub fn writable_disconnected(&mut self, writable: WritableId) -> Outcome<C> {
        if let Some(index) = self.index_of(writable) {
            let removed = self.writables.remove(index);
            for datagram in &removed.pending {
                self.account_for_removed_pending_datagram(datagram.data.len());
            }
            if self.in_flight_writable == Some(writable) {
                self.in_flight_writable = None;
            }
        }
        let post_pump = self.schedule_pump();
        Outcome::empty(post_pump)
    }

    /// Removes every writable and drops every queued Datagram and every
    /// in-flight callback. The callbacks are dropped without running, which is
    /// what the C++ does when the pipes that would carry the responses are
    /// closed first.
    pub fn clear(&mut self) {
        self.writables.clear();
        self.pending_count = 0;
        self.pending_bytes = 0;
        self.legacy_writable = None;
        self.in_flight_writable = None;
        self.in_flight_callbacks.clear();
    }

    /// The time at which the expiration timer should fire, or `None` when
    /// nothing is queued and the timer should stop. The caller restarts or
    /// stops its timer after each call that changes the queues.
    pub fn expiration_timer_delay(
        &self,
        now: TimeTicks,
        min_rtt: Option<TimeDelta>,
    ) -> Option<TimeDelta> {
        let duration = self.expiration_duration(min_rtt);
        let mut earliest: Option<TimeTicks> = None;
        for entry in &self.writables {
            // Keep the callbacks of a writable in order while one of its
            // Datagrams is held by the session. complete_next() resets the
            // timer once the in-flight writable is cleared.
            if self.in_flight_writable == Some(entry.id) {
                continue;
            }
            let Some(front) = entry.pending.front() else {
                continue;
            };
            let expiration = front.queued_at + duration;
            earliest = Some(match earliest {
                Some(current) if current <= expiration => current,
                _ => expiration,
            });
        }
        let earliest = earliest?;
        Some((earliest - now).max(TimeDelta::ZERO))
    }

    /// Removes the Datagrams that have been queued for longer than the
    /// expiration duration. Their callbacks are returned with `false`.
    pub fn expire(&mut self, now: TimeTicks, min_rtt: Option<TimeDelta>) -> Outcome<C> {
        if self.torn_down || self.closing {
            return Outcome::empty(false);
        }
        let duration = self.expiration_duration(min_rtt);
        let cutoff = now - duration;
        let mut completions = Vec::new();
        let mut removed_count = 0usize;
        let mut removed_bytes = 0usize;
        for entry in self.writables.iter_mut() {
            if self.in_flight_writable == Some(entry.id) {
                continue;
            }
            while entry
                .pending
                .front()
                .is_some_and(|front| front.queued_at <= cutoff)
            {
                let Some(datagram) = entry.pending.pop_front() else {
                    break;
                };
                removed_count += 1;
                removed_bytes += datagram.data.len();
                completions.push(Completion {
                    callback: datagram.callback,
                    sent: false,
                });
                self.expired_pending_datagram_count =
                    self.expired_pending_datagram_count.saturating_add(1);
            }
        }
        self.pending_count = self.pending_count.saturating_sub(removed_count);
        self.pending_bytes = self.pending_bytes.saturating_sub(removed_bytes);
        let post_pump = self.schedule_pump();
        Outcome {
            completions,
            post_pump,
        }
    }

    /// Runs one pump: hands up to `MAX_DATAGRAMS_PER_PUMP` Datagrams to the
    /// session in scheduling order. `session` is `None` when there is no
    /// session, in which case nothing is sent.
    pub fn maybe_send_datagrams<S: DatagramSession>(
        &mut self,
        session: Option<&mut S>,
    ) -> Outcome<C> {
        // The pump has run, so a new one may be posted from now on.
        self.pump_scheduled = false;
        if self.torn_down || self.closing || self.blocked {
            return Outcome::empty(false);
        }
        let Some(session) = session else {
            return Outcome::empty(false);
        };

        let mut completions = Vec::new();
        let mut datagrams_processed = 0usize;
        while self.pending_count > 0 && datagrams_processed < MAX_DATAGRAMS_PER_PUMP {
            let Some(writable_id) = self.select_next_writable() else {
                break;
            };
            let Some(index) = self.index_of(writable_id) else {
                break;
            };
            let Some(entry) = self.writables.get_mut(index) else {
                break;
            };
            let Some(datagram) = entry.pending.pop_front() else {
                break;
            };
            let send_group_id = entry.priority.send_group_id;
            let has_more = !entry.pending.is_empty();
            datagrams_processed += 1;
            self.account_for_removed_pending_datagram(datagram.data.len());
            if has_more {
                self.next_schedule_order += 1;
                let order = self.next_schedule_order;
                if let Some(entry) = self.writables.get_mut(index) {
                    entry.writable_schedule_order = order;
                }
            }
            self.reschedule_datagram_group(send_group_id);

            self.in_flight_callbacks.push_back(datagram.callback);
            self.in_flight_writable = Some(writable_id);
            let status = session.send_or_queue_datagram(&datagram.data);
            if self.torn_down || self.closing {
                return Outcome::empty(false);
            }
            if status == DatagramStatus::Blocked {
                // The callback stays queued until on_datagram_processed().
                self.blocked = true;
                break;
            }
            if let Some(completion) = self.complete_next(status == DatagramStatus::Success) {
                completions.push(completion);
            }
        }

        let post_pump = self.pending_count > 0 && self.schedule_pump();
        Outcome {
            completions,
            post_pump,
        }
    }

    /// The session reports the result of a Datagram it had accepted earlier.
    /// The result completes the oldest in-flight callback. Pumping resumes.
    pub fn on_datagram_processed(&mut self, success: bool) -> Outcome<C> {
        if self.torn_down {
            return Outcome::empty(false);
        }
        if self.in_flight_callbacks.is_empty() {
            self.blocked = false;
            let post_pump = self.schedule_pump();
            return Outcome::empty(post_pump);
        }
        let mut completions = Vec::new();
        if let Some(completion) = self.complete_next(success) {
            completions.push(completion);
        }
        self.blocked = false;
        let post_pump = self.schedule_pump();
        Outcome {
            completions,
            post_pump,
        }
    }

    /// Test hook. Moves the first Datagram of the writable at `index` (in
    /// creation order) to the in-flight state, as if the session had accepted
    /// it. Returns false when there is no such writable or no queued Datagram.
    /// The C++ CHECKs both cases instead.
    pub fn move_pending_datagram_to_in_flight_for_testing(&mut self, index: usize) -> bool {
        let Some((id, datagram)) = self.writables.get_mut(index).and_then(|entry| {
            entry
                .pending
                .pop_front()
                .map(|datagram| (entry.id, datagram))
        }) else {
            return false;
        };
        self.account_for_removed_pending_datagram(datagram.data.len());
        self.in_flight_callbacks.push_back(datagram.callback);
        self.in_flight_writable = Some(id);
        true
    }

    /// Test hook. Gives the first queued Datagram of the writable at `index` a
    /// queue time of zero, and then expires as `expire()` does. Returns `None`
    /// when there is no such writable or no queued Datagram. The C++ CHECKs
    /// both cases instead.
    pub fn expire_next_datagram_for_testing(
        &mut self,
        index: usize,
        now: TimeTicks,
        min_rtt: Option<TimeDelta>,
    ) -> Option<Outcome<C>> {
        let front = self.writables.get_mut(index)?.pending.front_mut()?;
        front.queued_at = TimeTicks::from_origin(TimeDelta::ZERO);
        Some(self.expire(now, min_rtt))
    }

    fn index_of(&self, writable: WritableId) -> Option<usize> {
        self.writables.iter().position(|entry| entry.id == writable)
    }

    fn account_for_removed_pending_datagram(&mut self, size: usize) {
        self.pending_count = self.pending_count.saturating_sub(1);
        self.pending_bytes = self.pending_bytes.saturating_sub(size);
    }

    fn complete_next(&mut self, sent: bool) -> Option<Completion<C>> {
        self.in_flight_writable = None;
        self.in_flight_callbacks
            .pop_front()
            .map(|callback| Completion { callback, sent })
    }

    /// Gives a writable a place in the schedule after it gets its first
    /// Datagram, or after it moves to another send group.
    fn schedule_writable(&mut self, writable: WritableId) {
        let Some(index) = self.index_of(writable) else {
            return;
        };
        let Some(entry) = self.writables.get(index) else {
            return;
        };
        let send_group_id = entry.priority.send_group_id;

        // A writable joins the schedule order of a nonempty writable in the
        // same group, so that the group is served in turn.
        let mut group_schedule_order = 0u64;
        for other in &self.writables {
            if other.id != writable
                && !other.pending.is_empty()
                && other.priority.send_group_id == send_group_id
            {
                group_schedule_order = other.group_schedule_order;
                break;
            }
        }
        if group_schedule_order == 0 {
            self.next_schedule_order += 1;
            group_schedule_order = self.next_schedule_order;
        }
        self.next_schedule_order += 1;
        let writable_schedule_order = self.next_schedule_order;
        if let Some(entry) = self.writables.get_mut(index) {
            entry.group_schedule_order = group_schedule_order;
            entry.writable_schedule_order = writable_schedule_order;
        }
    }

    /// Picks the writable whose Datagram goes next. Only writables with
    /// queued Datagrams are candidates.
    fn select_next_writable(&self) -> Option<WritableId> {
        let mut selected: Option<&Writable<C>> = None;
        for candidate in &self.writables {
            if candidate.pending.is_empty() {
                continue;
            }
            selected = Some(match selected {
                None => candidate,
                Some(current) => {
                    if is_scheduled_before(candidate, current) {
                        candidate
                    } else {
                        current
                    }
                }
            });
        }
        selected.map(|writable| writable.id)
    }

    /// Moves every nonempty writable of a send group to a new place in the
    /// schedule. This is the round-robin step between groups.
    fn reschedule_datagram_group(&mut self, send_group_id: u64) {
        self.next_schedule_order += 1;
        let order = self.next_schedule_order;
        for entry in self.writables.iter_mut() {
            if !entry.pending.is_empty() && entry.priority.send_group_id == send_group_id {
                entry.group_schedule_order = order;
            }
        }
    }

    /// Schedules a pump. Returns true when the caller should post the task
    /// that runs it. Nothing is posted while a pump is already pending, or
    /// while the session is blocked.
    fn schedule_pump(&mut self) -> bool {
        if self.pump_scheduled || self.blocked {
            return false;
        }
        self.pump_scheduled = true;
        true
    }
}

/// Converts the priority that the renderer sent. A missing send group becomes
/// `0`, as in the C++ `ToStreamPriority()`.
pub fn to_stream_priority(priority: &WebTransportStreamPriority) -> StreamPriority {
    StreamPriority {
        send_group_id: u64::from(priority.send_group_id.unwrap_or(0)),
        send_order: priority.send_order,
    }
}

/// True when `candidate` goes before `current` in the schedule. A lower group
/// order wins. Within a group, a higher send order wins, and then the earlier
/// writable order wins.
fn is_scheduled_before<C>(candidate: &Writable<C>, current: &Writable<C>) -> bool {
    if candidate.group_schedule_order != current.group_schedule_order {
        return candidate.group_schedule_order < current.group_schedule_order;
    }
    if candidate.priority.send_order != current.priority.send_order {
        return candidate.priority.send_order > current.priority.send_order;
    }
    candidate.writable_schedule_order < current.writable_schedule_order
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Accepts every Datagram at once and records what it was given.
    #[derive(Default)]
    struct FakeSession {
        sent: Vec<Vec<u8>>,
    }

    impl DatagramSession for FakeSession {
        fn send_or_queue_datagram(&mut self, data: &[u8]) -> DatagramStatus {
            self.sent.push(data.to_vec());
            DatagramStatus::Success
        }
    }

    fn priority(send_group_id: u64, send_order: i64) -> StreamPriority {
        StreamPriority {
            send_group_id,
            send_order,
        }
    }

    fn now() -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_days(1))
    }

    /// Runs one pump with a fake session and returns the completions as
    /// (label, sent) pairs. The labels are the callbacks.
    fn pump<C>(scheduler: &mut DatagramScheduler<C>, session: &mut FakeSession) -> Vec<(C, bool)> {
        scheduler
            .maybe_send_datagrams(Some(session))
            .completions
            .into_iter()
            .map(|c| (c.callback, c.sent))
            .collect()
    }

    /// Unblocks the scheduler and returns the pump request, as the caller would
    /// do after a blocked period. Returns true when a pump should be posted.
    fn unblock<C>(scheduler: &mut DatagramScheduler<C>) -> bool {
        scheduler.blocked = false;
        scheduler.schedule_pump()
    }

    #[test]
    fn send_datagrams_in_priority_order() {
        // Two writables in one send group. The higher send order goes first.
        let mut scheduler = DatagramScheduler::new();
        let low = scheduler.create_writable(priority(1, 0)).unwrap();
        let high = scheduler.create_writable(priority(1, 10)).unwrap();
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(low, &[1], "low", now())
            .is_ok_and(|o| !o.post_pump));
        assert!(scheduler
            .queue_datagram(high, &[2], "high", now())
            .is_ok_and(|o| !o.post_pump));

        assert!(unblock(&mut scheduler));
        let mut session = FakeSession::default();
        let completed = pump(&mut scheduler, &mut session);
        assert_eq!(completed, vec![("high", true), ("low", true)]);
    }

    #[test]
    fn send_datagrams_round_robin() {
        // Two writables in each of two send groups. The labels match the
        // creation order, which breaks scheduling ties.
        let mut scheduler = DatagramScheduler::new();
        let writables: Vec<WritableId> = [1u64, 1, 2, 2]
            .into_iter()
            .map(|group| scheduler.create_writable(priority(group, 0)).unwrap())
            .collect();
        scheduler.blocked = true;
        for label in 1..=4usize {
            for value in 0..2u8 {
                assert!(scheduler
                    .queue_datagram(writables[label - 1], &[value], label, now())
                    .is_ok());
            }
        }
        assert!(unblock(&mut scheduler));
        let mut session = FakeSession::default();
        let completed = pump(&mut scheduler, &mut session);
        let order: Vec<usize> = completed.iter().map(|(label, _)| *label).collect();
        assert_eq!(order, vec![1, 3, 2, 4, 1, 3, 2, 4]);
        assert!(completed.iter().all(|(_, sent)| *sent));
    }

    #[test]
    fn reprioritize_queued_datagram_writable() {
        let mut scheduler = DatagramScheduler::new();
        let reprioritized = scheduler.create_writable(priority(1, 0)).unwrap();
        let initially_higher = scheduler.create_writable(priority(1, 10)).unwrap();
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(reprioritized, &[1], "reprioritized", now())
            .is_ok());
        assert!(scheduler
            .queue_datagram(initially_higher, &[2], "initially higher priority", now())
            .is_ok());
        let outcome = scheduler.set_priority(reprioritized, priority(1, 20));
        assert!(!outcome.post_pump);
        assert!(unblock(&mut scheduler));

        let mut session = FakeSession::default();
        let completed = pump(&mut scheduler, &mut session);
        assert_eq!(
            completed,
            vec![("reprioritized", true), ("initially higher priority", true)]
        );
    }

    #[test]
    fn reassign_queued_datagram_writable_to_send_group() {
        let mut scheduler = DatagramScheduler::new();
        let writable = scheduler.create_writable(priority(1, 0)).unwrap();
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(writable, &[1], "send", now())
            .is_ok());
        scheduler.set_priority(writable, priority(2, 0));

        assert_eq!(scheduler.pending_count(), 1);
        assert!(unblock(&mut scheduler));
        let mut session = FakeSession::default();
        assert_eq!(pump(&mut scheduler, &mut session), vec![("send", true)]);
        assert_eq!(scheduler.pending_count(), 0);
    }

    #[test]
    fn datagram_writable_expiration_updates_stats() {
        let mut scheduler = DatagramScheduler::new();
        // With no session the default is the 4 ms floor, which is well under
        // one second.
        assert!(scheduler.expiration_duration(None) < TimeDelta::from_secs(1));
        let writable = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(writable, &[1], "expired", now())
            .is_ok());
        assert_eq!(scheduler.pending_count(), 1);

        // Make the queued Datagram look as old as possible, then expire it.
        if let Some(entry) = scheduler.writables.first_mut() {
            if let Some(front) = entry.pending.front_mut() {
                front.queued_at = TimeTicks::default();
            }
        }
        let outcome = scheduler.expire(now(), None);
        let completed: Vec<(&str, bool)> = outcome
            .completions
            .into_iter()
            .map(|c| (c.callback, c.sent))
            .collect();
        assert_eq!(completed, vec![("expired", false)]);
        assert_eq!(scheduler.pending_count(), 0);
        assert_eq!(scheduler.expired_pending_datagram_count(), 1);
    }

    #[test]
    fn datagram_writable_queue_limit() {
        let mut scheduler = DatagramScheduler::new();
        let writable = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.blocked = true;
        for _ in 0..MAX_PENDING_DATAGRAMS {
            assert!(scheduler.queue_datagram(writable, &[], 0u8, now()).is_ok());
        }
        // The next Datagram is refused, and its callback comes back to the
        // caller, who runs it with false.
        assert_eq!(
            scheduler.queue_datagram(writable, &[], 9u8, now()).err(),
            Some(9u8)
        );
        assert_eq!(scheduler.pending_count(), MAX_PENDING_DATAGRAMS);

        // Removing the writable discards everything it has queued.
        scheduler.writable_disconnected(writable);
        assert_eq!(scheduler.writable_count(), 0);
        assert_eq!(scheduler.pending_count(), 0);
    }

    #[test]
    fn datagram_writable_byte_limit() {
        let mut scheduler = DatagramScheduler::new();
        let writable = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.blocked = true;
        let maximum = vec![0u8; MAX_PENDING_DATAGRAM_BYTES];
        assert!(scheduler
            .queue_datagram(writable, &maximum, "maximum", now())
            .is_ok());
        assert_eq!(
            scheduler
                .queue_datagram(writable, &[1], "extra", now())
                .err(),
            Some("extra")
        );
        assert_eq!(scheduler.pending_count(), 1);

        scheduler.writable_disconnected(writable);
        assert_eq!(scheduler.pending_count(), 0);
        assert_eq!(scheduler.pending_bytes(), 0);
    }

    #[test]
    fn disconnected_datagram_writable_resumes_blocked_pump() {
        let mut scheduler = DatagramScheduler::new();
        let retained = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.set_outgoing_expiration_duration(TimeDelta::from_minutes(1));
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(retained, &[1], "retained", now())
            .is_ok());
        assert_eq!(scheduler.pending_count(), 1);
        assert!(unblock(&mut scheduler));
        let mut session = FakeSession::default();
        assert_eq!(pump(&mut scheduler, &mut session), vec![("retained", true)]);
        assert_eq!(scheduler.pending_count(), 0);
        // The writable goes away while the scheduler is unblocked, so a pump is
        // posted. Running it finds nothing to send.
        let outcome = scheduler.writable_disconnected(retained);
        assert!(outcome.post_pump);
        assert!(pump(&mut scheduler, &mut session).is_empty());

        // A writable removed while a Datagram is queued discards it and stops
        // being scheduled.
        let discarded = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(discarded, &[2], "discarded", now())
            .is_ok());
        assert_eq!(scheduler.pending_count(), 1);
        scheduler.writable_disconnected(discarded);
        assert_eq!(scheduler.writable_count(), 0);
        assert_eq!(scheduler.pending_count(), 0);

        // The pump is not stuck: the legacy path still completes its callback.
        assert!(unblock(&mut scheduler));
        assert!(scheduler
            .queue_legacy_datagram(&[3], "legacy", now())
            .is_ok());
        assert_eq!(pump(&mut scheduler, &mut session), vec![("legacy", true)]);
    }

    #[test]
    fn disconnected_in_flight_datagram_writable_preserves_callback_order() {
        let mut scheduler = DatagramScheduler::new();
        let first = scheduler.create_writable(priority(0, 0)).unwrap();
        let second = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(first, &[1], "first", now())
            .is_ok());
        assert!(scheduler
            .queue_datagram(second, &[2], "second", now())
            .is_ok());
        assert_eq!(scheduler.pending_count(), 2);

        // Hand both Datagrams to the session, as a pump would when the
        // session is accepting them. Then the session holds them in order.
        for writable in [first, second] {
            let Some(index) = scheduler.index_of(writable) else {
                panic!("missing writable");
            };
            let Some(datagram) = scheduler.writables[index].pending.pop_front() else {
                panic!("missing datagram");
            };
            scheduler.account_for_removed_pending_datagram(datagram.data.len());
            scheduler.in_flight_callbacks.push_back(datagram.callback);
            scheduler.in_flight_writable = Some(writable);
        }
        assert_eq!(scheduler.pending_count(), 0);

        scheduler.writable_disconnected(first);
        assert_eq!(scheduler.writable_count(), 1);

        // The session reports the first callback, which is the first one
        // queued, not the one of the writable that went away.
        let outcome = scheduler.on_datagram_processed(true);
        let completed: Vec<(&str, bool)> = outcome
            .completions
            .into_iter()
            .map(|c| (c.callback, c.sent))
            .collect();
        assert_eq!(completed, vec![("first", true)]);

        // The second callback completes on the next report.
        scheduler.in_flight_writable = Some(second);
        let outcome = scheduler.on_datagram_processed(true);
        let completed: Vec<(&str, bool)> = outcome
            .completions
            .into_iter()
            .map(|c| (c.callback, c.sent))
            .collect();
        assert_eq!(completed, vec![("second", true)]);
    }

    #[test]
    fn blocked_writable_does_not_spin_expiration_timer() {
        let mut scheduler = DatagramScheduler::new();
        let writable = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(writable, &[1], "blocked", now())
            .is_ok());
        scheduler.in_flight_writable = Some(writable);
        if let Some(entry) = scheduler.writables.first_mut() {
            if let Some(front) = entry.pending.front_mut() {
                front.queued_at = TimeTicks::default();
            }
        }

        // A writable held by the session is skipped, so nothing expires and no
        // timer is needed.
        assert!(scheduler.expire(now(), None).completions.is_empty());
        assert_eq!(scheduler.pending_count(), 1);
        assert_eq!(scheduler.expiration_timer_delay(now(), None), None);

        scheduler.in_flight_writable = None;
        let outcome = scheduler.expire(now(), None);
        let completed: Vec<(&str, bool)> = outcome
            .completions
            .into_iter()
            .map(|c| (c.callback, c.sent))
            .collect();
        assert_eq!(completed, vec![("blocked", false)]);
        assert_eq!(scheduler.pending_count(), 0);
    }

    #[test]
    fn datagram_writable_limit_refuses_excess_writables() {
        let mut scheduler: DatagramScheduler<u8> = DatagramScheduler::new();
        for _ in 0..MAX_DATAGRAM_WRITABLES {
            assert!(scheduler.create_writable(priority(0, 0)).is_ok());
        }
        assert_eq!(scheduler.writable_count(), MAX_DATAGRAM_WRITABLES);
        assert_eq!(
            scheduler.create_writable(priority(0, 0)),
            Err(CreateWritableError::LimitReached)
        );
        assert_eq!(scheduler.writable_count(), MAX_DATAGRAM_WRITABLES);
    }

    #[test]
    fn session_close_closes_datagram_writables() {
        let mut scheduler = DatagramScheduler::new();
        let writable = scheduler.create_writable(priority(0, 0)).unwrap();
        scheduler.set_outgoing_expiration_duration(TimeDelta::from_minutes(1));
        scheduler.blocked = true;
        assert!(scheduler
            .queue_datagram(writable, &[1], "queued", now())
            .is_ok());
        assert_eq!(scheduler.pending_count(), 1);

        // Closing the session drops the Datagrams the writables still have
        // queued. New work is refused after that.
        scheduler.set_closing();
        scheduler.clear();
        assert_eq!(scheduler.writable_count(), 0);
        assert_eq!(scheduler.pending_count(), 0);
        assert_eq!(
            scheduler.create_writable(priority(0, 0)),
            Err(CreateWritableError::Closed)
        );
    }

    #[test]
    fn expiration_duration_uses_min_rtt_with_floor() {
        let scheduler: DatagramScheduler<u8> = DatagramScheduler::new();
        // 1.25 minimum RTTs, with a 4 ms floor.
        assert_eq!(
            scheduler.expiration_duration(Some(TimeDelta::from_millis(8))),
            TimeDelta::from_millis(10)
        );
        assert_eq!(
            scheduler.expiration_duration(Some(TimeDelta::from_millis(1))),
            TimeDelta::from_millis(4)
        );
    }

    #[test]
    fn outgoing_expiration_is_clamped() {
        let mut scheduler: DatagramScheduler<u8> = DatagramScheduler::new();
        assert_eq!(
            scheduler.set_outgoing_expiration_duration(TimeDelta::from_secs(-1)),
            Some(TimeDelta::ZERO)
        );
        assert_eq!(
            scheduler.set_outgoing_expiration_duration(TimeDelta::MAX),
            Some(MAX_OUTGOING_EXPIRATION_DURATION)
        );
        scheduler.set_closing();
        assert_eq!(
            scheduler.set_outgoing_expiration_duration(TimeDelta::from_secs(1)),
            None
        );
    }
}

#[cfg(test)]
mod hook_tests {
    use super::*;

    fn now() -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_days(1))
    }

    #[test]
    fn to_stream_priority_defaults_missing_group_to_zero() {
        let converted = to_stream_priority(&WebTransportStreamPriority::default());
        assert_eq!(converted, StreamPriority::default());
        let explicit = to_stream_priority(&WebTransportStreamPriority {
            send_group_id: Some(7),
            send_order: -3,
        });
        assert_eq!(
            explicit,
            StreamPriority {
                send_group_id: 7,
                send_order: -3,
            }
        );
    }

    #[test]
    fn move_to_in_flight_completes_when_processed() {
        let mut scheduler: DatagramScheduler<u32> = DatagramScheduler::new();
        let writable = scheduler
            .create_writable(StreamPriority::default())
            .expect("writable is created");
        assert!(scheduler.queue_datagram(writable, b"abc", 1, now()).is_ok());
        assert_eq!(scheduler.pending_count(), 1);
        assert!(scheduler.move_pending_datagram_to_in_flight_for_testing(0));
        assert_eq!(scheduler.pending_count(), 0);
        assert_eq!(scheduler.pending_bytes(), 0);
        let outcome = scheduler.on_datagram_processed(true);
        assert_eq!(
            outcome.completions,
            vec![Completion {
                callback: 1,
                sent: true,
            }]
        );
    }

    #[test]
    fn move_to_in_flight_refuses_missing_writable_or_datagram() {
        let mut scheduler: DatagramScheduler<u32> = DatagramScheduler::new();
        assert!(!scheduler.move_pending_datagram_to_in_flight_for_testing(0));
        scheduler
            .create_writable(StreamPriority::default())
            .expect("writable is created");
        assert!(!scheduler.move_pending_datagram_to_in_flight_for_testing(0));
        assert!(!scheduler.move_pending_datagram_to_in_flight_for_testing(5));
    }

    #[test]
    fn expire_next_datagram_expires_the_front_one() {
        let mut scheduler: DatagramScheduler<u32> = DatagramScheduler::new();
        let writable = scheduler
            .create_writable(StreamPriority::default())
            .expect("writable is created");
        assert!(scheduler.queue_datagram(writable, b"x", 7, now()).is_ok());
        let outcome = scheduler
            .expire_next_datagram_for_testing(0, now() + TimeDelta::from_millis(10), None)
            .expect("a datagram is queued");
        assert_eq!(
            outcome.completions,
            vec![Completion {
                callback: 7,
                sent: false,
            }]
        );
        assert_eq!(scheduler.pending_count(), 0);
        assert_eq!(scheduler.expired_pending_datagram_count(), 1);
        assert!(scheduler
            .expire_next_datagram_for_testing(0, now(), None)
            .is_none());
    }
}
