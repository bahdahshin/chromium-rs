// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ScopedTime`: binds a timestamp to an identifier for the dynamic extent
//! of a scope, so that code below it can read the timestamp with
//! `ScopedTime::get_current`.
//!
//! The scopes of one thread form a stack, as in C++, where the bindings are
//! linked through `previous_`.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use ui_base_s3::{unique_identifier_type, unique_identifier_value};

unique_identifier_type!(
    /// `ScopedTimeId`: the identifier that a `ScopedTime` binds.
    pub ScopedTimeId
);

unique_identifier_value!(pub ScopedTimeId, INPUT_EVENT_TIME, "kInputEventTime");

thread_local! {
    /// The active bindings of this thread, innermost last.
    static CURRENT_SCOPED_TIMES: RefCell<Vec<(ScopedTimeId, TimeTicks)>> =
        const { RefCell::new(Vec::new()) };
}

/// Binds `time` to `id` until this value is dropped. It is not `Send`, because
/// the bindings belong to the thread that made them.
#[must_use]
pub struct ScopedTime {
    /// Position of this binding in the thread's stack.
    depth: usize,
    /// Makes the type `!Send` and `!Sync`.
    _thread_bound: PhantomData<Rc<()>>,
}

impl ScopedTime {
    /// `id` must be set, as `CHECK(id_)` requires.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not set.
    pub fn new(id: ScopedTimeId, time: TimeTicks) -> Self {
        assert!(id.is_set(), "ScopedTime needs a set identifier");
        let depth = CURRENT_SCOPED_TIMES.with(|stack| {
            let mut stack = stack.borrow_mut();
            stack.push((id, time));
            stack.len() - 1
        });
        Self {
            depth,
            _thread_bound: PhantomData,
        }
    }

    /// Returns the timestamp of the innermost active binding for `id` on this
    /// thread, or a null `TimeTicks` if there is none, or if the innermost one
    /// bound a null timestamp.
    ///
    /// # Panics
    ///
    /// Panics if `id` is not set.
    pub fn get_current(id: ScopedTimeId) -> TimeTicks {
        assert!(
            id.is_set(),
            "ScopedTime::get_current needs a set identifier"
        );
        CURRENT_SCOPED_TIMES.with(|stack| {
            let stack = stack.borrow();
            stack
                .iter()
                .rev()
                .find(|(bound, _)| *bound == id)
                .map(|(_, time)| *time)
                .unwrap_or_default()
        })
    }
}

impl Drop for ScopedTime {
    /// # Panics
    ///
    /// Panics if the bindings are not released in the reverse order of their
    /// creation, as `CHECK_EQ(GetCurrentScopedTime(), this)` does.
    fn drop(&mut self) {
        CURRENT_SCOPED_TIMES.with(|stack| {
            let mut stack = stack.borrow_mut();
            assert_eq!(
                stack.len(),
                self.depth + 1,
                "ScopedTime must be released in reverse order"
            );
            stack.pop();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    unique_identifier_value!(
        ScopedTimeId,
        TEST_TIME_A,
        "scoped_time_unittest::kTestTimeA"
    );
    unique_identifier_value!(
        ScopedTimeId,
        TEST_TIME_B,
        "scoped_time_unittest::kTestTimeB"
    );

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn default_is_null() {
        assert!(ScopedTime::get_current(INPUT_EVENT_TIME).is_null());
    }

    #[test]
    fn binds_and_restores_across_nested_scopes() {
        let now = TimeTicks::from_origin(ms(100_000));
        let outer_time = now - ms(20);
        let inner_time = now - ms(10);
        {
            let _outer = ScopedTime::new(INPUT_EVENT_TIME, outer_time);
            assert_eq!(outer_time, ScopedTime::get_current(INPUT_EVENT_TIME));
            {
                let _inner = ScopedTime::new(INPUT_EVENT_TIME, inner_time);
                assert_eq!(inner_time, ScopedTime::get_current(INPUT_EVENT_TIME));
                {
                    let _cleared = ScopedTime::new(INPUT_EVENT_TIME, TimeTicks::default());
                    assert!(ScopedTime::get_current(INPUT_EVENT_TIME).is_null());
                }
                assert_eq!(inner_time, ScopedTime::get_current(INPUT_EVENT_TIME));
            }
            assert_eq!(outer_time, ScopedTime::get_current(INPUT_EVENT_TIME));
        }
        assert!(ScopedTime::get_current(INPUT_EVENT_TIME).is_null());
    }

    #[test]
    fn distinct_ids_do_not_collide() {
        let now = TimeTicks::from_origin(ms(100_000));
        let time_a1 = now - ms(30);
        let time_a2 = now - ms(20);
        let time_b1 = now - ms(10);
        assert!(ScopedTime::get_current(TEST_TIME_A).is_null());
        assert!(ScopedTime::get_current(TEST_TIME_B).is_null());
        {
            let _scope_a1 = ScopedTime::new(TEST_TIME_A, time_a1);
            assert_eq!(time_a1, ScopedTime::get_current(TEST_TIME_A));
            assert!(ScopedTime::get_current(TEST_TIME_B).is_null());
            {
                let _scope_b1 = ScopedTime::new(TEST_TIME_B, time_b1);
                assert_eq!(time_a1, ScopedTime::get_current(TEST_TIME_A));
                assert_eq!(time_b1, ScopedTime::get_current(TEST_TIME_B));
                {
                    let _scope_a2 = ScopedTime::new(TEST_TIME_A, time_a2);
                    assert_eq!(time_a2, ScopedTime::get_current(TEST_TIME_A));
                    assert_eq!(time_b1, ScopedTime::get_current(TEST_TIME_B));
                }
                assert_eq!(time_a1, ScopedTime::get_current(TEST_TIME_A));
                assert_eq!(time_b1, ScopedTime::get_current(TEST_TIME_B));
            }
            assert_eq!(time_a1, ScopedTime::get_current(TEST_TIME_A));
            assert!(ScopedTime::get_current(TEST_TIME_B).is_null());
        }
        assert!(ScopedTime::get_current(TEST_TIME_A).is_null());
        assert!(ScopedTime::get_current(TEST_TIME_B).is_null());
    }
}
