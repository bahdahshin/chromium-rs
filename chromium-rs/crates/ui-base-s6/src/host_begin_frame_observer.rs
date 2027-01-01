// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::HostBeginFrameObserver`: receives the begin frames of the viz host and
//! passes them to the simple observers of the host, and delays a late frame
//! by one task so that the frames that arrive meanwhile are coalesced into it.
//! Port of `ui/compositor/host_begin_frame_observer.{h,cc}`.
//!
//! The C++ class is a `viz::mojom::BeginFrameObserver` bound to a mojo pipe.
//! chromium-mojom has no such interface yet, so it is the trait
//! [`BeginFrameObserverInterface`] here. The pipe is made with
//! `chromium_mojom::bindings::pipe`, and the receiver is kept by the observer.
//!
//! Times are read from the [`TaskQueue`] that the observer is given, which is
//! its clock, as the C++ reads `base::TimeTicks::Now()` with the task runner
//! under a mock clock. Tracing is not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver};
use components_viz_s2::begin_frame_args::{BeginFrameArgs, BeginFrameArgsType};

/// `HostBeginFrameObserver::SimpleBeginFrameObserver`: gets the begin frames.
pub trait SimpleBeginFrameObserver {
    /// Called with the frame time and interval of a begin frame. The last
    /// argument is set if more than one begin frame were coalesced: it is the
    /// frame time of the first of them.
    fn on_begin_frame(
        &self,
        frame_begin_time: TimeTicks,
        frame_interval: TimeDelta,
        first_coalesced_frame_begin_time: Option<TimeTicks>,
    );

    /// Called when the begin frame source shuts down.
    fn on_begin_frame_source_shutting_down(&self);
}

/// `HostBeginFrameObserver::SimpleBeginFrameObserverList`.
pub type SimpleBeginFrameObserverList = ObserverList<dyn SimpleBeginFrameObserver>;

/// The interface of `viz::mojom::BeginFrameObserver`, which the remote side
/// calls. Implemented by the observer itself through a receiver target.
pub trait BeginFrameObserverInterface {
    /// `OnStandaloneBeginFrame`: a begin frame from the source.
    fn on_standalone_begin_frame(&self, args: &BeginFrameArgs);
}

/// The state of the coalescing of late frames.
#[derive(Default)]
struct CoalesceState {
    pending_coalesce_callback: bool,
    first_coalesced_begin_frame_time: Option<TimeTicks>,
    begin_frame_args: BeginFrameArgs,
}

/// The shared part of the observer. A posted task and the receiver target
/// hold a `Weak` reference to it.
struct Inner {
    simple_begin_frame_observers: Rc<SimpleBeginFrameObserverList>,
    task_queue: TaskQueue,
    state: RefCell<CoalesceState>,
    receiver: RefCell<Option<Receiver<dyn BeginFrameObserverInterface>>>,
}

/// Passes the calls of the receiver on to the [`Inner`] of the observer.
struct ReceiverTarget(Weak<Inner>);

impl BeginFrameObserverInterface for ReceiverTarget {
    fn on_standalone_begin_frame(&self, args: &BeginFrameArgs) {
        if let Some(inner) = self.0.upgrade() {
            inner.on_standalone_begin_frame(args);
        }
    }
}

impl Inner {
    /// `OnStandaloneBeginFrame`.
    fn on_standalone_begin_frame(self: &Rc<Self>, args: &BeginFrameArgs) {
        if args.r#type == BeginFrameArgsType::Missed {
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            if state.pending_coalesce_callback {
                if state.first_coalesced_begin_frame_time.is_none() {
                    state.first_coalesced_begin_frame_time =
                        Some(state.begin_frame_args.frame_time);
                }
                state.begin_frame_args = args.clone();
                return;
            }
            let now = self.task_queue.now_ticks();
            if (now - args.frame_time) > args.interval {
                state.begin_frame_args = args.clone();
                state.pending_coalesce_callback = true;
                assert!(state.first_coalesced_begin_frame_time.is_none());
                // The borrow ends here, before the task is posted.
            } else {
                drop(state);
                self.call_observers(args, None);
                return;
            }
        }
        let weak = Rc::downgrade(self);
        self.task_queue
            .post_delayed(TimeDelta::from_micros(1), move || {
                if let Some(inner) = weak.upgrade() {
                    inner.coalesced_begin_frame();
                }
            });
    }

    /// `CoalescedBeginFrame`: runs the observers with the last frame that was
    /// coalesced.
    ///
    /// # Panics
    ///
    /// Panics if the coalesced frame is not valid.
    fn coalesced_begin_frame(&self) {
        let (args, first_coalesced_begin_frame_time) = {
            let mut state = self.state.borrow_mut();
            assert!(state.begin_frame_args.is_valid());
            state.pending_coalesce_callback = false;
            let args = std::mem::take(&mut state.begin_frame_args);
            let first = state.first_coalesced_begin_frame_time.take();
            (args, first)
        };
        self.call_observers(&args, first_coalesced_begin_frame_time);
    }

    /// `CallObservers`. No borrow of the state is held while the observers run.
    fn call_observers(
        &self,
        args: &BeginFrameArgs,
        first_coalesced_begin_frame_time: Option<TimeTicks>,
    ) {
        self.simple_begin_frame_observers.notify(|observer| {
            observer.on_begin_frame(
                args.frame_time,
                args.interval,
                first_coalesced_begin_frame_time,
            );
        });
    }
}

/// `ui::HostBeginFrameObserver`.
pub struct HostBeginFrameObserver {
    inner: Rc<Inner>,
}

impl HostBeginFrameObserver {
    /// Makes an observer that passes frames to `observers`, and uses
    /// `task_queue` for its delayed tasks and its clock.
    pub fn new(observers: Rc<SimpleBeginFrameObserverList>, task_queue: TaskQueue) -> Self {
        Self {
            inner: Rc::new(Inner {
                simple_begin_frame_observers: observers,
                task_queue,
                state: RefCell::new(CoalesceState::default()),
                receiver: RefCell::new(None),
            }),
        }
    }

    /// `OnStandaloneBeginFrame`: a begin frame from the source. Frames that
    /// are too late are coalesced, and the others are passed on at once.
    pub fn on_standalone_begin_frame(&self, args: &BeginFrameArgs) {
        self.inner.on_standalone_begin_frame(args);
    }

    /// `GetBoundRemote`: binds the receiver of this observer to a new pipe and
    /// returns the remote end for the other side.
    ///
    /// # Panics
    ///
    /// Panics if the receiver is already bound, because the observer keeps
    /// one receiver.
    pub fn get_bound_remote(&self) -> PendingRemote<dyn BeginFrameObserverInterface> {
        let (remote, pending_receiver) =
            pipe::<dyn BeginFrameObserverInterface>(&self.inner.task_queue);
        let target: Rc<dyn BeginFrameObserverInterface> =
            Rc::new(ReceiverTarget(Rc::downgrade(&self.inner)));
        let receiver = pending_receiver.bind(target);
        let mut slot = self.inner.receiver.borrow_mut();
        assert!(slot.is_none(), "the receiver is already bound");
        *slot = Some(receiver);
        remote
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VSYNC_INTERVAL: TimeDelta = TimeDelta::from_millis(16);

    /// One call that the test observer received, or a checkpoint of the test.
    #[derive(Debug, PartialEq)]
    enum Event {
        Checkpoint(&'static str),
        BeginFrame(TimeTicks, TimeDelta, Option<TimeTicks>),
    }

    struct MockSimpleBeginFrameObserver {
        log: Rc<RefCell<Vec<Event>>>,
    }

    impl SimpleBeginFrameObserver for MockSimpleBeginFrameObserver {
        fn on_begin_frame(
            &self,
            frame_begin_time: TimeTicks,
            frame_interval: TimeDelta,
            first_coalesced_frame_begin_time: Option<TimeTicks>,
        ) {
            self.log.borrow_mut().push(Event::BeginFrame(
                frame_begin_time,
                frame_interval,
                first_coalesced_frame_begin_time,
            ));
        }

        fn on_begin_frame_source_shutting_down(&self) {
            panic!("unexpected OnBeginFrameSourceShuttingDown");
        }
    }

    fn create_begin_frame_args(frame_time: TimeTicks) -> BeginFrameArgs {
        BeginFrameArgs::create(
            "",
            0,
            BeginFrameArgs::K_STARTING_FRAME_NUMBER,
            frame_time,
            TimeTicks::MAX,
            VSYNC_INTERVAL,
            BeginFrameArgsType::Normal,
            TimeDelta::ZERO,
        )
    }

    /// The test fixture: a task queue with a mock clock, an observer list
    /// with one mock observer, and the host observer.
    struct Fixture {
        log: Rc<RefCell<Vec<Event>>>,
        task_queue: TaskQueue,
        // Kept alive: the observer list holds it weakly.
        _mock: Rc<dyn SimpleBeginFrameObserver>,
        host: HostBeginFrameObserver,
    }

    impl Fixture {
        fn new() -> Self {
            let log = Rc::new(RefCell::new(Vec::new()));
            let mock: Rc<dyn SimpleBeginFrameObserver> = Rc::new(MockSimpleBeginFrameObserver {
                log: Rc::clone(&log),
            });
            let observers = Rc::new(SimpleBeginFrameObserverList::default());
            observers.add(&mock);
            let task_queue = TaskQueue::default();
            let host = HostBeginFrameObserver::new(observers, task_queue.clone());
            Self {
                log,
                task_queue,
                _mock: mock,
                host,
            }
        }

        fn checkpoint(&self, name: &'static str) {
            self.log.borrow_mut().push(Event::Checkpoint(name));
        }

        fn events(&self) -> Vec<Event> {
            std::mem::take(&mut *self.log.borrow_mut())
        }
    }

    #[test]
    fn missed_frame() {
        let fixture = Fixture::new();
        let frame_time = fixture.task_queue.now_ticks() - TimeDelta::from_millis(15);
        let mut args = create_begin_frame_args(frame_time);
        args.r#type = BeginFrameArgsType::Missed;
        fixture.host.on_standalone_begin_frame(&args);
        assert_eq!(fixture.events(), vec![]);
    }

    #[test]
    fn frame_younger_than_vsync_interval() {
        let fixture = Fixture::new();
        let fast_forward_duration = TimeDelta::from_millis(100);
        let frame_time1 = fixture.task_queue.now_ticks() - TimeDelta::from_millis(15);
        let args1 = create_begin_frame_args(frame_time1);
        let frame_time2 = frame_time1 + fast_forward_duration;
        let args2 = create_begin_frame_args(frame_time2);

        fixture.checkpoint("START:frame1");
        fixture.host.on_standalone_begin_frame(&args1);
        fixture.checkpoint("END:frame1");
        // Check that the behavior repeats.
        fixture.task_queue.fast_forward_by(fast_forward_duration);
        fixture.checkpoint("START:frame2");
        fixture.host.on_standalone_begin_frame(&args2);
        fixture.checkpoint("END:frame2");

        assert_eq!(
            fixture.events(),
            vec![
                Event::Checkpoint("START:frame1"),
                Event::BeginFrame(frame_time1, VSYNC_INTERVAL, None),
                Event::Checkpoint("END:frame1"),
                Event::Checkpoint("START:frame2"),
                Event::BeginFrame(frame_time2, VSYNC_INTERVAL, None),
                Event::Checkpoint("END:frame2"),
            ]
        );
    }

    #[test]
    fn frame_older_than_vsync_interval() {
        let fixture = Fixture::new();
        let fast_forward_duration = TimeDelta::from_millis(100);
        let start_time = fixture.task_queue.now_ticks();
        let frame_time1 = start_time - TimeDelta::from_millis(17);
        let args1 = create_begin_frame_args(frame_time1);
        let frame_time2 = start_time + fast_forward_duration - TimeDelta::from_millis(15);
        let args2 = create_begin_frame_args(frame_time2);

        fixture.checkpoint("START:frame1");
        fixture.host.on_standalone_begin_frame(&args1);
        fixture.checkpoint("END:frame1");
        fixture.checkpoint("START:flush");
        fixture.task_queue.fast_forward_by(fast_forward_duration);
        fixture.checkpoint("END:flush");
        // Check that things go back to normal afterwards.
        fixture.checkpoint("START:frame2");
        fixture.host.on_standalone_begin_frame(&args2);
        fixture.checkpoint("END:frame2");

        assert_eq!(
            fixture.events(),
            vec![
                Event::Checkpoint("START:frame1"),
                Event::Checkpoint("END:frame1"),
                Event::Checkpoint("START:flush"),
                Event::BeginFrame(frame_time1, VSYNC_INTERVAL, None),
                Event::Checkpoint("END:flush"),
                Event::Checkpoint("START:frame2"),
                Event::BeginFrame(frame_time2, VSYNC_INTERVAL, None),
                Event::Checkpoint("END:frame2"),
            ]
        );
    }

    #[test]
    fn frame_older_than_vsync_interval_followed_by_more_frames() {
        let fixture = Fixture::new();
        let fast_forward_duration = TimeDelta::from_millis(100);
        let start_time = fixture.task_queue.now_ticks();
        let frame_time1 = start_time - TimeDelta::from_millis(17);
        let frame_time2 = start_time - TimeDelta::from_millis(15);
        let frame_time3 = start_time - TimeDelta::from_millis(13);
        let frame_time4 = start_time + fast_forward_duration - TimeDelta::from_millis(15);
        let args1 = create_begin_frame_args(frame_time1);
        let args2 = create_begin_frame_args(frame_time2);
        let args3 = create_begin_frame_args(frame_time3);
        let args4 = create_begin_frame_args(frame_time4);

        fixture.checkpoint("START:frames1-3");
        fixture.host.on_standalone_begin_frame(&args1);
        fixture.host.on_standalone_begin_frame(&args2);
        fixture.host.on_standalone_begin_frame(&args3);
        fixture.checkpoint("END:frames1-3");
        fixture.checkpoint("START:flush");
        fixture.task_queue.fast_forward_by(fast_forward_duration);
        fixture.checkpoint("END:flush");
        // Check that things go back to normal afterwards.
        fixture.checkpoint("START:frame4");
        fixture.host.on_standalone_begin_frame(&args4);
        fixture.checkpoint("END:frame4");

        assert_eq!(
            fixture.events(),
            vec![
                Event::Checkpoint("START:frames1-3"),
                Event::Checkpoint("END:frames1-3"),
                Event::Checkpoint("START:flush"),
                Event::BeginFrame(frame_time3, VSYNC_INTERVAL, Some(frame_time1)),
                Event::Checkpoint("END:flush"),
                Event::Checkpoint("START:frame4"),
                Event::BeginFrame(frame_time4, VSYNC_INTERVAL, None),
                Event::Checkpoint("END:frame4"),
            ]
        );
    }

    #[test]
    fn get_bound_remote() {
        let fixture = Fixture::new();
        let remote = fixture.host.get_bound_remote();
        drop(remote);
    }
}
