// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/top_chrome/webui_contents_prerenderer_unittest.cc`.
//! The tests keep the order, inputs and expected values of the C++ tests. The
//! WebContents are [`FakeContents`], the delegate is [`FakeDelegate`], and time
//! and memory pressure are the fakes of this crate.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;

use super::*;
use crate::memory_coordinator::testing::TestMemoryConsumerRegistry;
use crate::memory_coordinator::MemoryLimit;
use crate::task_runner::testing::FakeTaskRunner;

fn deadline() -> TimeDelta {
    TimeDelta::from_secs(3)
}

fn delay() -> TimeDelta {
    TimeDelta::from_millis(500)
}

fn ms(n: i64) -> TimeDelta {
    TimeDelta::from_millis(n)
}

/// `delta / 2`, for `TimeDelta`, which has no division.
fn half(delta: TimeDelta) -> TimeDelta {
    TimeDelta::from_micros(delta.in_micros() / 2)
}

/// A WebContents that a test can paint, and whose renderer a test can crash.
struct FakeContents {
    crashed: Cell<bool>,
    painted: Cell<bool>,
    paint_observer: RefCell<Option<Weak<dyn PaintObserver>>>,
}

impl FakeContents {
    fn new_rc() -> Rc<Self> {
        Rc::new(Self {
            crashed: Cell::new(false),
            painted: Cell::new(false),
            paint_observer: RefCell::new(None),
        })
    }

    /// `WebContentsTester::TestDidFirstVisuallyNonEmptyPaint()`: sets the
    /// paint, and tells the observer if there is one.
    fn test_did_first_visually_non_empty_paint(&self) {
        self.painted.set(true);
        // The observer is taken out of the cell before it is called, since it
        // may stop observing.
        let observer = self
            .paint_observer
            .borrow()
            .as_ref()
            .and_then(Weak::upgrade);
        if let Some(observer) = observer {
            observer.did_first_visually_non_empty_paint();
        }
    }
}

impl PrerenderContents for FakeContents {
    fn has_crashed(&self) -> bool {
        self.crashed.get()
    }

    fn completed_first_visually_non_empty_paint(&self) -> bool {
        self.painted.get()
    }

    fn set_paint_observer(&self, observer: Option<Weak<dyn PaintObserver>>) {
        *self.paint_observer.borrow_mut() = observer;
    }
}

/// Builds test WebContents as spares and returns a set result for each check.
struct FakeDelegate {
    can_create_spare: Cell<bool>,
    spare_is_current: Cell<bool>,
    create_count: Cell<i32>,
    check_count: Cell<i32>,
    /// The spares that were built, without keeping them alive.
    created: RefCell<Vec<Weak<FakeContents>>>,
}

impl FakeDelegate {
    fn new() -> Self {
        Self {
            can_create_spare: Cell::new(true),
            spare_is_current: Cell::new(true),
            create_count: Cell::new(0),
            check_count: Cell::new(0),
            created: RefCell::new(Vec::new()),
        }
    }

    /// The spare that was built last, which a test may paint.
    fn last_created(&self) -> Rc<FakeContents> {
        self.created
            .borrow()
            .last()
            .and_then(Weak::upgrade)
            .expect("a spare was built")
    }
}

impl Delegate for FakeDelegate {
    fn create_spare(&self) -> Option<Rc<dyn PrerenderContents>> {
        self.create_count.set(self.create_count.get() + 1);
        if !self.can_create_spare.get() {
            return None;
        }
        let contents = FakeContents::new_rc();
        self.created.borrow_mut().push(Rc::downgrade(&contents));
        Some(contents)
    }

    fn is_spare_current(&self, _spare: &dyn PrerenderContents) -> bool {
        self.check_count.set(self.check_count.get() + 1);
        self.spare_is_current.get()
    }
}

/// The fixture of `WebUIContentsPrerendererTest`.
struct Fixture {
    // Dropped first, so that it unregisters before the registry goes.
    prerenderer: Option<WebUIContentsPrerenderer>,
    runner: Rc<FakeTaskRunner>,
    memory: Rc<TestMemoryConsumerRegistry>,
    delegate: Rc<FakeDelegate>,
}

impl Fixture {
    fn new() -> Self {
        let mut fixture = Self {
            prerenderer: None,
            runner: Rc::new(FakeTaskRunner::new()),
            memory: TestMemoryConsumerRegistry::new(),
            delegate: Rc::new(FakeDelegate::new()),
        };
        fixture.create_prerenderer(None);
        fixture
    }

    /// Replaces the prerenderer with one that skips refills at critical
    /// pressure and drops its spare at or below `evict_memory_limit`.
    fn create_prerenderer(&mut self, evict_memory_limit: Option<MemoryLimit>) {
        self.prerenderer = None;
        self.prerenderer = Some(WebUIContentsPrerenderer::new(
            self.delegate.clone(),
            Params {
                paint_deadline: deadline(),
                delay: delay(),
                skip_memory_limit: MemoryLimit::critical_pressure_threshold(),
                evict_memory_limit,
                consumer_name: "WebUIContentsPrerendererTest",
            },
            self.runner.clone(),
            self.memory.clone(),
        ));
    }

    fn p(&self) -> &WebUIContentsPrerenderer {
        self.prerenderer.as_ref().expect("a prerenderer")
    }

    /// Lowers the memory limit and asks consumers to release memory, as memory
    /// pressure does.
    fn apply_memory_pressure(&self, limit: MemoryLimit) {
        self.memory.notify_update_memory_limit(limit);
        self.memory.notify_release_memory();
    }

    /// Schedules a refill that waits for the deadline only, and runs it.
    fn refill(&self) {
        self.p().schedule_refill(None);
        self.runner.fast_forward_by(deadline() + delay());
        assert!(self.p().has_spare());
    }

    fn fast_forward(&self, delta: TimeDelta) {
        self.runner.fast_forward_by(delta);
    }
}

fn as_dyn(contents: &Rc<FakeContents>) -> Rc<dyn PrerenderContents> {
    contents.clone()
}

fn painted_contents() -> Rc<FakeContents> {
    let contents = FakeContents::new_rc();
    contents.test_did_first_visually_non_empty_paint();
    contents
}

/// Whether the outcome holds the spare that `spare` points to.
fn is_spare(
    contents: &Option<Rc<dyn PrerenderContents>>,
    spare: &Weak<dyn PrerenderContents>,
) -> bool {
    match (contents, spare.upgrade()) {
        (Some(taken), Some(spare)) => Rc::ptr_eq(taken, &spare),
        _ => false,
    }
}

/// Whether the observed WebContents are `contents`.
fn is_observed(observed: &Option<Rc<dyn PrerenderContents>>, contents: &Rc<FakeContents>) -> bool {
    match observed {
        Some(observed) => std::ptr::addr_eq(Rc::as_ptr(observed), Rc::as_ptr(&as_dyn(contents))),
        None => false,
    }
}

#[test]
fn take_without_spare() {
    let f = Fixture::new();
    let outcome = f.p().take();
    assert!(outcome.contents.is_none());
    assert_eq!(TakeResult::NoSpareNotScheduled, outcome.result);
    assert_eq!(0, f.delegate.check_count.get());
    // A take does not schedule a refill by itself.
    assert!(!f.p().is_refill_pending_for_testing());
}

#[test]
fn refills_after_deadline_and_delay() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    assert!(f.p().is_refill_pending_for_testing());
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForPaint,
        f.p().take().result
    );

    f.fast_forward(deadline());
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForDelay,
        f.p().take().result
    );
    f.fast_forward(delay() - ms(1));
    assert!(!f.p().has_spare());
    f.runner.advance_clock(ms(1));
    assert_eq!(TakeResult::NoSpareRefillQueued, f.p().take().result);
    f.runner.run_until_idle();
    assert!(f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn refills_after_paint_before_start() {
    let f = Fixture::new();
    let contents = painted_contents();
    assert!(contents.completed_first_visually_non_empty_paint());
    f.p().schedule_refill(Some(&as_dyn(&contents)));
    assert!(f.p().is_refill_pending_for_testing());
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForDelay,
        f.p().take().result
    );

    f.fast_forward(delay() - ms(1));
    assert!(!f.p().has_spare());
    f.fast_forward(ms(1));
    assert!(f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn refills_after_paint_after_start() {
    let f = Fixture::new();
    let contents = FakeContents::new_rc();
    f.p().schedule_refill(Some(&as_dyn(&contents)));
    assert!(f.p().is_refill_pending_for_testing());
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForPaint,
        f.p().take().result
    );

    f.fast_forward(TimeDelta::from_secs(1));
    assert!(!f.p().has_spare());

    // Contents paints after 1 s.
    contents.test_did_first_visually_non_empty_paint();
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForDelay,
        f.p().take().result
    );

    f.fast_forward(delay() - ms(1));
    assert!(!f.p().has_spare());
    f.fast_forward(ms(1));
    assert!(f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn watched_destroyed_falls_back_to_deadline() {
    let f = Fixture::new();
    let contents = FakeContents::new_rc();
    f.p().schedule_refill(Some(&as_dyn(&contents)));
    assert!(f.p().is_refill_pending_for_testing());

    // Destroy the watched WebContents before paint or deadline. The prerenderer
    // falls back to the paint deadline.
    drop(contents);

    f.fast_forward(deadline());
    assert!(f.p().is_refill_pending_for_testing());
    assert!(!f.p().has_spare());

    f.fast_forward(delay());
    assert!(f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
}

#[test]
fn adopts_spare() {
    let f = Fixture::new();
    // Set a non-default idle reason so the second Take() proves Take() resets it.
    f.p().reset();
    f.refill();
    let spare = f.p().spare_for_testing().expect("a spare");

    let outcome = f.p().take();
    assert!(is_spare(&outcome.contents, &spare));
    assert_eq!(TakeResult::Adopted, outcome.result);
    assert!(!f.p().has_spare());
    assert_eq!(TakeResult::NoSpareNotScheduled, f.p().take().result);
}

#[test]
fn destroys_rejected_spare_synchronously() {
    let f = Fixture::new();
    f.p().reset();
    f.refill();
    let spare = f.p().spare_for_testing().expect("a spare");
    f.delegate.spare_is_current.set(false);

    let outcome = f.p().take();
    assert!(outcome.contents.is_none());
    assert_eq!(TakeResult::DroppedStale, outcome.result);
    assert!(!f.p().has_spare());
    assert_eq!(0, spare.strong_count());
    assert_eq!(TakeResult::NoSpareNotScheduled, f.p().take().result);
}

#[test]
fn drops_painted_spare() {
    let f = Fixture::new();
    f.refill();
    f.delegate
        .last_created()
        .test_did_first_visually_non_empty_paint();

    let outcome = f.p().take();
    assert!(outcome.contents.is_none());
    assert_eq!(TakeResult::DroppedAlreadyPainted, outcome.result);
    assert!(!f.p().has_spare());
    assert_eq!(0, f.delegate.check_count.get());
}

#[test]
fn reset_clears_spare_and_cancels_refill() {
    let f = Fixture::new();
    f.refill();
    let spare = f.p().spare_for_testing().expect("a spare");
    f.p().schedule_refill(None);
    f.p().reset();
    assert_eq!(0, spare.strong_count());
    assert!(!f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(TakeResult::NoSpareReset, f.p().take().result);
    f.fast_forward(deadline() + delay());
    assert!(!f.p().has_spare());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn newer_refill_replaces_pending_one() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    f.fast_forward(deadline());
    // The first refill now waits for its delay. A newer one restarts the wait.
    f.p().schedule_refill(None);
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForPaint,
        f.p().take().result
    );
    f.fast_forward(delay());
    assert!(!f.p().has_spare());

    f.fast_forward(deadline());
    assert!(f.p().has_spare());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn observe_pending_refill_advances_on_paint() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    let inline_contents = FakeContents::new_rc();
    let extra_contents = FakeContents::new_rc();
    // Null does not consume the pending refill; once attached, a second call
    // does not replace the watched WebContents.
    f.p().observe_pending_refill(None);
    f.p()
        .observe_pending_refill(Some(&as_dyn(&inline_contents)));
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForPaint,
        f.p().take().result
    );
    f.p().observe_pending_refill(Some(&as_dyn(&extra_contents)));

    extra_contents.test_did_first_visually_non_empty_paint();
    f.fast_forward(delay());
    assert!(!f.p().has_spare());

    inline_contents.test_did_first_visually_non_empty_paint();
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForDelay,
        f.p().take().result
    );
    f.fast_forward(delay() - ms(1));
    assert!(!f.p().has_spare());
    f.fast_forward(ms(1));
    assert!(f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn observe_pending_refill_starts_delay_if_already_painted() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    let painted = painted_contents();
    f.p().observe_pending_refill(Some(&as_dyn(&painted)));
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForDelay,
        f.p().take().result
    );

    f.fast_forward(delay());
    assert!(f.p().has_spare());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn observe_pending_refill_no_op_when_not_awaiting() {
    let f = Fixture::new();
    let contents = FakeContents::new_rc();

    // Idle (no refill scheduled).
    f.p().observe_pending_refill(Some(&as_dyn(&contents)));
    assert!(!f.p().is_refill_pending_for_testing());
    assert!(f.p().web_contents().is_none());

    // Cancelled via Reset().
    f.p().schedule_refill(None);
    f.p().reset();
    f.p().observe_pending_refill(Some(&as_dyn(&contents)));
    assert!(!f.p().is_refill_pending_for_testing());
    assert!(f.p().web_contents().is_none());

    // Already watching another WebContents.
    let watched = FakeContents::new_rc();
    f.p().schedule_refill(Some(&as_dyn(&watched)));
    f.p().observe_pending_refill(Some(&as_dyn(&contents)));
    assert!(is_observed(&f.p().web_contents(), &watched));
    contents.test_did_first_visually_non_empty_paint();
    f.fast_forward(delay());
    assert!(!f.p().has_spare());

    // Already in the post-deadline delay phase; must not restart or clobber it.
    f.p().schedule_refill(None);
    f.fast_forward(deadline());
    f.fast_forward(half(delay()));
    let late_contents = FakeContents::new_rc();
    f.p().observe_pending_refill(Some(&as_dyn(&late_contents)));
    assert!(f.p().web_contents().is_none());
    late_contents.test_did_first_visually_non_empty_paint();
    f.fast_forward(delay() - half(delay()));
    assert!(f.p().has_spare());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn newer_refill_replaces_observed_inline_refill() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    let first = FakeContents::new_rc();
    f.p().observe_pending_refill(Some(&as_dyn(&first)));
    first.test_did_first_visually_non_empty_paint();

    // A second window opens during the first window's post-paint delay and must
    // reset the refill to wait for the second window's inline paint.
    f.p().schedule_refill(None);
    let second = FakeContents::new_rc();
    f.p().observe_pending_refill(Some(&as_dyn(&second)));
    f.fast_forward(delay());
    assert!(!f.p().has_spare());

    second.test_did_first_visually_non_empty_paint();
    f.fast_forward(delay());
    assert!(f.p().has_spare());
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn skips_refill_when_delegate_creates_nothing() {
    let f = Fixture::new();
    f.delegate.can_create_spare.set(false);
    f.p().schedule_refill(None);
    f.fast_forward(deadline() + delay());
    assert_eq!(1, f.delegate.create_count.get());
    assert!(!f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(TakeResult::NoSpareCreateReturnedNull, f.p().take().result);
}

#[test]
fn build_spare_now_keeps_existing_spare() {
    let f = Fixture::new();
    f.p().build_spare_now();
    assert!(f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    let spare = f.p().spare_for_testing().expect("a spare");

    f.p().build_spare_now();
    assert!(f.p().spare_for_testing().expect("a spare").ptr_eq(&spare));
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn build_spare_now_cancels_pending_refill() {
    // The pending refill must not replace the spare that `BuildSpareNow()`
    // built.
    let f = Fixture::new();
    f.p().schedule_refill(None);
    f.p().build_spare_now();
    let spare = f.p().spare_for_testing().expect("a spare");
    assert!(!f.p().is_refill_pending_for_testing());
    f.fast_forward(deadline() + delay());
    assert!(f.p().spare_for_testing().expect("a spare").ptr_eq(&spare));
    assert_eq!(1, f.delegate.create_count.get());
}

#[test]
fn skips_refill_under_memory_pressure() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    f.memory
        .notify_update_memory_limit(MemoryLimit::critical_pressure_threshold());
    f.fast_forward(deadline() + delay());
    assert_eq!(0, f.delegate.create_count.get());
    assert!(!f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(
        TakeResult::NoSpareSkippedMemoryPressure,
        f.p().take().result
    );
}

#[test]
fn runs_above_skip_memory_limit() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    // Moderate pressure is above the critical skip limit, so the refill runs.
    f.memory
        .notify_update_memory_limit(MemoryLimit::moderate_pressure_threshold());
    f.fast_forward(deadline() + delay());
    assert_eq!(1, f.delegate.create_count.get());
    assert!(f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
}

#[test]
fn keeps_spare_without_evict_limit() {
    let f = Fixture::new();
    assert!(f.p().is_passive());
    f.refill();
    f.apply_memory_pressure(MemoryLimit::critical_pressure_threshold());
    assert!(f.p().has_spare());
}

#[test]
fn drops_spare_at_evict_limit() {
    let mut f = Fixture::new();
    f.create_prerenderer(Some(MemoryLimit::critical_pressure_threshold()));
    assert!(!f.p().is_passive());
    f.refill();
    let spare = f.p().spare_for_testing().expect("a spare");

    // Moderate pressure is above the evict limit, so the spare stays.
    f.apply_memory_pressure(MemoryLimit::moderate_pressure_threshold());
    assert!(f.p().has_spare());

    f.apply_memory_pressure(MemoryLimit::critical_pressure_threshold());
    assert!(!f.p().has_spare());
    assert_eq!(0, spare.strong_count());
    assert_eq!(
        TakeResult::NoSpareEvictedMemoryPressure,
        f.p().take().result
    );
}

#[test]
fn skips_refill_at_evict_limit() {
    // Moderate pressure is at the evict limit but above the critical skip limit.
    let mut f = Fixture::new();
    f.create_prerenderer(Some(MemoryLimit::moderate_pressure_threshold()));
    f.p().schedule_refill(None);
    // ReleaseMemory without a spare must not overwrite the pending refill reason.
    f.apply_memory_pressure(MemoryLimit::moderate_pressure_threshold());
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForPaint,
        f.p().take().result
    );
    f.fast_forward(deadline() + delay());
    assert_eq!(0, f.delegate.create_count.get());
    assert!(!f.p().has_spare());
    assert!(!f.p().is_refill_pending_for_testing());
    assert_eq!(
        TakeResult::NoSpareSkippedMemoryPressure,
        f.p().take().result
    );

    // ReleaseMemory without a spare must not overwrite the skipped reason either.
    f.memory.notify_release_memory();
    assert_eq!(
        TakeResult::NoSpareSkippedMemoryPressure,
        f.p().take().result
    );
}

#[test]
fn build_spare_now_under_pressure_keeps_pending_refill_reason() {
    let f = Fixture::new();
    f.p().schedule_refill(None);
    f.memory
        .notify_update_memory_limit(MemoryLimit::critical_pressure_threshold());
    f.p().build_spare_now();
    assert!(f.p().is_refill_pending_for_testing());
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForPaint,
        f.p().take().result
    );

    f.fast_forward(deadline());
    f.p().build_spare_now();
    assert!(f.p().is_refill_pending_for_testing());
    assert_eq!(
        TakeResult::NoSpareRefillWaitingForDelay,
        f.p().take().result
    );
}
