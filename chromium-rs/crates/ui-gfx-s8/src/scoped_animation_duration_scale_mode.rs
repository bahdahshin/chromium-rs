// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/scoped_animation_duration_scale_mode.h` and `.cc`: a scope that sets
//! the duration multiplier of animations, with a way to disable them.
//!
//! The multiplier is global in C++. Here it is per thread, so that tests on
//! several threads do not see each other's scopes.

use std::cell::Cell;

thread_local! {
    /// The active multiplier.
    static DURATION_MULTIPLIER: Cell<f32> = const { Cell::new(1.0) };
    /// How many `DISABLE_ANIMATION` scopes are active.
    static DISABLE_COUNT: Cell<i32> = const { Cell::new(0) };
    /// The multiplier to restore when the last disable scope ends.
    static PRE_DISABLE: Cell<f32> = const { Cell::new(1.0) };
}

/// `gfx::ScopedAnimationDurationScaleMode`.
#[derive(Debug)]
pub struct ScopedAnimationDurationScaleMode {
    /// The multiplier to restore on drop. `None` if this scope was created
    /// while animations are disabled, and is ignored.
    previous_duration_multiplier: Option<f32>,
    disable: bool,
}

impl ScopedAnimationDurationScaleMode {
    /// Animation duration multipliers.
    pub const NORMAL_DURATION: f32 = 1.0;
    /// 4 times faster.
    pub const FAST_DURATION: f32 = 1.0 / 4.0;
    /// 4 times slower.
    pub const SLOW_DURATION: f32 = 4.0;
    /// A very short but non-zero duration, for tests that assert things about
    /// animations after creating them. 20 times faster.
    pub const NON_ZERO_DURATION: f32 = 1.0 / 20.0;
    /// Animations complete immediately after being created. Used by most tests.
    pub const ZERO_DURATION: f32 = 0.0;
    /// Disables animations and ignores attempts to change the duration, until
    /// all active `DISABLE_ANIMATION` scopes are dropped.
    pub const DISABLE_ANIMATION: f32 = -1.0;

    /// Sets the multiplier to `scoped_multiplier` until the scope is dropped.
    pub fn new(scoped_multiplier: f32) -> Self {
        let previous_duration_multiplier =
            compute_old_duration_multiplier(scoped_multiplier, DURATION_MULTIPLIER.with(Cell::get));
        let disable = scoped_multiplier == Self::DISABLE_ANIMATION;
        debug_assert!(
            disable || (0.0..=10.0).contains(&scoped_multiplier),
            "the multiplier is out of range"
        );

        if disable {
            if DISABLE_COUNT.with(Cell::get) == 0 {
                PRE_DISABLE.with(|pre| pre.set(DURATION_MULTIPLIER.with(Cell::get)));
                DURATION_MULTIPLIER.with(|m| m.set(Self::ZERO_DURATION));
            }
            DISABLE_COUNT.with(|count| count.set(count.get() + 1));
        } else if previous_duration_multiplier.is_some() {
            DURATION_MULTIPLIER.with(|m| m.set(scoped_multiplier));
        }

        Self {
            previous_duration_multiplier,
            disable,
        }
    }

    /// The active multiplier.
    pub fn duration_multiplier() -> f32 {
        DURATION_MULTIPLIER.with(Cell::get)
    }

    /// Whether the active multiplier is zero.
    pub fn is_zero() -> bool {
        Self::duration_multiplier() == Self::ZERO_DURATION
    }
}

/// `ComputeOldDurationMultiplier`. `None` when the request is ignored because
/// animations are disabled.
fn compute_old_duration_multiplier(scoped_multiplier: f32, current: f32) -> Option<f32> {
    if DISABLE_COUNT.with(Cell::get) > 0
        && scoped_multiplier != ScopedAnimationDurationScaleMode::DISABLE_ANIMATION
    {
        // The C++ code logs a warning here. Logging is not ported.
        return None;
    }
    Some(current)
}

impl Drop for ScopedAnimationDurationScaleMode {
    fn drop(&mut self) {
        if self.disable {
            if DISABLE_COUNT.with(Cell::get) > 0 {
                DISABLE_COUNT.with(|count| count.set(count.get() - 1));
                if DISABLE_COUNT.with(Cell::get) == 0 {
                    DURATION_MULTIPLIER.with(|m| m.set(PRE_DISABLE.with(Cell::get)));
                }
            }
        } else if let Some(previous) = self.previous_duration_multiplier {
            if DISABLE_COUNT.with(Cell::get) > 0 {
                PRE_DISABLE.with(|pre| pre.set(previous));
            } else {
                DURATION_MULTIPLIER.with(|m| m.set(previous));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Scope = ScopedAnimationDurationScaleMode;

    /// The fixture of the C++ tests: checks the normal duration before and after
    /// each test.
    struct Fixture;

    impl Fixture {
        fn new() -> Self {
            assert_eq!(Scope::NORMAL_DURATION, Scope::duration_multiplier());
            assert!(!Scope::is_zero());
            Self
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            assert_eq!(Scope::NORMAL_DURATION, Scope::duration_multiplier());
            assert!(!Scope::is_zero());
        }
    }

    #[test]
    fn basic_disable_animation() {
        let _fixture = Fixture::new();
        {
            let _disable = Scope::new(Scope::DISABLE_ANIMATION);
            assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
            assert!(Scope::is_zero());
        }
        assert_eq!(Scope::NORMAL_DURATION, Scope::duration_multiplier());
    }

    #[test]
    fn non_lifo_disable_animations() {
        let _fixture = Fixture::new();
        let mut scope_a = Some(Scope::new(Scope::DISABLE_ANIMATION));
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
        let mut scope_b = Some(Scope::new(Scope::DISABLE_ANIMATION));
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());

        // Destroy scope_a first (non-LIFO).
        scope_a.take();
        // The multiplier stays zero, because scope_b is still active.
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
        assert!(Scope::is_zero());

        scope_b.take();
        // The multiplier is restored.
        assert_eq!(Scope::NORMAL_DURATION, Scope::duration_multiplier());
        assert!(!Scope::is_zero());
    }

    #[test]
    fn ignore_non_disable_while_in_disable_animation() {
        let _fixture = Fixture::new();
        let _disable = Scope::new(Scope::DISABLE_ANIMATION);
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
        {
            let _slow = Scope::new(Scope::SLOW_DURATION);
            // The request is ignored, and the multiplier stays at zero.
            assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
            assert!(Scope::is_zero());
        }
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
    }

    #[test]
    fn preserves_non_zero_initial_multiplier() {
        let _fixture = Fixture::new();
        let _slow = Scope::new(Scope::SLOW_DURATION);
        assert_eq!(Scope::SLOW_DURATION, Scope::duration_multiplier());

        let mut scope_a = Some(Scope::new(Scope::DISABLE_ANIMATION));
        let mut scope_b = Some(Scope::new(Scope::DISABLE_ANIMATION));
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());

        // Destroy non-LIFO.
        scope_a.take();
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
        scope_b.take();
        // Restores back to the slow duration.
        assert_eq!(Scope::SLOW_DURATION, Scope::duration_multiplier());
    }

    #[test]
    fn non_zero_exits_before_disable_animations_complete() {
        let _fixture = Fixture::new();
        // Start with the normal duration.
        let mut scope_non_zero = Some(Scope::new(Scope::SLOW_DURATION));
        assert_eq!(Scope::SLOW_DURATION, Scope::duration_multiplier());

        let mut scope_disable = Some(Scope::new(Scope::DISABLE_ANIMATION));
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());

        // The non-zero scope ends while the disable scope is active. It sets the
        // value to restore, but the multiplier stays at zero.
        scope_non_zero.take();
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());

        // When the disable scope ends, the updated value is restored.
        scope_disable.take();
        assert_eq!(Scope::NORMAL_DURATION, Scope::duration_multiplier());
    }

    #[test]
    fn zero_duration_can_be_overridden_by_nested_scope() {
        let _fixture = Fixture::new();
        let _zero = Scope::new(Scope::ZERO_DURATION);
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
        {
            let _slow = Scope::new(Scope::SLOW_DURATION);
            assert_eq!(Scope::SLOW_DURATION, Scope::duration_multiplier());
            assert!(!Scope::is_zero());
        }
        assert_eq!(Scope::ZERO_DURATION, Scope::duration_multiplier());
    }
}
