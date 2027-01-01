// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/scheduler/common/process_time_override_coordinator.h` and
//! `.cc`.
//!
//! The C++ installs a process-wide clock override (`ScopedTimeClockOverrides`)
//! so that `base::Time::Now()` and `base::TimeTicks::Now()` follow the
//! coordinator. `chromium_base::time` has no global clock to override, so the
//! coordinator keeps the overridden clock itself, in `current_time()` and
//! `current_ticks()`. The state is per thread, as the C++ is used on one
//! thread, and the tests of different threads do not share it.
//!
//! Callbacks are run after the state is released, so that a callback may call
//! back into the coordinator. The C++ runs them while holding its lock.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta, TimeTicks};

/// `ProcessTimeOverrideCoordinator::ScopedOverride`: one client of the
/// override. It is returned by `create_override`, and ends the override of
/// its client when it is dropped.
pub struct ScopedOverride {
    id: u64,
    schedule_work_callback: Box<dyn Fn()>,
}

impl ScopedOverride {
    /// `ScopedOverride(schedule_work_callback)`: the client of the override with id `id`.
    fn new(id: u64, schedule_work_callback: Box<dyn Fn()>) -> Self {
        Self {
            id,
            schedule_work_callback,
        }
    }

    /// `TryAdvancingTime`: asks to move the overridden clock to
    /// `requested_ticks`. Returns the time the clock is at afterwards.
    pub fn try_advancing_time(&self, requested_ticks: TimeTicks) -> TimeTicks {
        ProcessTimeOverrideCoordinator::try_advancing_time_for(self.id, requested_ticks)
    }

    /// `NowTicks`: the overridden ticks of the process.
    pub fn now_ticks(&self) -> TimeTicks {
        ProcessTimeOverrideCoordinator::current_ticks()
    }

    /// `ScheduleWork`: asks the client to run its work again.
    fn schedule_work(&self) {
        (self.schedule_work_callback)();
    }
}

impl Drop for ScopedOverride {
    fn drop(&mut self) {
        ProcessTimeOverrideCoordinator::instance(|coordinator| {
            coordinator.unregister_override(self.id);
        });
    }
}

/// One registered client: the ticks it has asked for, and the client itself.
struct Client {
    ticks: TimeTicks,
    handle: Weak<ScopedOverride>,
}

/// `ProcessTimeOverrideCoordinator`. It is used only through the functions of
/// its thread-local instance.
pub struct ProcessTimeOverrideCoordinator {
    initial_time: Time,
    initial_ticks: TimeTicks,
    /// Null when the override is not enabled.
    current_ticks: TimeTicks,
    clock_override_enabled: bool,
    requested_ticks_by_client: BTreeMap<u64, Client>,
    next_id: u64,
}

thread_local! {
    static INSTANCE: RefCell<ProcessTimeOverrideCoordinator> =
        RefCell::new(ProcessTimeOverrideCoordinator::new());
}

/// `base::subtle::TimeNowIgnoringOverride`: the real wall clock.
fn time_now_ignoring_override() -> Time {
    let since_unix_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_micros());
    Time::UNIX_EPOCH + TimeDelta::from_micros(since_unix_epoch as i64)
}

/// `base::subtle::TimeTicksNowIgnoringOverride`: the real monotonic clock.
/// Never null, as a process has run for at least one microsecond.
pub(crate) fn time_ticks_now_ignoring_override() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed().as_micros();
    TimeTicks::from_origin(TimeDelta::from_micros((elapsed as i64).max(1)))
}

impl ProcessTimeOverrideCoordinator {
    fn new() -> Self {
        Self {
            initial_time: Time::default(),
            initial_ticks: TimeTicks::default(),
            current_ticks: TimeTicks::default(),
            clock_override_enabled: false,
            requested_ticks_by_client: BTreeMap::new(),
            next_id: 0,
        }
    }

    /// `Instance`: runs `f` with this thread's coordinator.
    fn instance<R>(f: impl FnOnce(&mut Self) -> R) -> R {
        INSTANCE.with_borrow_mut(f)
    }

    /// `CreateOverride`: registers a client that requested `requested_time`
    /// and `requested_ticks`. `schedule_work_callback` runs when the other
    /// clients move the clock, so that this client can run its work again.
    pub fn create_override(
        requested_time: Time,
        requested_ticks: TimeTicks,
        schedule_work_callback: impl Fn() + 'static,
    ) -> Rc<ScopedOverride> {
        let id = Self::instance(|coordinator| {
            let id = coordinator.next_id;
            coordinator.next_id += 1;
            id
        });
        let handle = Rc::new(ScopedOverride::new(id, Box::new(schedule_work_callback)));
        Self::register_override(&handle, requested_time, requested_ticks);
        handle
    }

    /// `RegisterOverride`.
    fn register_override(
        handle: &Rc<ScopedOverride>,
        requested_time: Time,
        requested_ticks: TimeTicks,
    ) {
        Self::instance(|coordinator| {
            if coordinator.requested_ticks_by_client.is_empty() {
                coordinator.enable_override(requested_time, requested_ticks);
            }
            let ticks = coordinator.current_ticks;
            let previous = coordinator.requested_ticks_by_client.insert(
                handle.id,
                Client {
                    ticks,
                    handle: Rc::downgrade(handle),
                },
            );
            // The C++ DCHECKs that the client was not registered yet.
            debug_assert!(previous.is_none());
        });
    }

    /// `UnregisterOverride`.
    fn unregister_override(&mut self, id: u64) {
        let erased = self.requested_ticks_by_client.remove(&id).is_some();
        // The C++ DCHECKs that the client was registered.
        debug_assert!(erased);
        if self.requested_ticks_by_client.is_empty() {
            self.disable_override();
        }
    }

    /// `EnableOverride`.
    fn enable_override(&mut self, initial_time: Time, initial_ticks: TimeTicks) {
        debug_assert!(!self.clock_override_enabled);
        self.initial_time = initial_time;
        self.initial_ticks = initial_ticks;
        self.current_ticks = initial_ticks;
        self.clock_override_enabled = true;
    }

    /// `DisableOverride`.
    fn disable_override(&mut self) {
        debug_assert!(self.clock_override_enabled);
        self.clock_override_enabled = false;
        self.current_ticks = TimeTicks::default();
    }

    /// `TryAdvancingTime` for the client `id`. The clients that are behind are
    /// told to run their work after the state is released.
    fn try_advancing_time_for(id: u64, requested_ticks: TimeTicks) -> TimeTicks {
        let (new_ticks, to_notify) = Self::instance(|coordinator| {
            let previous_ticks = coordinator.current_ticks;
            if requested_ticks <= previous_ticks {
                return (previous_ticks, Vec::new());
            }
            let Some(client) = coordinator.requested_ticks_by_client.get_mut(&id) else {
                // The C++ CHECKs that the client is registered.
                panic!("TryAdvancingTime called for a client that is not registered");
            };
            if client.ticks == requested_ticks {
                return (previous_ticks, Vec::new());
            }
            client.ticks = requested_ticks;
            let mut new_ticks = requested_ticks;
            for entry in coordinator.requested_ticks_by_client.values() {
                if entry.ticks < new_ticks {
                    new_ticks = entry.ticks;
                }
            }
            let mut to_notify = Vec::new();
            if new_ticks > previous_ticks {
                coordinator.current_ticks = new_ticks;
                for (other_id, entry) in &coordinator.requested_ticks_by_client {
                    if *other_id != id {
                        if let Some(handle) = entry.handle.upgrade() {
                            to_notify.push(handle);
                        }
                    }
                }
            }
            (new_ticks, to_notify)
        });
        for handle in to_notify {
            handle.schedule_work();
        }
        new_ticks
    }

    /// `CurrentTime`: the overridden wall clock, or the real one when the
    /// override is not enabled.
    pub fn current_time() -> Time {
        Self::instance(|coordinator| {
            let ticks = coordinator.current_ticks;
            if ticks.is_null() {
                return time_now_ignoring_override();
            }
            coordinator.initial_time + (ticks - coordinator.initial_ticks)
        })
    }

    /// `CurrentTicks`: the overridden monotonic clock, or the real one when the
    /// override is not enabled.
    pub fn current_ticks() -> TimeTicks {
        Self::instance(|coordinator| {
            let ticks = coordinator.current_ticks;
            if ticks.is_null() {
                time_ticks_now_ignoring_override()
            } else {
                ticks
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn start_time() -> Time {
        Time::from_origin(TimeDelta::from_secs(5000))
    }

    fn real_ticks_now() -> TimeTicks {
        time_ticks_now_ignoring_override()
    }

    #[test]
    fn single_client() {
        let start_ticks = real_ticks_now() + TimeDelta::from_secs(5);
        let callback_count = Rc::new(Cell::new(0));
        let callback_count_in = Rc::clone(&callback_count);
        let time_override =
            ProcessTimeOverrideCoordinator::create_override(start_time(), start_ticks, move || {
                callback_count_in.set(callback_count_in.get() + 1)
            });
        assert_eq!(time_override.now_ticks(), start_ticks);
        // The override clock (CurrentTicks) is the process clock here.
        assert_eq!(ProcessTimeOverrideCoordinator::current_ticks(), start_ticks);
        assert_eq!(ProcessTimeOverrideCoordinator::current_time(), start_time());

        assert_eq!(
            time_override.try_advancing_time(start_ticks + TimeDelta::from_secs(1)),
            start_ticks + TimeDelta::from_secs(1)
        );
        assert_eq!(
            time_override.now_ticks(),
            start_ticks + TimeDelta::from_secs(1)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_ticks(),
            start_ticks + TimeDelta::from_secs(1)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_time(),
            start_time() + TimeDelta::from_secs(1)
        );

        // A single client can always get what it wants.
        assert_eq!(
            time_override.try_advancing_time(start_ticks + TimeDelta::from_secs(2)),
            start_ticks + TimeDelta::from_secs(2)
        );
        assert_eq!(
            time_override.now_ticks(),
            start_ticks + TimeDelta::from_secs(2)
        );
        // A single client is never told to run its work.
        assert_eq!(callback_count.get(), 0);
    }

    #[test]
    fn multiple_clients() {
        let start_ticks = real_ticks_now() + TimeDelta::from_secs(5);
        let client1_callback_count = Rc::new(Cell::new(0));
        let client2_callback_count = Rc::new(Cell::new(0));
        let c1 = Rc::clone(&client1_callback_count);
        let client1 =
            ProcessTimeOverrideCoordinator::create_override(start_time(), start_ticks, move || {
                c1.set(c1.get() + 1)
            });
        assert_eq!(client1.now_ticks(), start_ticks);

        // The second client does not get the requested ticks or time, because
        // the overrides are already enabled.
        let c2 = Rc::clone(&client2_callback_count);
        let client2 = ProcessTimeOverrideCoordinator::create_override(
            start_time() + TimeDelta::from_secs(1),
            start_ticks + TimeDelta::from_secs(1),
            move || c2.set(c2.get() + 1),
        );
        assert_eq!(client1.now_ticks(), start_ticks);
        assert_eq!(client2.now_ticks(), start_ticks);
        assert_eq!(ProcessTimeOverrideCoordinator::current_time(), start_time());

        // Nothing happens when the first client tries to advance time.
        assert_eq!(
            client1.try_advancing_time(start_ticks + TimeDelta::from_secs(1)),
            start_ticks
        );
        assert_eq!(ProcessTimeOverrideCoordinator::current_ticks(), start_ticks);
        assert_eq!(ProcessTimeOverrideCoordinator::current_time(), start_time());
        assert_eq!(client1_callback_count.get(), 0);
        assert_eq!(client2_callback_count.get(), 0);

        // The second client succeeds in advancing time to a value before the
        // first client.
        assert_eq!(
            client2.try_advancing_time(start_ticks + TimeDelta::from_millis(100)),
            start_ticks + TimeDelta::from_millis(100)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_ticks(),
            start_ticks + TimeDelta::from_millis(100)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_time(),
            start_time() + TimeDelta::from_millis(100)
        );
        assert_eq!(client1_callback_count.get(), 1);
        assert_eq!(client2_callback_count.get(), 0);

        // The second client tries to advance past the first client, but can
        // not.
        assert_eq!(
            client2.try_advancing_time(start_ticks + TimeDelta::from_millis(2000)),
            start_ticks + TimeDelta::from_millis(1000)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_ticks(),
            start_ticks + TimeDelta::from_millis(1000)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_time(),
            start_time() + TimeDelta::from_millis(1000)
        );
        assert_eq!(client1_callback_count.get(), 2);
        assert_eq!(client2_callback_count.get(), 0);

        // When time is held up by another client, the one ahead may repeatedly
        // try to "advance" to the same value...
        assert_eq!(
            client2.try_advancing_time(start_ticks + TimeDelta::from_millis(2000)),
            start_ticks + TimeDelta::from_millis(1000)
        );
        assert_eq!(client1_callback_count.get(), 2);
        assert_eq!(client2_callback_count.get(), 0);

        // ... or to an earlier value.
        assert_eq!(
            client2.try_advancing_time(start_ticks + TimeDelta::from_millis(1500)),
            start_ticks + TimeDelta::from_millis(1000)
        );
        assert_eq!(client1_callback_count.get(), 2);
        assert_eq!(client2_callback_count.get(), 0);

        // ... and now the second client catches up.
        assert_eq!(
            client1.try_advancing_time(start_ticks + TimeDelta::from_millis(1500)),
            start_ticks + TimeDelta::from_millis(1500)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_ticks(),
            start_ticks + TimeDelta::from_millis(1500)
        );
        assert_eq!(
            ProcessTimeOverrideCoordinator::current_time(),
            start_time() + TimeDelta::from_millis(1500)
        );
        assert_eq!(client1_callback_count.get(), 2);
        assert_eq!(client2_callback_count.get(), 1);
    }

    #[test]
    fn dropping_the_last_client_disables_the_override() {
        let start_ticks = real_ticks_now() + TimeDelta::from_secs(7);
        let time_override =
            ProcessTimeOverrideCoordinator::create_override(start_time(), start_ticks, || {});
        assert_eq!(ProcessTimeOverrideCoordinator::current_ticks(), start_ticks);
        drop(time_override);
        // Without an override the clock is the real one again.
        assert!(ProcessTimeOverrideCoordinator::current_ticks() < start_ticks);
    }
}
