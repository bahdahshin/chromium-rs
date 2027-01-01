// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/resource_coordinator/lifecycle_unit.{h,cc}`, and of
//! the enums of `lifecycle_unit_state.mojom` that the header uses.
//!
//! `LifecycleUnitSource`, `LifecycleUnitObserver` and `TabLifecycleUnitExternal`
//! are classes of other slices, so they are associated types of the trait.
//! `LifecycleUnitSet` and `LifecycleUnitVector` keep raw pointers, which are
//! compared by address, as `base::raw_ptr` is.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::{Time, TimeTicks};

/// `mojom::LifecycleUnitState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum LifecycleUnitState {
    /// The LifecycleUnit is alive and active with no CPU throttling.
    Active = 0,
    /// The LifecycleUnit is frozen.
    Frozen = 3,
    /// The LifecycleUnit is discarded, and is consuming no system resources.
    Discarded = 5,
}

/// `mojom::LifecycleUnitLoadingState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum LifecycleUnitLoadingState {
    /// Not yet loaded, or loading was attempted but failed.
    Unloaded = 0,
    /// The LifecycleUnit is loading.
    Loading = 1,
    /// The LifecycleUnit is loaded.
    Loaded = 2,
}

/// `mojom::LifecycleUnitDiscardReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum LifecycleUnitDiscardReason {
    /// The discard is requested from outside of TabManager (e.g. by an extension).
    External = 0,
    /// The discard is requested urgently by TabManager when the system is in a
    /// critical condition.
    Urgent = 1,
    /// The discard is requested proactively by PerformanceManager to free up
    /// memory before the system is under memory pressure.
    Proactive = 2,
    /// The discard is requested by PerformanceDetectionManager because the
    /// manager detected intensive resource usage.
    Suggested = 3,
    /// The discard is requested by FreezingPolicy for a frozen tab that grew its
    /// memory usage above a threshold.
    FrozenWithGrowingMemory = 4,
}

/// `LifecycleUnit::SortKey`: sorts units by importance, using the last focused
/// time. The most important unit has the greatest key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SortKey {
    /// Last time at which the unit was focused. `TimeTicks::MAX` if the unit is
    /// currently focused.
    pub last_focused_time: TimeTicks,
}

impl SortKey {
    /// `SortKey(base::TimeTicks last_focused_time)`.
    pub fn new(last_focused_time: TimeTicks) -> SortKey {
        SortKey { last_focused_time }
    }
}

impl PartialOrd for SortKey {
    /// `operator<` compares the last focused times. `operator>` is `other < self`,
    /// which this gives too.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.last_focused_time.partial_cmp(&other.last_focused_time)
    }
}

/// `LifecycleUnitSet`: a `base::flat_set` of raw pointers, ordered by address.
pub type LifecycleUnitSet<L> = BTreeSet<*const L>;

/// `LifecycleUnitVector`: a `std::vector` of raw pointers.
pub type LifecycleUnitVector<L> = Vec<*const L>;

/// `resource_coordinator::LifecycleUnit`: a tab or other unit of the lifecycle.
pub trait LifecycleUnit {
    /// `LifecycleUnitSource`.
    type Source: ?Sized;
    /// `TabLifecycleUnitExternal`.
    type TabLifecycleUnitExternal: ?Sized;
    /// `LifecycleUnitObserver`.
    type Observer: ?Sized;

    /// The source associated with this unit.
    fn get_source(&self) -> &Self::Source;

    /// The `TabLifecycleUnitExternal` of this unit, if any.
    fn as_tab_lifecycle_unit_external(&mut self) -> Option<&mut Self::TabLifecycleUnitExternal>;

    /// A unique id representing this unit.
    fn get_id(&self) -> i32;

    /// The last time ticks at which the unit was focused, or `TimeTicks::MAX`
    /// if the unit is currently focused.
    fn get_last_focused_time_ticks(&self) -> TimeTicks;

    /// The last time at which the unit was focused, or `Time::MAX` if the unit
    /// is currently focused.
    fn get_last_focused_time(&self) -> Time;

    /// The loading state of the unit.
    fn get_loading_state(&self) -> LifecycleUnitLoadingState;

    /// The current state of the unit.
    fn get_state(&self) -> LifecycleUnitState;

    /// The last time at which the state of the unit changed.
    fn get_state_change_time(&self) -> TimeTicks;

    /// The wall-clock time at which the state of the unit last changed. Stamped
    /// together with `get_state_change_time`.
    fn get_state_change_wall_time(&self) -> Time;

    /// Requests that the unit be loaded. Returns true if the request succeeded.
    fn load(&mut self) -> bool;

    /// Discards this unit. Returns true if the unit was discarded and remains
    /// alive, or false if the discard could not complete.
    fn discard(
        &mut self,
        discard_reason: LifecycleUnitDiscardReason,
        resident_set_size_estimate: u64,
    ) -> bool;

    /// `Discard` with the default resident set size estimate of 0.
    fn discard_without_estimate(&mut self, discard_reason: LifecycleUnitDiscardReason) -> bool {
        self.discard(discard_reason, 0)
    }

    /// The number of times this unit has been discarded.
    fn get_discard_count(&self) -> usize;

    /// The most recent discard reason that was applied to this unit. It only
    /// means something if the unit was ever discarded.
    fn get_discard_reason(&self) -> LifecycleUnitDiscardReason;

    /// Adds an observer to this unit.
    fn add_observer(&mut self, observer: &Rc<Self::Observer>);

    /// Removes an observer from this unit.
    fn remove_observer(&mut self, observer: &Rc<Self::Observer>);
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    #[test]
    fn sort_key_comparison() {
        let base_time = TimeTicks::default();
        let a = SortKey::new(base_time);
        let b = SortKey::new(base_time + TimeDelta::from_hours(1));
        let c = SortKey::new(base_time + TimeDelta::from_hours(2));
        assert_ne!(a.partial_cmp(&a), Some(Ordering::Less));
        assert_eq!(a.partial_cmp(&b), Some(Ordering::Less));
        assert_eq!(a.partial_cmp(&c), Some(Ordering::Less));
        assert_ne!(b.partial_cmp(&a), Some(Ordering::Less));
        assert_ne!(b.partial_cmp(&b), Some(Ordering::Less));
        assert_eq!(b.partial_cmp(&c), Some(Ordering::Less));
        assert_ne!(c.partial_cmp(&a), Some(Ordering::Less));
        assert_ne!(c.partial_cmp(&b), Some(Ordering::Less));
        assert_ne!(c.partial_cmp(&c), Some(Ordering::Less));
        assert_ne!(a.partial_cmp(&a), Some(Ordering::Greater));
        assert_ne!(a.partial_cmp(&b), Some(Ordering::Greater));
        assert_ne!(a.partial_cmp(&c), Some(Ordering::Greater));
        assert_eq!(b.partial_cmp(&a), Some(Ordering::Greater));
        assert_ne!(b.partial_cmp(&b), Some(Ordering::Greater));
        assert_ne!(b.partial_cmp(&c), Some(Ordering::Greater));
        assert_eq!(c.partial_cmp(&a), Some(Ordering::Greater));
        assert_eq!(c.partial_cmp(&b), Some(Ordering::Greater));
        assert_ne!(c.partial_cmp(&c), Some(Ordering::Greater));
    }
}
