// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `visibility_timer_tab_helper`, the port of
//! `visibility_timer_tab_helper_unittest.cc`. The C++ test uses a
//! `RenderViewHostTestHarness` with a mock clock. Here a fake WebContents
//! stands in for it, and the `TaskQueue` has the mock clock.

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use content_public_s2::visibility::Visibility;
use content_public_s3::web_contents_user_data::WebContentsUserDataHost;

use super::{VisibilitySource, VisibilityTimerTabHelper};

/// The WebContents of the test: its visibility, and its user data.
struct FakeWebContents {
    visibility: Cell<Visibility>,
    user_data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
}

impl FakeWebContents {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            visibility: Cell::new(Visibility::HIDDEN),
            user_data: RefCell::default(),
        })
    }
}

impl VisibilitySource for FakeWebContents {
    fn visibility(&self) -> Visibility {
        self.visibility.get()
    }

    fn is_being_destroyed(&self) -> bool {
        false
    }
}

impl WebContentsUserDataHost for FakeWebContents {
    fn set_user_data(&self, key: TypeId, data: Rc<dyn Any>) {
        self.user_data.borrow_mut().insert(key, data);
    }

    fn get_user_data(&self, key: TypeId) -> Option<Rc<dyn Any>> {
        self.user_data.borrow().get(&key).cloned()
    }
}

/// `WasShown()` and `WasHidden()` of the WebContents: the visibility changes,
/// and the helper is told, as the WebContentsObserver would be.
fn set_visibility(
    contents: &FakeWebContents,
    helper: &VisibilityTimerTabHelper<FakeWebContents>,
    visibility: Visibility,
) {
    contents.visibility.set(visibility);
    helper.on_visibility_changed(visibility);
}

/// The test fixture: the WebContents, and the queue with the mock clock.
struct Fixture {
    contents: Rc<FakeWebContents>,
    queue: Rc<TaskQueue>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            contents: FakeWebContents::new(),
            queue: Rc::new(TaskQueue::default()),
        }
    }

    /// `VisibilityTimerTabHelper::CreateForWebContents(web_contents())`, then
    /// `FromWebContents()`.
    fn create_helper(&self) -> Rc<VisibilityTimerTabHelper<FakeWebContents>> {
        VisibilityTimerTabHelper::create_for_web_contents(&self.contents, Rc::clone(&self.queue));
        VisibilityTimerTabHelper::from_web_contents(&*self.contents)
            .expect("the helper was just created")
    }

    fn was_shown(&self, helper: &VisibilityTimerTabHelper<FakeWebContents>) {
        set_visibility(&self.contents, helper, Visibility::VISIBLE);
    }

    fn was_hidden(&self, helper: &VisibilityTimerTabHelper<FakeWebContents>) {
        set_visibility(&self.contents, helper, Visibility::HIDDEN);
    }

    fn fast_forward_by(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }
}

#[test]
fn delay() {
    let fixture = Fixture::new();
    let helper = fixture.create_helper();
    let task_executed = Rc::new(Cell::new(false));

    let executed = Rc::clone(&task_executed);
    helper.post_task_after_visible_delay(
        move || {
            assert!(!executed.get());
            executed.set(true);
        },
        TimeDelta::from_secs(1),
    );

    assert!(!task_executed.get());

    // The task will be executed after 1 second, but the timer is reset whenever
    // the tab is not visible, so these 500ms never add up to >= 1 second.
    for _ in 0..10 {
        fixture.was_shown(&helper);
        fixture.fast_forward_by(TimeDelta::from_millis(500));
        fixture.was_hidden(&helper);
    }

    assert!(!task_executed.get());

    // Time elapsed whilst hidden is not counted. This line also clears out any
    // old scheduled timer tasks.
    fixture.fast_forward_by(TimeDelta::from_days(1));

    assert!(!task_executed.get());

    // So 500ms is still not enough.
    fixture.was_shown(&helper);
    fixture.fast_forward_by(TimeDelta::from_millis(500));

    assert!(!task_executed.get());

    // But 5*500ms > 1 second, so it should now be blocked.
    for _ in 0..4 {
        fixture.fast_forward_by(TimeDelta::from_millis(500));
    }

    assert!(task_executed.get());
}

#[test]
fn tasks_are_queued_in_dormant_state() {
    let fixture = Fixture::new();
    let helper = fixture.create_helper();
    let tasks_executed = Rc::new(RefCell::new(String::new()));

    let executed = Rc::clone(&tasks_executed);
    helper.post_task_after_visible_delay(
        move || executed.borrow_mut().push('1'),
        TimeDelta::from_secs(1),
    );
    fixture.was_shown(&helper);
    fixture.fast_forward_by(TimeDelta::from_millis(500));

    // Add second task. Its timer does not advance until after the first task
    // completes.
    let executed = Rc::clone(&tasks_executed);
    helper.post_task_after_visible_delay(
        move || executed.borrow_mut().push('2'),
        TimeDelta::from_secs(1),
    );

    fixture.was_hidden(&helper);
    fixture.was_shown(&helper);
    fixture.fast_forward_by(TimeDelta::from_millis(990));

    assert_eq!("", *tasks_executed.borrow());

    fixture.fast_forward_by(TimeDelta::from_millis(11));

    assert_eq!("1", *tasks_executed.borrow());

    fixture.fast_forward_by(TimeDelta::from_millis(1000));

    assert_eq!("12", *tasks_executed.borrow());
}

#[test]
fn pending_timer_does_not_keep_the_queue_alive() {
    let fixture = Fixture::new();
    let helper = fixture.create_helper();
    fixture.was_shown(&helper);
    helper.post_task_after_visible_delay(|| {}, TimeDelta::from_secs(1));
    let weak_queue = Rc::downgrade(&fixture.queue);
    drop(helper);
    drop(fixture);
    assert!(weak_queue.upgrade().is_none());
}
