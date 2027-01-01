// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/app/playback_status_reporter.h` and `.cc`.
//!
//! The C++ timer is a `base::RepeatingTimer` on the current sequence. Here the
//! timer is a task that re-posts itself on a [`TaskQueue`], and its
//! [`TaskId`] is kept so that it can be cancelled. The timer holds a `Weak`
//! reference to the reporter, so it does not keep the reporter alive.
//!
//! The C++ reads `kPlaybackStatusReportInterval` itself. Here the caller passes
//! the interval, for example the value of
//! `chrome_browser_s18::ttc_core_features::PLAYBACK_STATUS_REPORT_INTERVAL`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `PlaybackStatusReporter::SendReportCallback`: the playback progress so far,
/// whether playback is complete, and the generation id.
pub type SendReportCallback = Box<dyn Fn(TimeDelta, bool, i64)>;

/// `PlaybackStatusReporter::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    PlaybackStarted,
    GenerationCompleted,
    PlaybackCompletedSent,
}

/// The state that the timer and the methods share.
struct Inner {
    queue: TaskQueue,
    generation_id: i64,
    send_report_callback: SendReportCallback,
    state: Cell<State>,
    playback_progress: Cell<TimeDelta>,
    last_reported_progress: Cell<TimeDelta>,
    report_interval: TimeDelta,
    /// The next tick of the timer, if it runs.
    report_timer: RefCell<Option<TaskId>>,
}

/// `ttc::PlaybackStatusReporter`.
pub struct PlaybackStatusReporter {
    inner: Rc<Inner>,
}

impl PlaybackStatusReporter {
    /// `PlaybackStatusReporter(generation_id, send_report_callback)`, which
    /// starts the report timer with `report_interval`.
    pub fn new(
        queue: &TaskQueue,
        generation_id: i64,
        send_report_callback: SendReportCallback,
        report_interval: TimeDelta,
    ) -> Self {
        let inner = Rc::new(Inner {
            queue: queue.clone(),
            generation_id,
            send_report_callback,
            state: Cell::new(State::PlaybackStarted),
            playback_progress: Cell::new(TimeDelta::default()),
            last_reported_progress: Cell::new(TimeDelta::default()),
            report_interval,
            report_timer: RefCell::new(None),
        });
        schedule_tick(&inner);
        Self { inner }
    }

    /// `OnPlaybackProgress(played_duration, did_fully_drain_queue)`.
    pub fn on_playback_progress(&self, played_duration: TimeDelta, did_fully_drain_queue: bool) {
        let inner = &self.inner;
        if inner.state.get() == State::PlaybackCompletedSent {
            return;
        }
        inner
            .playback_progress
            .set(inner.playback_progress.get() + played_duration);
        if inner.state.get() == State::GenerationCompleted && did_fully_drain_queue {
            complete_playback(inner);
        }
    }

    /// `OnGenerationCompleted(is_playing)`.
    pub fn on_generation_completed(&self, is_playing: bool) {
        let inner = &self.inner;
        if inner.state.get() == State::PlaybackCompletedSent {
            return;
        }
        if !is_playing {
            complete_playback(inner);
            return;
        }
        inner.state.set(State::GenerationCompleted);
    }

    /// `OnInterrupted()`.
    pub fn on_interrupted(&self) {
        self.complete_if_needed();
    }

    /// `OnPlaybackError()`.
    pub fn on_playback_error(&self) {
        self.complete_if_needed();
    }

    /// `CompleteIfNeeded()`: sends a final playback completion report if one
    /// has not already been sent.
    pub fn complete_if_needed(&self) {
        if self.inner.state.get() != State::PlaybackCompletedSent {
            complete_playback(&self.inner);
        }
    }

    /// `OnPlaybackQueueCleared()`: sends a final playback completion report only
    /// if model generation has already completed for this turn.
    pub fn on_playback_queue_cleared(&self) {
        if self.inner.state.get() == State::GenerationCompleted {
            complete_playback(&self.inner);
        }
    }

    /// `generation_id()`.
    pub fn generation_id(&self) -> i64 {
        self.inner.generation_id
    }

    /// `is_playback_completed()`.
    pub fn is_playback_completed(&self) -> bool {
        self.inner.state.get() == State::PlaybackCompletedSent
    }
}

impl Drop for PlaybackStatusReporter {
    /// The timer stops when the reporter is destroyed, and no report is sent.
    fn drop(&mut self) {
        let id = self.inner.report_timer.borrow_mut().take();
        if let Some(id) = id {
            self.inner.queue.cancel(id);
        }
    }
}

/// Posts the next tick of the report timer.
fn schedule_tick(inner: &Rc<Inner>) {
    let weak: Weak<Inner> = Rc::downgrade(inner);
    let id = inner.queue.post_delayed(inner.report_interval, move || {
        if let Some(inner) = weak.upgrade() {
            // The tick is over: the timer is not running any more.
            inner.report_timer.borrow_mut().take();
            on_report_timer_fired(&inner);
        }
    });
    *inner.report_timer.borrow_mut() = Some(id);
}

/// `OnReportTimerFired()`. The timer repeats until playback is complete.
fn on_report_timer_fired(inner: &Rc<Inner>) {
    if inner.state.get() == State::PlaybackCompletedSent {
        return;
    }
    schedule_tick(inner);
    if inner.playback_progress.get() == TimeDelta::default()
        || inner.playback_progress.get() == inner.last_reported_progress.get()
    {
        return;
    }
    send_report(inner, false);
}

/// `CompletePlayback()`.
fn complete_playback(inner: &Inner) {
    assert_ne!(inner.state.get(), State::PlaybackCompletedSent);
    inner.state.set(State::PlaybackCompletedSent);
    stop_timer(inner);
    send_report(inner, true);
}

/// Stops the report timer, if it runs.
fn stop_timer(inner: &Inner) {
    let id = inner.report_timer.borrow_mut().take();
    if let Some(id) = id {
        inner.queue.cancel(id);
    }
}

/// `SendReport(playback_complete)`.
fn send_report(inner: &Inner, playback_complete: bool) {
    let progress = inner.playback_progress.get();
    inner.last_reported_progress.set(progress);
    (inner.send_report_callback)(progress, playback_complete, inner.generation_id);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chrome_browser_s18::ttc_core_features::PLAYBACK_STATUS_REPORT_INTERVAL;
    use chromium_base::feature::FeatureList;
    use chromium_base::time::TimeDelta;

    use super::*;

    /// The default of `kPlaybackStatusReportInterval`.
    const DEFAULT_INTERVAL: TimeDelta = TimeDelta::from_millis(200);

    #[derive(Debug, Clone, Copy, PartialEq)]
    struct Report {
        playback_progress: TimeDelta,
        playback_complete: bool,
        generation_id: i64,
    }

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    /// A reporter with a mock-time queue, and the reports it sends.
    struct Fixture {
        queue: TaskQueue,
        reports: Rc<RefCell<Vec<Report>>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                queue: TaskQueue::default(),
                reports: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn reporter(&self, generation_id: i64) -> PlaybackStatusReporter {
            self.reporter_with_interval(generation_id, DEFAULT_INTERVAL)
        }

        fn reporter_with_interval(
            &self,
            generation_id: i64,
            interval: TimeDelta,
        ) -> PlaybackStatusReporter {
            let reports = Rc::clone(&self.reports);
            PlaybackStatusReporter::new(
                &self.queue,
                generation_id,
                Box::new(move |playback_progress, playback_complete, generation_id| {
                    reports.borrow_mut().push(Report {
                        playback_progress,
                        playback_complete,
                        generation_id,
                    });
                }),
                interval,
            )
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.queue.fast_forward_by(delta);
        }

        fn count(&self) -> usize {
            self.reports.borrow().len()
        }

        fn report(&self, index: usize) -> Report {
            self.reports.borrow()[index]
        }
    }

    #[test]
    fn periodic_timer_reports_accumulated_progress() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(7);

        // Timer ticks before any audio has played do not emit empty reports.
        fixture.fast_forward_by(ms(200));
        assert_eq!(0, fixture.count());

        // Progress is accumulated rather than reported synchronously.
        reporter.on_playback_progress(ms(120), false);
        assert_eq!(0, fixture.count());

        fixture.fast_forward_by(ms(200));
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(120),
                playback_complete: false,
                generation_id: 7
            }
        );

        // Repeated ticks without new progress are skipped.
        fixture.fast_forward_by(ms(200));
        assert_eq!(1, fixture.count());

        reporter.on_playback_progress(ms(80), false);
        reporter.on_playback_progress(ms(50), false);
        fixture.fast_forward_by(ms(200));
        assert_eq!(2, fixture.count());
        assert_eq!(
            fixture.report(1),
            Report {
                playback_progress: ms(250),
                playback_complete: false,
                generation_id: 7
            }
        );

        reporter.on_generation_completed(false);
        assert_eq!(3, fixture.count());
        assert_eq!(
            fixture.report(2),
            Report {
                playback_progress: ms(250),
                playback_complete: true,
                generation_id: 7
            }
        );
    }

    #[test]
    fn generation_completed_while_playing_waits_for_drain() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(11);
        reporter.on_playback_progress(ms(100), false);
        reporter.on_generation_completed(true);
        assert_eq!(0, fixture.count());

        // Still playing queued audio.
        reporter.on_playback_progress(ms(100), false);
        assert_eq!(0, fixture.count());

        // Queue finishes draining; completion is reported immediately and the
        // timer stops.
        reporter.on_playback_progress(ms(50), true);
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(250),
                playback_complete: true,
                generation_id: 11
            }
        );

        // Further calls or timer ticks after completion are ignored.
        reporter.on_playback_progress(ms(50), true);
        reporter.on_interrupted();
        reporter.on_generation_completed(false);
        fixture.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(1, fixture.count());
    }

    #[test]
    fn generation_completed_when_already_drained_reports_immediately() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(15);
        reporter.on_playback_progress(ms(90), true);
        assert_eq!(0, fixture.count());

        reporter.on_generation_completed(false);
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(90),
                playback_complete: true,
                generation_id: 15
            }
        );

        fixture.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(1, fixture.count());
    }

    #[test]
    fn interrupted_reports_completion_immediately() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(21);
        reporter.on_playback_progress(ms(140), false);
        reporter.on_interrupted();
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(140),
                playback_complete: true,
                generation_id: 21
            }
        );

        reporter.on_playback_progress(ms(60), true);
        fixture.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(1, fixture.count());
    }

    #[test]
    fn playback_error_reported_completion_immediately() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(25);
        reporter.on_playback_progress(ms(150), false);
        reporter.on_playback_error();
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(150),
                playback_complete: true,
                generation_id: 25
            }
        );

        reporter.on_playback_progress(ms(60), true);
        reporter.on_generation_completed(false);
        fixture.fast_forward_by(TimeDelta::from_secs(1));
        assert_eq!(1, fixture.count());
    }

    #[test]
    fn destructor_does_not_send_report() {
        let fixture = Fixture::new();
        {
            let reporter = fixture.reporter(30);
            reporter.on_playback_progress(ms(50), false);
        }
        assert_eq!(0, fixture.count());

        {
            let reporter = fixture.reporter(31);
            reporter.on_playback_progress(ms(50), false);
            fixture.fast_forward_by(ms(200));
            assert_eq!(1, fixture.count());
            assert_eq!(
                fixture.report(0),
                Report {
                    playback_progress: ms(50),
                    playback_complete: false,
                    generation_id: 31
                }
            );
        }
        assert_eq!(1, fixture.count());
    }

    #[test]
    fn complete_if_needed_sends_completion() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(32);
        reporter.on_playback_progress(ms(70), false);
        assert_eq!(0, fixture.count());

        reporter.complete_if_needed();
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(70),
                playback_complete: true,
                generation_id: 32
            }
        );

        // Calling complete_if_needed again is a no-op.
        reporter.complete_if_needed();
        assert_eq!(1, fixture.count());
    }

    #[test]
    fn on_playback_queue_cleared_only_reports_after_generation_ends() {
        let fixture = Fixture::new();
        let reporter = fixture.reporter(33);
        reporter.on_playback_progress(ms(70), false);

        // While generation is still in progress, on_playback_queue_cleared() is
        // a no-op so that an in-progress turn is not interrupted.
        reporter.on_playback_queue_cleared();
        assert_eq!(0, fixture.count());
        assert!(!reporter.is_playback_completed());

        // Once generation completes while audio is still playing,
        // on_playback_queue_cleared() sends the final report.
        reporter.on_generation_completed(true);
        assert_eq!(0, fixture.count());
        reporter.on_playback_queue_cleared();
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(70),
                playback_complete: true,
                generation_id: 33
            }
        );
        assert!(reporter.is_playback_completed());

        // Calling on_playback_queue_cleared() again is a no-op.
        reporter.on_playback_queue_cleared();
        assert_eq!(1, fixture.count());
    }

    #[test]
    fn respects_report_interval_feature_param() {
        let mut features = FeatureList::default();
        features.set_enabled(PLAYBACK_STATUS_REPORT_INTERVAL.feature, true);
        features.set_param(
            PLAYBACK_STATUS_REPORT_INTERVAL.feature,
            PLAYBACK_STATUS_REPORT_INTERVAL.name,
            "50ms",
        );
        let interval = PLAYBACK_STATUS_REPORT_INTERVAL.get(&features);

        let fixture = Fixture::new();
        let reporter = fixture.reporter_with_interval(99, interval);
        reporter.on_playback_progress(ms(40), false);
        fixture.fast_forward_by(ms(49));
        assert_eq!(0, fixture.count());
        fixture.fast_forward_by(ms(1));
        assert_eq!(1, fixture.count());
        assert_eq!(
            fixture.report(0),
            Report {
                playback_progress: ms(40),
                playback_complete: false,
                generation_id: 99
            }
        );
        reporter.on_generation_completed(false);
    }
}
