// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/base/synced_property.h`: a value that the main thread and the impl
//! thread both change, kept as a base value plus a delta for each tree.
//!
//! The C++ class is a `RefCounted` template. Here it is a plain struct: the
//! owner decides how to share it, for example with `Rc<RefCell<..>>`.

use std::ops::{Add, Sub};

/// The operations of a group of values and deltas, `T` in `SyncedProperty<T>`.
pub trait PropertyGroup {
    type BaseType: Copy + PartialEq;
    type DeltaType: Copy + PartialEq;

    /// `IdentityBase()`.
    fn identity_base() -> Self::BaseType;
    /// `IdentityDelta()`.
    fn identity_delta() -> Self::DeltaType;
    /// `ApplyDelta(v, delta)`.
    fn apply_delta(v: Self::BaseType, delta: Self::DeltaType) -> Self::BaseType;
    /// `DeltaBetweenBases(v1, v2)`.
    fn delta_between_bases(v1: Self::BaseType, v2: Self::BaseType) -> Self::DeltaType;
    /// `DeltaBetweenDeltas(d1, d2)`.
    fn delta_between_deltas(d1: Self::DeltaType, d2: Self::DeltaType) -> Self::DeltaType;
    /// `CombineDeltas(d1, d2)`.
    fn combine_deltas(d1: Self::DeltaType, d2: Self::DeltaType) -> Self::DeltaType;
}

/// `AdditionGroup<BaseT, DeltaT>`: values add and deltas are differences.
#[derive(Clone, Copy, Debug, Default)]
pub struct AdditionGroup<B, D = B>(std::marker::PhantomData<(B, D)>);

impl<B, D> PropertyGroup for AdditionGroup<B, D>
where
    B: Copy + Default + PartialEq + Add<D, Output = B> + Sub<B, Output = D>,
    D: Copy + Default + PartialEq + Add<D, Output = D> + Sub<D, Output = D>,
{
    type BaseType = B;
    type DeltaType = D;

    fn identity_base() -> B {
        B::default()
    }
    fn identity_delta() -> D {
        D::default()
    }
    fn apply_delta(v: B, delta: D) -> B {
        v + delta
    }
    fn delta_between_bases(v1: B, v2: B) -> D {
        v1 - v2
    }
    fn delta_between_deltas(d1: D, d2: D) -> D {
        d1 - d2
    }
    fn combine_deltas(d1: D, d2: D) -> D {
        d1 + d2
    }
}

/// `ScaleGroup`: values are multiplied by deltas.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScaleGroup;

impl PropertyGroup for ScaleGroup {
    type BaseType = f32;
    type DeltaType = f32;

    fn identity_base() -> f32 {
        1.0
    }
    fn identity_delta() -> f32 {
        1.0
    }
    fn apply_delta(v: f32, delta: f32) -> f32 {
        v * delta
    }
    fn delta_between_bases(v1: f32, v2: f32) -> f32 {
        v1 / v2
    }
    fn delta_between_deltas(d1: f32, d2: f32) -> f32 {
        d1 / d2
    }
    fn combine_deltas(d1: f32, d2: f32) -> f32 {
        d1 * d2
    }
}

/// `SyncedProperty<T>`.
pub struct SyncedProperty<T: PropertyGroup> {
    /// Value last committed to the pending tree.
    pending_base: T::BaseType,
    /// Value last committed to the active tree on the last activation.
    active_base: T::BaseType,
    /// The difference between `active_base` and the user-perceived value.
    active_delta: T::DeltaType,
    /// A value sent to the main thread on a BeginMainFrame, but not yet applied
    /// to the resulting pending tree.
    reflected_delta_in_main_tree: T::DeltaType,
    /// A value sent to the main thread on a BeginMainFrame at a time when the
    /// previous BeginMainFrame is in the ready-to-commit state.
    next_reflected_delta_in_main_tree: T::DeltaType,
    /// The value that was sent to the main thread for BeginMainFrame for the
    /// current pending tree. This is identity outside of the BeginMainFrame to
    /// activation interval.
    reflected_delta_in_pending_tree: T::DeltaType,
    /// When true the pending delta is always identity so that it does not
    /// change and will clobber the active value on push.
    clobber_active_value: bool,
}

impl<T: PropertyGroup> Default for SyncedProperty<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: PropertyGroup> SyncedProperty<T> {
    /// A property whose values and deltas are all identity.
    pub fn new() -> Self {
        Self {
            pending_base: T::identity_base(),
            active_base: T::identity_base(),
            active_delta: T::identity_delta(),
            reflected_delta_in_main_tree: T::identity_delta(),
            next_reflected_delta_in_main_tree: T::identity_delta(),
            reflected_delta_in_pending_tree: T::identity_delta(),
            clobber_active_value: false,
        }
    }

    /// The canonical value for the tree, including the sum of all deltas. The
    /// pending tree uses this for activation, and the active tree for drawing.
    pub fn current(&self, is_active_tree: bool) -> T::BaseType {
        if is_active_tree {
            T::apply_delta(self.active_base, self.active_delta)
        } else {
            T::apply_delta(self.pending_base, self.pending_delta())
        }
    }

    /// Sets the value on the impl thread, due to an impl-thread action. Returns
    /// true if this had any effect. The change stays impl-thread information
    /// until `pull_delta_for_main_thread` takes it.
    pub fn set_current(&mut self, current: T::BaseType) -> bool {
        let delta = T::delta_between_bases(current, self.active_base);
        if self.active_delta == delta {
            return false;
        }
        self.active_delta = delta;
        true
    }

    /// The difference between the last value committed and activated from the
    /// main thread, and the current total value.
    pub fn delta(&self) -> T::DeltaType {
        self.active_delta
    }

    /// Returns the latest active tree delta, and notes that it was sent to the
    /// main thread.
    pub fn pull_delta_for_main_thread(&mut self, next_bmf: bool) -> T::DeltaType {
        let unsent = self.unsent_delta();
        let target = if next_bmf {
            &mut self.next_reflected_delta_in_main_tree
        } else {
            &mut self.reflected_delta_in_main_tree
        };
        debug_assert!(*target == T::identity_delta());
        *target = unsent;
        *target
    }

    /// Pushes the latest value from the main thread onto the pending tree.
    /// Returns true if the main tree and the pending tree now differ.
    pub fn push_main_to_pending(&mut self, main_thread_value: T::BaseType) -> bool {
        self.reflected_delta_in_pending_tree = self.reflected_delta_in_main_tree;
        self.reflected_delta_in_main_tree = self.next_reflected_delta_in_main_tree;
        self.next_reflected_delta_in_main_tree = T::identity_delta();
        self.pending_base = main_thread_value;
        self.current(false) != main_thread_value
    }

    /// Makes the pending value the active base. The delta that the pending tree
    /// reflects is removed from the active delta. Returns true if the pending
    /// and active values differ after the push, or if the active value changed.
    pub fn push_pending_to_active(&mut self) -> bool {
        let pending_value_before_push = self.current(false);
        let active_value_before_push = self.current(true);
        self.active_base = self.pending_base;
        self.active_delta = self.pending_delta();
        self.reflected_delta_in_pending_tree = T::identity_delta();
        self.clobber_active_value = false;
        let current_active_value = self.current(true);
        pending_value_before_push != current_active_value
            || active_value_before_push != current_active_value
    }

    /// Finishes an aborted commit. If the main frame applied the deltas, they
    /// go on to the active tree as a successful commit would send them.
    /// Otherwise the sent delta is dropped.
    pub fn abort_commit(&mut self, next_bmf: bool, main_frame_applied_deltas: bool) {
        if next_bmf {
            // The aborted main frame corresponds to the "next" slot. If the main
            // thread processed its delta, it is added to the reflected delta.
            if main_frame_applied_deltas {
                self.reflected_delta_in_main_tree = T::combine_deltas(
                    self.reflected_delta_in_main_tree,
                    self.next_reflected_delta_in_main_tree,
                );
            }
            self.next_reflected_delta_in_main_tree = T::identity_delta();
        } else {
            // No "next" main frame: this abort was for the primary one.
            if main_frame_applied_deltas {
                let delta = self.reflected_delta_in_main_tree;
                // Simulates the sent value being committed and activated.
                self.pending_base = T::apply_delta(self.pending_base, delta);
                self.active_base = T::apply_delta(self.active_base, delta);
                self.active_delta = T::delta_between_deltas(self.active_delta, delta);
            }
            self.reflected_delta_in_main_tree = T::identity_delta();
        }
    }

    /// Values sent to the main thread and not yet resolved in the pending or
    /// active tree.
    pub fn reflected_delta_in_main_tree(&self) -> T::DeltaType {
        self.reflected_delta_in_main_tree
    }

    /// The delta sent to the main thread for the next BeginMainFrame.
    pub fn next_reflected_delta_in_main_tree(&self) -> T::DeltaType {
        self.next_reflected_delta_in_main_tree
    }

    /// The value last pushed to the pending tree, with no impl-thread delta.
    pub fn pending_base(&self) -> T::BaseType {
        self.pending_base
    }

    /// The value last pushed to the active tree, with no impl-thread delta.
    pub fn active_base(&self) -> T::BaseType {
        self.active_base
    }

    /// The new delta that would be used if the tree were activated now. It
    /// excludes the amount that the pending tree already reflects.
    pub fn pending_delta(&self) -> T::DeltaType {
        if self.clobber_active_value {
            return T::identity_delta();
        }
        T::delta_between_deltas(self.active_delta, self.reflected_delta_in_pending_tree)
    }

    /// The delta that has not been sent to the main thread yet.
    pub fn unsent_delta(&self) -> T::DeltaType {
        T::delta_between_deltas(self.pending_delta(), self.reflected_delta_in_main_tree)
    }

    /// Makes the next push to the active tree overwrite the active value.
    pub fn set_clobber_active_value(&mut self) {
        self.clobber_active_value = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type IntProperty = SyncedProperty<AdditionGroup<i32>>;

    #[test]
    fn new_property_is_identity() {
        let property = IntProperty::new();
        assert_eq!(0, property.current(true));
        assert_eq!(0, property.current(false));
        assert_eq!(0, property.delta());
        assert_eq!(0, property.pending_base());
        assert_eq!(0, property.active_base());
        assert_eq!(0, property.unsent_delta());
    }

    #[test]
    fn set_current_changes_the_delta_only_when_it_differs() {
        let mut property = IntProperty::new();
        assert!(property.set_current(5));
        assert_eq!(5, property.delta());
        assert_eq!(5, property.current(true));
        assert!(!property.set_current(5));
        assert!(property.set_current(2));
        assert_eq!(2, property.delta());
    }

    #[test]
    fn pull_sends_the_unsent_delta_once() {
        let mut property = IntProperty::new();
        property.set_current(5);
        assert_eq!(5, property.pull_delta_for_main_thread(false));
        assert_eq!(5, property.reflected_delta_in_main_tree());
        // The main thread has the delta, so nothing is unsent now.
        assert_eq!(0, property.unsent_delta());
        property.set_current(7);
        assert_eq!(2, property.unsent_delta());
    }

    #[test]
    fn pull_for_the_next_frame_uses_the_next_slot() {
        let mut property = IntProperty::new();
        property.set_current(3);
        assert_eq!(3, property.pull_delta_for_main_thread(true));
        assert_eq!(3, property.next_reflected_delta_in_main_tree());
        assert_eq!(0, property.reflected_delta_in_main_tree());
    }

    #[test]
    fn push_main_to_pending_moves_the_slots() {
        let mut property = IntProperty::new();
        property.set_current(4);
        assert_eq!(4, property.pull_delta_for_main_thread(false));
        // The main thread commits the value 4. The pending tree now reflects
        // the delta that was sent, so the pending value is the same as the main
        // value and nothing is left unsent.
        assert!(!property.push_main_to_pending(4));
        assert_eq!(4, property.pending_base());
        assert_eq!(0, property.reflected_delta_in_main_tree());
        assert_eq!(0, property.next_reflected_delta_in_main_tree());
        assert_eq!(4, property.current(false));
        assert_eq!(0, property.pending_delta());
    }

    #[test]
    fn push_main_to_pending_reports_a_difference() {
        let mut property = IntProperty::new();
        property.set_current(4);
        // Nothing was sent, so the pending value 4 differs from the main value 1.
        assert!(property.push_main_to_pending(1));
        assert_eq!(5, property.current(false));
    }

    #[test]
    fn push_pending_to_active_applies_the_pending_base() {
        let mut property = IntProperty::new();
        property.push_main_to_pending(10);
        assert!(property.push_pending_to_active());
        assert_eq!(10, property.active_base());
        assert_eq!(10, property.current(true));
        // Nothing changed on the second push.
        assert!(!property.push_pending_to_active());
    }

    #[test]
    fn full_commit_cycle_keeps_the_user_value() {
        let mut property = IntProperty::new();
        // The impl thread changes the value to 6 before a main frame.
        property.set_current(6);
        let sent = property.pull_delta_for_main_thread(false);
        assert_eq!(6, sent);
        // The main thread commits the base value 6 and the pending tree.
        property.push_main_to_pending(6);
        assert_eq!(6, property.current(false));
        property.push_pending_to_active();
        assert_eq!(6, property.current(true));
        assert_eq!(6, property.active_base());
        assert_eq!(0, property.delta());
    }

    #[test]
    fn abort_commit_for_the_primary_frame_applies_the_sent_delta() {
        let mut property = IntProperty::new();
        property.set_current(8);
        property.pull_delta_for_main_thread(false);
        property.abort_commit(false, true);
        assert_eq!(8, property.pending_base());
        assert_eq!(8, property.active_base());
        assert_eq!(0, property.delta());
        assert_eq!(0, property.reflected_delta_in_main_tree());
    }

    #[test]
    fn abort_commit_without_applied_deltas_drops_the_sent_delta() {
        let mut property = IntProperty::new();
        property.set_current(8);
        property.pull_delta_for_main_thread(false);
        property.abort_commit(false, false);
        assert_eq!(0, property.pending_base());
        assert_eq!(0, property.active_base());
        assert_eq!(8, property.delta());
        assert_eq!(0, property.reflected_delta_in_main_tree());
    }

    #[test]
    fn abort_commit_for_the_next_frame_combines_into_the_reflected_delta() {
        let mut property = IntProperty::new();
        property.set_current(2);
        property.pull_delta_for_main_thread(false);
        property.set_current(5);
        property.pull_delta_for_main_thread(true);
        property.abort_commit(true, true);
        assert_eq!(5, property.reflected_delta_in_main_tree());
        assert_eq!(0, property.next_reflected_delta_in_main_tree());
    }

    #[test]
    fn clobber_makes_the_pending_delta_identity() {
        let mut property = IntProperty::new();
        property.set_current(9);
        property.set_clobber_active_value();
        assert_eq!(0, property.pending_delta());
        property.push_main_to_pending(1);
        assert!(property.push_pending_to_active());
        assert_eq!(1, property.active_base());
        assert_eq!(1, property.current(true));
    }

    #[test]
    fn scale_group_multiplies() {
        let mut property: SyncedProperty<ScaleGroup> = SyncedProperty::new();
        assert_eq!(1.0, property.current(true));
        assert!(property.set_current(2.0));
        assert_eq!(2.0, property.current(true));
        assert_eq!(2.0, property.delta());
        assert_eq!(2.0, property.pull_delta_for_main_thread(false));
        property.push_main_to_pending(3.0);
        assert_eq!(3.0 * 1.0, property.current(false));
        assert_eq!(1.0, ScaleGroup::identity_base());
    }

    #[test]
    fn addition_group_uses_mixed_types() {
        assert_eq!(0.0, AdditionGroup::<f64, f64>::identity_base());
        assert_eq!(1.5, AdditionGroup::<f64, f64>::apply_delta(1.0, 0.5));
        assert_eq!(
            0.5,
            AdditionGroup::<f64, f64>::delta_between_bases(2.0, 1.5)
        );
        assert_eq!(1.0, AdditionGroup::<f64, f64>::combine_deltas(0.25, 0.75));
        assert_eq!(
            -0.5,
            AdditionGroup::<f64, f64>::delta_between_deltas(0.25, 0.75)
        );
    }
}
