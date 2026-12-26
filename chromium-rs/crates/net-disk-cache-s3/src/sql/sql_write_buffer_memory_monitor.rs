// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/sql_write_buffer_memory_monitor.{h,cc}`: a limit
//! on the memory that the write buffers of the SQL cache use, and the
//! reservations that hold that memory.
//!
//! The C++ `WeakPtr` of the monitor is a `Weak` here. A reservation whose
//! monitor was dropped releases nothing. The C++ `SEQUENCE_CHECKER`s are not
//! ported. The monitor and its reservations are not `Send`, so they stay on one
//! thread.

use std::cell::Cell;
use std::rc::{Rc, Weak};

/// The state that the reservations and the monitor share.
struct MonitorState {
    /// `max_size_`.
    max_size: i64,
    /// `current_size_`.
    current_size: Cell<i64>,
}

/// `SqlWriteBufferMemoryMonitor::ScopedReservation`: holds memory from the
/// monitor, and gives it back when it is dropped.
///
/// It is move-only, as the Rust values are. The C++ move assignment does not
/// give back the memory that the assigned-to reservation held; see
/// [`ScopedReservation::assign`].
#[derive(Default)]
pub struct ScopedReservation {
    /// `monitor_`: the monitor the memory came from.
    monitor: Option<Weak<MonitorState>>,
    /// `size_`: the bytes reserved.
    size: i64,
}

impl ScopedReservation {
    /// `ScopedReservation()`: an empty reservation.
    pub fn new() -> Self {
        Self::default()
    }

    /// `operator=(ScopedReservation&&)`.
    ///
    /// The C++ operator overwrites `monitor_` and `size_` without giving back
    /// the bytes that this reservation held, so the monitor keeps counting them.
    /// This does the same.
    pub fn assign(&mut self, other: ScopedReservation) {
        let previous = std::mem::replace(self, other);
        // Not given back, as in C++.
        std::mem::forget(previous);
    }

    /// `IncreaseSize(PassKey, monitor, size)`: adds `size` bytes to the
    /// reservation.
    ///
    /// # Panics
    ///
    /// If the reservation already belongs to another monitor, as the C++ `CHECK`
    /// fails.
    fn increase_size(&mut self, monitor: &Rc<MonitorState>, size: i64) {
        if let Some(own) = self.monitor.as_ref() {
            assert!(
                Weak::ptr_eq(own, &Rc::downgrade(monitor)),
                "ScopedReservation: another monitor"
            );
        }
        self.size += size;
        if self.monitor.is_none() {
            self.monitor = Some(Rc::downgrade(monitor));
        }
    }
}

impl Drop for ScopedReservation {
    /// `~ScopedReservation()`: gives the memory back to the monitor, if it still
    /// exists.
    fn drop(&mut self) {
        let Some(monitor) = self.monitor.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        release(&monitor, self.size);
    }
}

/// `SqlWriteBufferMemoryMonitor::Release(size)`.
fn release(monitor: &MonitorState, size: i64) {
    let current = monitor.current_size.get() - size;
    debug_assert!(current >= 0);
    monitor.current_size.set(current);
}

/// `SqlWriteBufferMemoryMonitor`: limits the memory of the write buffers.
pub struct SqlWriteBufferMemoryMonitor {
    state: Rc<MonitorState>,
}

impl SqlWriteBufferMemoryMonitor {
    /// `SqlWriteBufferMemoryMonitor(max_size)`. When the monitor is dropped, the
    /// reservations that are still alive find it gone, and release nothing, as
    /// the C++ `WeakPtr` does.
    pub fn new(max_size: i64) -> Self {
        Self {
            state: Rc::new(MonitorState {
                max_size,
                current_size: Cell::new(0),
            }),
        }
    }

    /// `CurrentSize()`: the total of the memory that is allocated.
    pub fn current_size(&self) -> i64 {
        self.state.current_size.get()
    }

    /// `Allocate(size, reservation)`: tries to allocate `size` bytes. Returns
    /// true if the total does not go over the maximum. Then `reservation` holds
    /// the bytes.
    ///
    /// # Panics
    ///
    /// If `size` is negative, as the C++ `CHECK_GE` fails.
    pub fn allocate(&self, size: i32, reservation: &mut ScopedReservation) -> bool {
        assert!(size >= 0, "SqlWriteBufferMemoryMonitor: negative size");
        let size = i64::from(size);
        let current = self.state.current_size.get();
        if current + size > self.state.max_size {
            return false;
        }
        if size == 0 {
            return true;
        }
        self.state.current_size.set(current + size);
        reservation.increase_size(&self.state, size);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocate_within_limit_and_release_on_drop() {
        let monitor = SqlWriteBufferMemoryMonitor::new(100);
        assert_eq!(monitor.current_size(), 0);
        let mut reservation = ScopedReservation::new();
        assert!(monitor.allocate(60, &mut reservation));
        assert_eq!(monitor.current_size(), 60);
        // Over the limit: nothing is allocated.
        let mut other = ScopedReservation::new();
        assert!(!monitor.allocate(50, &mut other));
        assert_eq!(monitor.current_size(), 60);
        // Zero bytes always fit, and reserve nothing.
        assert!(monitor.allocate(0, &mut other));
        assert_eq!(monitor.current_size(), 60);
        drop(reservation);
        assert_eq!(monitor.current_size(), 0);
    }

    #[test]
    fn reservation_after_monitor_is_gone_releases_nothing() {
        let mut reservation = ScopedReservation::new();
        {
            let monitor = SqlWriteBufferMemoryMonitor::new(100);
            assert!(monitor.allocate(10, &mut reservation));
        }
        // The monitor is gone, so dropping the reservation does not panic.
        drop(reservation);
    }

    #[test]
    fn assign_does_not_release_the_previous_memory() {
        let monitor = SqlWriteBufferMemoryMonitor::new(100);
        let mut a = ScopedReservation::new();
        assert!(monitor.allocate(30, &mut a));
        let mut b = ScopedReservation::new();
        assert!(monitor.allocate(20, &mut b));
        a.assign(b);
        // The 30 bytes of the old `a` were not given back, as in C++.
        assert_eq!(monitor.current_size(), 50);
    }

    #[test]
    #[should_panic]
    fn allocate_negative_size_panics() {
        let monitor = SqlWriteBufferMemoryMonitor::new(100);
        let mut reservation = ScopedReservation::new();
        monitor.allocate(-1, &mut reservation);
    }
}
