// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/top_chrome/webui_contents_prerenderer.h`
//! and `.cc`.
//!
//! The prerenderer holds one spare WebUI WebContents for the next consumer to
//! take, and builds a new one after each take. The WebContents, the delegate,
//! the timers and the memory coordinator are traits of this crate, and the
//! caller passes them in. The C++ timer task runner is the `runner` argument,
//! which the caller sets to the BEST_EFFORT UI thread queue.
//!
//! A WebContents is an `Rc<dyn PrerenderContents>`. The prerenderer keeps a
//! `Weak` to the contents it watches, and its paint observer is a `Weak` too,
//! so no reference cycle is made.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::{TimeDelta, TimeTicks};

use crate::memory_coordinator::{
    MemoryConsumer, MemoryConsumerRegistration, MemoryConsumerRegistry, MemoryConsumerTraits,
    MemoryLimit,
};
use crate::task_runner::TaskRunner;

/// The calls that the prerenderer makes to a WebContents: `GetCrashedStatus()`,
/// `CompletedFirstVisuallyNonEmptyPaint()` and the `WebContentsObserver` that
/// `Observe()` attaches. The WebContents are in another slice, so this is a
/// trait.
pub trait PrerenderContents {
    /// Returns true if `GetCrashedStatus()` is not
    /// `base::TERMINATION_STATUS_STILL_RUNNING`, that is, the renderer of the
    /// WebContents has exited.
    fn has_crashed(&self) -> bool;

    /// `CompletedFirstVisuallyNonEmptyPaint()`.
    fn completed_first_visually_non_empty_paint(&self) -> bool;

    /// `WebContentsObserver::Observe()`: the WebContents reports its first
    /// visually non-empty paint to `observer`. `None` stops the reports. A
    /// WebContents reports to one observer at a time in this trait.
    fn set_paint_observer(&self, observer: Option<Weak<dyn PaintObserver>>);
}

/// `WebContentsObserver::DidFirstVisuallyNonEmptyPaint()`.
pub trait PaintObserver {
    /// Called by the WebContents when its first visually non-empty paint is done.
    fn did_first_visually_non_empty_paint(&self);
}

/// `WebUIContentsPrerenderer::Delegate`.
pub trait Delegate {
    /// Builds a new spare. Returns `None` to skip this refill.
    fn create_spare(&self) -> Option<Rc<dyn PrerenderContents>>;

    /// Returns whether what `spare` read when it navigated is still current.
    /// Only called for a spare whose renderer still runs and that has not
    /// painted yet.
    fn is_spare_current(&self, spare: &dyn PrerenderContents) -> bool;
}

/// `WebUIContentsPrerenderer::Params`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// Upper bound on how long a refill waits for the watched contents to paint
    /// before starting `delay` anyway.
    pub paint_deadline: TimeDelta,
    /// How long to wait after the paint or the paint deadline.
    pub delay: TimeDelta,
    /// The memory limit at or below which the refill is skipped.
    pub skip_memory_limit: MemoryLimit,
    /// The memory limit at or below which the spare is dropped and the refill
    /// is skipped, or `None` to keep the spare under any memory pressure.
    pub evict_memory_limit: Option<MemoryLimit>,
    /// The name under which the prerenderer registers as a memory consumer.
    pub consumer_name: &'static str,
}

/// `WebUIContentsPrerenderer::TakeResult`. The values are persisted to logs, so
/// they are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeResult {
    /// The consumer took the spare.
    Adopted = 0,
    /// The spare was dropped because what it read when it navigated has changed
    /// since.
    DroppedStale = 1,
    /// The spare was dropped because its renderer is gone.
    DroppedCrashed = 2,
    /// The spare was dropped because it already completed its first visually
    /// non-empty paint.
    DroppedAlreadyPainted = 3,
    /// No spare has been built yet, or the previous spare was taken without
    /// scheduling a refill.
    NoSpareNotScheduled = 4,
    /// The spare and any pending refill were cleared by `Reset()`.
    NoSpareReset = 5,
    /// A refill is waiting for the watched WebContents to paint or for the
    /// paint deadline.
    NoSpareRefillWaitingForPaint = 6,
    /// A refill is waiting for the post-paint `delay` to elapse.
    NoSpareRefillWaitingForDelay = 7,
    /// The post-paint `delay` has elapsed, but the refill task has not run yet.
    NoSpareRefillQueued = 8,
    /// The last refill was skipped due to memory pressure.
    NoSpareSkippedMemoryPressure = 9,
    /// The existing spare was dropped by `OnReleaseMemory()`.
    NoSpareEvictedMemoryPressure = 10,
    /// The last refill got null from `Delegate::CreateSpare()`.
    NoSpareCreateReturnedNull = 11,
}

impl TakeResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoSpareCreateReturnedNull;
}

/// `WebUIContentsPrerenderer::TakeOutcome`.
pub struct TakeOutcome {
    /// The spare, or `None` if there was none or it was dropped.
    pub contents: Option<Rc<dyn PrerenderContents>>,
    pub result: TakeResult,
}

/// Why `spare` is empty when no refill timer is running. Only read by `Take()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdleReason {
    NotScheduled,
    Reset,
    SkippedMemoryPressure,
    EvictedMemoryPressure,
    CreateReturnedNull,
}

/// The running timer: its handle in the runner, and when it is due.
struct Timer {
    handle: u64,
    desired_run_time: TimeTicks,
}

struct State {
    delegate: Rc<dyn Delegate>,
    runner: Rc<dyn TaskRunner>,
    memory: Rc<dyn MemoryConsumerRegistry>,
    params: Params,
    spare: Option<Rc<dyn PrerenderContents>>,
    idle_reason: IdleReason,
    timer: Option<Timer>,
    /// True after `ScheduleRefill(None)` until `ObservePendingRefill()`
    /// attaches a WebContents, the paint deadline starts the delay, or the
    /// refill is cancelled.
    awaiting_refill_contents: bool,
    /// True while the timer runs the post-paint delay rather than the paint
    /// deadline. Only read when the timer runs.
    waiting_for_delay: bool,
    /// The WebContents that this object observes, as a `Weak`.
    observed: Option<Weak<dyn PrerenderContents>>,
    /// The paint observer that the observed WebContents calls.
    paint_link: Rc<PaintLink>,
}

/// The `WebContentsObserver` part: the WebContents calls this on its first
/// paint. It holds the state weakly, so the WebContents does not keep the
/// prerenderer alive.
struct PaintLink(Weak<RefCell<State>>);

impl PaintObserver for PaintLink {
    fn did_first_visually_non_empty_paint(&self) {
        if let Some(state) = self.0.upgrade() {
            start_delay(&state);
        }
    }
}

/// The `base::MemoryConsumer` part. The registry holds it weakly, and the
/// prerenderer keeps it alive.
struct ConsumerLink(Weak<RefCell<State>>);

impl MemoryConsumer for ConsumerLink {
    fn is_passive(&self) -> bool {
        self.0
            .upgrade()
            .is_none_or(|state| state.borrow().params.evict_memory_limit.is_none())
    }

    fn on_release_memory(&self) {
        if let Some(state) = self.0.upgrade() {
            release_memory(&state);
        }
    }

    fn on_update_memory_limit(&self) {
        // The limit is read when needed, in `release_memory()` and `refill()`.
    }
}

/// Holds one spare WebUI WebContents, and builds a new one after each take.
///
/// After a take, the refill waits for the taken WebContents to complete its
/// first visually non-empty paint (or immediately if already painted), or for
/// the paint deadline, and then for a delay. Destroying the watched WebContents
/// before it paints does not cancel the refill: the prerenderer waits for the
/// rest of the paint deadline.
///
/// With `Params::evict_memory_limit`, the prerenderer also drops the spare
/// whenever it is asked to release memory at or below that limit, and skips
/// refills there too.
pub struct WebUIContentsPrerenderer {
    /// Dropped first, so that the registry stops calling the consumer.
    _registration: MemoryConsumerRegistration,
    _consumer: Rc<ConsumerLink>,
    state: Rc<RefCell<State>>,
}

impl WebUIContentsPrerenderer {
    /// `WebUIContentsPrerenderer(delegate, params)`. The C++ constructor uses
    /// the global memory consumer registry and the UI thread task runner. Here
    /// the caller passes both: `memory` is the registry of the process, and
    /// `runner` runs the refill timers. The delegate is kept alive by the
    /// prerenderer.
    pub fn new(
        delegate: Rc<dyn Delegate>,
        params: Params,
        runner: Rc<dyn TaskRunner>,
        memory: Rc<dyn MemoryConsumerRegistry>,
    ) -> Self {
        let state = Rc::new_cyclic(|weak| {
            RefCell::new(State {
                delegate,
                runner,
                memory: memory.clone(),
                params,
                spare: None,
                idle_reason: IdleReason::NotScheduled,
                timer: None,
                awaiting_refill_contents: false,
                waiting_for_delay: false,
                observed: None,
                paint_link: Rc::new(PaintLink(weak.clone())),
            })
        });
        let consumer = Rc::new(ConsumerLink(Rc::downgrade(&state)));
        let traits = if params.evict_memory_limit.is_some() {
            MemoryConsumerTraits::EVICTING
        } else {
            MemoryConsumerTraits::PASSIVE
        };
        let weak_consumer = Rc::downgrade(&consumer) as Weak<dyn MemoryConsumer>;
        let registration =
            MemoryConsumerRegistration::new(memory, params.consumer_name, traits, weak_consumer);
        Self {
            _registration: registration,
            _consumer: consumer,
            state,
        }
    }

    /// `Take()`: takes the spare if it can be adopted. A dropped spare is
    /// destroyed before this returns. Does not schedule a refill.
    pub fn take(&self) -> TakeOutcome {
        take(&self.state)
    }

    /// `ScheduleRefill(taken_contents)`: builds the next spare after
    /// `taken_contents` paints. A `None` `taken_contents` (the consumer will
    /// build its own WebContents) waits for the paint deadline unless
    /// [`WebUIContentsPrerenderer::observe_pending_refill`] later attaches it.
    /// Replaces any refill that is already pending.
    pub fn schedule_refill(&self, taken_contents: Option<&Rc<dyn PrerenderContents>>) {
        schedule_refill(&self.state, taken_contents);
    }

    /// `ObservePendingRefill(contents)`: attaches an inline-built `contents` to
    /// a pending refill that was scheduled with `None`, so the refill advances
    /// on its first paint. No-op if `contents` is `None` or no unwatched refill
    /// is awaiting a WebContents.
    pub fn observe_pending_refill(&self, contents: Option<&Rc<dyn PrerenderContents>>) {
        observe_pending_refill(&self.state, contents);
    }

    /// `BuildSpareNow()`: builds a spare now, as a refill would, unless one
    /// exists. Cancels any pending refill if a spare exists afterward.
    pub fn build_spare_now(&self) {
        if !self.has_spare() {
            refill(&self.state);
        }
        if self.has_spare() {
            cancel_refill(&self.state);
        }
    }

    /// `Reset()`: drops the spare and any pending refill.
    pub fn reset(&self) {
        cancel_refill(&self.state);
        let removed = {
            let mut state = self.state.borrow_mut();
            state.idle_reason = IdleReason::Reset;
            state.spare.take()
        };
        drop(removed);
    }

    /// `has_spare()`: whether a spare is waiting to be taken. It may still be
    /// dropped when taken.
    pub fn has_spare(&self) -> bool {
        self.state.borrow().spare.is_some()
    }

    /// `spare_for_testing()`: the spare, as a `Weak`, so that a test can see
    /// when it is destroyed without keeping it alive.
    pub fn spare_for_testing(&self) -> Option<Weak<dyn PrerenderContents>> {
        self.state.borrow().spare.as_ref().map(Rc::downgrade)
    }

    /// `is_refill_pending_for_testing()`: whether the refill timer runs.
    pub fn is_refill_pending_for_testing(&self) -> bool {
        self.state.borrow().timer.is_some()
    }

    /// `set_paint_deadline_for_testing(deadline)`: overrides the paint deadline
    /// for later `schedule_refill()` calls.
    pub fn set_paint_deadline_for_testing(&self, deadline: TimeDelta) {
        self.state.borrow_mut().params.paint_deadline = deadline;
    }

    /// `web_contents()`: the WebContents that this object observes, if any.
    pub fn web_contents(&self) -> Option<Rc<dyn PrerenderContents>> {
        self.state
            .borrow()
            .observed
            .as_ref()
            .and_then(Weak::upgrade)
    }

    /// `DidFirstVisuallyNonEmptyPaint()`: the observed WebContents painted.
    pub fn did_first_visually_non_empty_paint(&self) {
        start_delay(&self.state);
    }

    /// `IsPassive()`: without `Params::evict_memory_limit`, the prerenderer
    /// only reads the memory limit before each refill.
    pub fn is_passive(&self) -> bool {
        self.state.borrow().params.evict_memory_limit.is_none()
    }
}

impl Drop for WebUIContentsPrerenderer {
    /// `~WebUIContentsPrerenderer()`: stops observing and the timer, then drops
    /// the spare, as the C++ destructors of the members do.
    fn drop(&mut self) {
        observe(&self.state, None);
        stop_timer(&self.state);
        let spare = self.state.borrow_mut().spare.take();
        drop(spare);
    }
}

/// `WebContentsObserver::Observe(contents)`: stops observing the current
/// WebContents and starts observing `contents`. Does nothing when they are the
/// same.
fn observe(state: &Rc<RefCell<State>>, contents: Option<Weak<dyn PrerenderContents>>) {
    let (old, link) = {
        let mut state = state.borrow_mut();
        let same = match (&state.observed, &contents) {
            (None, None) => true,
            (Some(current), Some(new)) => Weak::ptr_eq(current, new),
            _ => false,
        };
        if same {
            return;
        }
        let old = state.observed.take();
        state.observed = contents.clone();
        (old, state.paint_link.clone())
    };
    // The calls into the WebContents are made outside the borrow, as they
    // may call back.
    if let Some(old) = old.and_then(|old| old.upgrade()) {
        old.set_paint_observer(None);
    }
    if let Some(new) = contents.and_then(|new| new.upgrade()) {
        new.set_paint_observer(Some(Rc::downgrade(&link) as Weak<dyn PaintObserver>));
    }
}

/// Starts the refill timer for `delay`. Stops the running one first, as
/// `base::OneShotTimer::Start()` does. When it fires, `fire` runs.
fn start_timer(state: &Rc<RefCell<State>>, delay: TimeDelta, fire: fn(&Rc<RefCell<State>>)) {
    stop_timer(state);
    let runner = state.borrow().runner.clone();
    let weak = Rc::downgrade(state);
    let handle = runner.post_delayed(
        delay,
        Box::new(move || {
            let Some(state) = weak.upgrade() else {
                return;
            };
            state.borrow_mut().timer = None;
            fire(&state);
        }),
    );
    let desired_run_time = runner.now_ticks() + delay;
    state.borrow_mut().timer = Some(Timer {
        handle,
        desired_run_time,
    });
}

/// `base::OneShotTimer::Stop()`.
fn stop_timer(state: &Rc<RefCell<State>>) {
    let (runner, timer) = {
        let mut state = state.borrow_mut();
        (state.runner.clone(), state.timer.take())
    };
    if let Some(timer) = timer {
        runner.cancel(timer.handle);
    }
}

/// `StartDelay()`: starts the post-paint delay.
fn start_delay(state: &Rc<RefCell<State>>) {
    {
        let mut state = state.borrow_mut();
        state.awaiting_refill_contents = false;
        state.waiting_for_delay = true;
    }
    observe(state, None);
    let delay = state.borrow().params.delay;
    start_timer(state, delay, refill);
}

/// `Refill()`: builds a spare, unless the memory limit skips it.
fn refill(state: &Rc<RefCell<State>>) {
    let (skip, delegate) = {
        let state = state.borrow();
        // The evict limit also skips the refill, since it would drop the new spare.
        let limit = state.memory.memory_limit();
        let skip = limit <= state.params.skip_memory_limit
            || state
                .params
                .evict_memory_limit
                .is_some_and(|evict| limit <= evict);
        (skip, state.delegate.clone())
    };
    if skip {
        state.borrow_mut().idle_reason = IdleReason::SkippedMemoryPressure;
        return;
    }
    // The delegate is called outside the borrow.
    match delegate.create_spare() {
        Some(spare) => {
            let replaced = state.borrow_mut().spare.replace(spare);
            drop(replaced);
        }
        None => {
            state.borrow_mut().idle_reason = IdleReason::CreateReturnedNull;
        }
    }
}

/// `CancelRefill()`: stops the refill and observing.
fn cancel_refill(state: &Rc<RefCell<State>>) {
    {
        let mut state = state.borrow_mut();
        state.awaiting_refill_contents = false;
        state.waiting_for_delay = false;
    }
    observe(state, None);
    stop_timer(state);
}

/// `Take()`.
fn take(state: &Rc<RefCell<State>>) -> TakeOutcome {
    let (spare, delegate) = {
        let state = state.borrow();
        let Some(spare) = state.spare.clone() else {
            let result = idle_result(&state);
            return TakeOutcome {
                contents: None,
                result,
            };
        };
        (spare, state.delegate.clone())
    };
    // A consumer observes its WebContents' renderer only after taking it, so
    // it would not recover a spare whose renderer exited before, for any reason.
    let result = if spare.has_crashed() {
        TakeResult::DroppedCrashed
    } else if spare.completed_first_visually_non_empty_paint() {
        // First-paint notifications are one-shot, so a consumer that waits for
        // the spare's first paint would never see it.
        TakeResult::DroppedAlreadyPainted
    } else if !delegate.is_spare_current(&*spare) {
        TakeResult::DroppedStale
    } else {
        TakeResult::Adopted
    };
    let removed = {
        let mut state = state.borrow_mut();
        state.idle_reason = IdleReason::NotScheduled;
        state.spare.take()
    };
    drop(spare);
    if result == TakeResult::Adopted {
        return TakeOutcome {
            contents: removed,
            result,
        };
    }
    drop(removed);
    TakeOutcome {
        contents: None,
        result,
    }
}

/// The result of `Take()` when there is no spare.
fn idle_result(state: &State) -> TakeResult {
    if let Some(timer) = &state.timer {
        if !state.waiting_for_delay {
            return TakeResult::NoSpareRefillWaitingForPaint;
        }
        return if state.runner.now_ticks() >= timer.desired_run_time {
            TakeResult::NoSpareRefillQueued
        } else {
            TakeResult::NoSpareRefillWaitingForDelay
        };
    }
    match state.idle_reason {
        IdleReason::NotScheduled => TakeResult::NoSpareNotScheduled,
        IdleReason::Reset => TakeResult::NoSpareReset,
        IdleReason::SkippedMemoryPressure => TakeResult::NoSpareSkippedMemoryPressure,
        IdleReason::EvictedMemoryPressure => TakeResult::NoSpareEvictedMemoryPressure,
        IdleReason::CreateReturnedNull => TakeResult::NoSpareCreateReturnedNull,
    }
}

/// `ScheduleRefill(taken_contents)`.
fn schedule_refill(state: &Rc<RefCell<State>>, taken: Option<&Rc<dyn PrerenderContents>>) {
    cancel_refill(state);
    observe(state, taken.map(Rc::downgrade));

    if let Some(taken) = taken {
        if taken.completed_first_visually_non_empty_paint() {
            start_delay(state);
            return;
        }
    }

    state.borrow_mut().awaiting_refill_contents = taken.is_none();
    let deadline = state.borrow().params.paint_deadline;
    start_timer(state, deadline, start_delay);
}

/// `ObservePendingRefill(contents)`.
fn observe_pending_refill(
    state: &Rc<RefCell<State>>,
    contents: Option<&Rc<dyn PrerenderContents>>,
) {
    let Some(contents) = contents else {
        return;
    };
    {
        let mut state = state.borrow_mut();
        if !state.awaiting_refill_contents {
            return;
        }
        state.awaiting_refill_contents = false;
    }
    if contents.completed_first_visually_non_empty_paint() {
        start_delay(state);
        return;
    }
    // The paint deadline timer keeps running as the fallback.
    observe(state, Some(Rc::downgrade(contents)));
}

/// `OnReleaseMemory()`: drops the spare at or below the evict limit.
fn release_memory(state: &Rc<RefCell<State>>) {
    let removed = {
        let mut state = state.borrow_mut();
        let over_evict_limit = state
            .params
            .evict_memory_limit
            .is_some_and(|evict| state.memory.memory_limit() <= evict);
        if state.spare.is_some() && over_evict_limit {
            state.idle_reason = IdleReason::EvictedMemoryPressure;
            state.spare.take()
        } else {
            None
        }
    };
    drop(removed);
}

#[cfg(test)]
mod tests;
