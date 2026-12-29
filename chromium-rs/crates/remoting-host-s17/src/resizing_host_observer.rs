// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/resizing_host_observer.{h,cc}`.
//!
//! [`ResizingHostObserver`] uses a [`DesktopResizer`] to match the size of the
//! host desktop to the size of the client view, as closely as possible. When
//! it is dropped, it restores the original desktop sizes if `restore` is set.
//!
//! The C++ class keeps a `WeakPtr` to itself for its callbacks: the display
//! callback and the rate-limiting timers. Here the state is in an
//! `Rc<RefCell<Inner>>`, and the callbacks hold a `Weak` to it.
//!
//! The C++ `OneShotTimer` of each monitor is a delayed task on the task queue,
//! which the caller passes to [`ResizingHostObserver::new`]. The C++ uses the
//! task runner of the current thread, which has no equivalent in this port.
//! The delays are measured by the queue, and the times that decide whether a
//! request is rate-limited come from the clock, as in the C++.
//!
//! The C++ `HOST_LOG` messages are not written by this port.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::observers::Subscription;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_proto::remoting::proto::control::VideoLayout;
use remoting_host_s1::base::screen_controls::ScreenControls;
use remoting_host_s1::base::screen_resolution::ScreenResolution;
use remoting_host_s1::desktop_display_info_monitor::DesktopDisplayInfoMonitor;
use remoting_host_s1::webrtc_types::ScreenId;
use remoting_host_s2::desktop_resizer::DesktopResizer;

/// `kMinimumResizeIntervalMs`. Resizes of one monitor are at least this far
/// apart.
const MINIMUM_RESIZE_INTERVAL_MS: i64 = 1000;

/// `base::DefaultTickClock`: the real clock. `now()` is the wall clock, and
/// `now_ticks()` counts from a fixed point of this process, offset so that it
/// is not null.
struct DefaultTickClock {
    start: Instant,
}

impl Clock for DefaultTickClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_micros())
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(since_epoch).unwrap_or(i64::MAX))
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = self.start.elapsed().as_micros();
        TimeTicks::default()
            + TimeDelta::from_secs(1)
            + TimeDelta::from_micros(i64::try_from(elapsed).unwrap_or(i64::MAX))
    }
}

/// `RateLimitState`: the time of the last resize of a monitor, and the timer
/// that applies the next one.
#[derive(Default)]
struct RateLimitState {
    /// `previous_time`: null until the first resize.
    previous_time: TimeTicks,
    /// `timer`: the delayed task that is running, if any.
    timer: Option<TaskId>,
}

/// `CandidateResolution`: a supported resolution and how well it matches the
/// preferred one.
struct CandidateResolution {
    resolution: ScreenResolution,
    client_scale_factor: f32,
    aspect_ratio_goodness: f32,
}

impl CandidateResolution {
    /// The constructor. The C++ `CHECK`s that `candidate` is not empty.
    ///
    /// # Panics
    ///
    /// Panics if `candidate` is empty.
    fn new(candidate: ScreenResolution, preferred: ScreenResolution) -> Self {
        assert!(!candidate.is_empty(), "candidate resolution is empty");
        debug_assert!(!preferred.is_empty());
        let candidate_dims = candidate.dimensions();
        let preferred_dims = preferred.dimensions();

        // The client scale factor is the smaller of the candidate:preferred
        // ratios for width and height.
        let client_scale_factor = if candidate_dims.width() > preferred_dims.width()
            || candidate_dims.height() > preferred_dims.height()
        {
            let width_ratio = preferred_dims.width() as f32 / candidate_dims.width() as f32;
            let height_ratio = preferred_dims.height() as f32 / candidate_dims.height() as f32;
            width_ratio.min(height_ratio)
        } else {
            // Since clients do not scale up, 1.0 is the maximum.
            1.0
        };

        // The aspect ratio "goodness" is the ratio of the smaller of the two
        // aspect ratios to the larger.
        let candidate_aspect_ratio = candidate_dims.width() as f32 / candidate_dims.height() as f32;
        let preferred_aspect_ratio = preferred_dims.width() as f32 / preferred_dims.height() as f32;
        let aspect_ratio_goodness = if candidate_aspect_ratio > preferred_aspect_ratio {
            preferred_aspect_ratio / candidate_aspect_ratio
        } else {
            candidate_aspect_ratio / preferred_aspect_ratio
        };

        Self {
            resolution: candidate,
            client_scale_factor,
            aspect_ratio_goodness,
        }
    }

    fn area(&self) -> i64 {
        i64::from(self.resolution.dimensions().width())
            * i64::from(self.resolution.dimensions().height())
    }

    /// `IsBetterThan()`.
    fn is_better_than(&self, other: &CandidateResolution) -> bool {
        // If either resolution would require down-scaling, prefer the one that
        // down-scales the least.
        if self.client_scale_factor < other.client_scale_factor {
            return false;
        } else if self.client_scale_factor > other.client_scale_factor {
            return true;
        }

        // If the scale factors are the same, pick the resolution with the
        // largest area.
        if self.area() < other.area() {
            return false;
        } else if self.area() > other.area() {
            return true;
        }

        // If the areas are equal, pick the resolution with the "best" aspect
        // ratio.
        if self.aspect_ratio_goodness < other.aspect_ratio_goodness {
            return false;
        } else if self.aspect_ratio_goodness > other.aspect_ratio_goodness {
            return true;
        }

        // All else being equal, pick the widest.
        self.resolution.dimensions().width() > other.resolution.dimensions().width()
    }
}

/// The state of the observer, which the callbacks share.
struct Inner {
    desktop_resizer: Box<dyn DesktopResizer>,
    /// `display_info_monitor_`. The C++ comment says it is only safe to use from
    /// the displays-changed callbacks, so it is a `Weak`.
    display_info_monitor: Option<Weak<RefCell<dyn DesktopDisplayInfoMonitor>>>,
    /// `original_resolutions_`: the first resolution of each monitor, which is
    /// restored later.
    original_resolutions: BTreeMap<ScreenId, ScreenResolution>,
    /// `current_monitor_ids_`, from the latest display info.
    current_monitor_ids: BTreeSet<ScreenId>,
    /// `restore_`: whether the monitors are restored when the observer is
    /// dropped.
    restore: bool,
    /// `pending_resolution_request_`: a request without a monitor ID, kept until
    /// the display info arrives. It is empty if there is none.
    pending_resolution_request: ScreenResolution,
    /// `rate_limiters_`.
    rate_limiters: BTreeMap<ScreenId, RateLimitState>,
    /// `clock_`.
    clock: Rc<dyn Clock>,
    /// The queue that the timers are posted to.
    task_queue: TaskQueue,
    /// `display_info_subscription_`.
    display_info_subscription: Option<Subscription>,
}

/// `ResizingHostObserver`.
pub struct ResizingHostObserver {
    inner: Rc<RefCell<Inner>>,
}

impl ResizingHostObserver {
    /// The constructor. `task_queue` is where the rate-limiting timers run.
    pub fn new(
        desktop_resizer: Box<dyn DesktopResizer>,
        restore: bool,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                desktop_resizer,
                display_info_monitor: None,
                original_resolutions: BTreeMap::new(),
                current_monitor_ids: BTreeSet::new(),
                restore,
                pending_resolution_request: ScreenResolution::default(),
                rate_limiters: BTreeMap::new(),
                clock: Rc::new(DefaultTickClock {
                    start: Instant::now(),
                }),
                task_queue,
                display_info_subscription: None,
            })),
        }
    }

    /// `RegisterForDisplayChanges()`: the observer updates the list of monitors
    /// when `monitor` reports a change. The monitor must stay alive while it is
    /// used, and the observer keeps only a `Weak` to it.
    pub fn register_for_display_changes(
        &mut self,
        monitor: &Rc<RefCell<dyn DesktopDisplayInfoMonitor>>,
    ) {
        let weak_inner = Rc::downgrade(&self.inner);
        let subscription = monitor.borrow_mut().add_callback(Rc::new(move || {
            if let Some(inner) = weak_inner.upgrade() {
                on_display_info_changed(&inner);
            }
        }));
        let mut inner = self.inner.borrow_mut();
        inner.display_info_monitor = Some(Rc::downgrade(monitor));
        inner.display_info_subscription = Some(subscription);
    }

    /// `SetClockForTesting()`. The clock is read once for each call to
    /// `set_screen_resolution`.
    pub fn set_clock_for_testing(&mut self, clock: Rc<dyn Clock>) {
        self.inner.borrow_mut().clock = clock;
    }
}

impl ScreenControls for ResizingHostObserver {
    /// `SetScreenResolution()`.
    fn set_screen_resolution(
        &mut self,
        resolution: &ScreenResolution,
        screen_id: Option<ScreenId>,
    ) {
        set_screen_resolution(&self.inner, *resolution, screen_id);
    }

    /// `SetVideoLayout()`.
    fn set_video_layout(&mut self, video_layout: &VideoLayout) {
        self.inner
            .borrow_mut()
            .desktop_resizer
            .set_video_layout(video_layout);
    }
}

impl Drop for ResizingHostObserver {
    /// The destructor restores every monitor's original resolution if `restore`
    /// is set.
    fn drop(&mut self) {
        let restore = self.inner.borrow().restore;
        if restore {
            restore_all_screen_resolutions(&self.inner);
        }
    }
}

/// `SetScreenResolution()`, on the shared state.
fn set_screen_resolution(
    this: &Rc<RefCell<Inner>>,
    resolution: ScreenResolution,
    opt_screen_id: Option<ScreenId>,
) {
    let mut inner = this.borrow_mut();
    // Get the current time. The clock is read once for each call.
    let now = inner.clock.now_ticks();

    let screen_id = match opt_screen_id {
        Some(screen_id) => screen_id,
        None => {
            // Without an ID, the single monitor is used. If there are no
            // monitors yet, the request is remembered.
            if inner.current_monitor_ids.is_empty() {
                inner.pending_resolution_request = resolution;
                return;
            }
            let mut ids = inner.current_monitor_ids.iter();
            match (ids.next(), ids.next()) {
                (Some(&only), None) => only,
                // Drop the request if there is more than 1 monitor.
                _ => return,
            }
        }
    };

    // Drop any request for an invalid screen ID.
    if !inner.current_monitor_ids.contains(&screen_id) {
        return;
    }

    if resolution.is_empty() {
        restore_screen_resolution(&mut inner, screen_id);
        return;
    }

    // Resizing the desktop too often is probably not a good idea, so apply a
    // simple rate-limiting scheme.
    let queue = inner.task_queue.clone();
    let rate_limiter = inner.rate_limiters.entry(screen_id).or_default();
    let next_allowed_resize =
        rate_limiter.previous_time + TimeDelta::from_millis(MINIMUM_RESIZE_INTERVAL_MS);
    if !rate_limiter.previous_time.is_null() && now < next_allowed_resize {
        let weak = Rc::downgrade(this);
        let task = queue.post_delayed(next_allowed_resize - now, move || {
            if let Some(this) = weak.upgrade() {
                set_screen_resolution(&this, resolution, opt_screen_id);
            }
        });
        // `OneShotTimer::Start()` stops the timer that is running.
        if let Some(previous) = rate_limiter.timer.replace(task) {
            queue.cancel(previous);
        }
        return;
    }

    // If the implementation returns any resolutions, pick the best one.
    let resolutions = inner
        .desktop_resizer
        .get_supported_resolutions(&resolution, screen_id);
    let Some((first, rest)) = resolutions.split_first() else {
        return;
    };
    let mut best_candidate = CandidateResolution::new(*first, resolution);
    for candidate in rest {
        let candidate = CandidateResolution::new(*candidate, resolution);
        if candidate.is_better_than(&best_candidate) {
            best_candidate = candidate;
        }
    }
    let current_resolution = inner.desktop_resizer.get_current_resolution(screen_id);
    let best_resolution = best_candidate.resolution;

    if !best_resolution.equals(&current_resolution) {
        record_original_resolution(&mut inner, current_resolution, screen_id);
        inner
            .desktop_resizer
            .set_resolution(&best_resolution, screen_id);
    }

    // Update the time of the last resize to allow it to be rate-limited.
    if let Some(rate_limiter) = inner.rate_limiters.get_mut(&screen_id) {
        rate_limiter.previous_time = now;
    }
}

/// `RestoreScreenResolution()`: restores the original resolution of the
/// monitor and forgets it.
fn restore_screen_resolution(inner: &mut Inner, screen_id: ScreenId) {
    if let Some(original_resolution) = inner.original_resolutions.get(&screen_id).copied() {
        inner
            .desktop_resizer
            .restore_resolution(&original_resolution, screen_id);
        inner.original_resolutions.remove(&screen_id);
    }
}

/// `RestoreAllScreenResolutions()`.
fn restore_all_screen_resolutions(this: &Rc<RefCell<Inner>>) {
    let mut inner = this.borrow_mut();
    loop {
        let next = inner.original_resolutions.keys().next().copied();
        let Some(screen_id) = next else {
            break;
        };
        restore_screen_resolution(&mut inner, screen_id);
    }
}

/// `RecordOriginalResolution()`: keeps the first resolution of each monitor.
fn record_original_resolution(
    inner: &mut Inner,
    resolution: ScreenResolution,
    screen_id: ScreenId,
) {
    inner
        .original_resolutions
        .entry(screen_id)
        .or_insert(resolution);
}

/// `OnDisplayInfoChanged()`: updates the list of monitors and applies the
/// pending request.
fn on_display_info_changed(this: &Rc<RefCell<Inner>>) {
    let monitor = this
        .borrow()
        .display_info_monitor
        .as_ref()
        .and_then(Weak::upgrade);
    let Some(monitor) = monitor else {
        return;
    };
    let ids = {
        let monitor = monitor.borrow();
        let Some(display_info) = monitor.get_latest_display_info() else {
            // The C++ DCHECKs that the display info is present. This port
            // keeps the list of monitors as it is.
            debug_assert!(false, "the display info is missing");
            return;
        };
        display_info
            .displays()
            .iter()
            .map(|display| display.id)
            .collect::<BTreeSet<ScreenId>>()
    };
    this.borrow_mut().current_monitor_ids = ids;

    // If there was a pending resolution request for an unspecified monitor,
    // apply it now.
    let pending = this.borrow().pending_resolution_request;
    if !pending.is_empty() {
        set_screen_resolution(this, pending, None);
        this.borrow_mut().pending_resolution_request = ScreenResolution::default();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::observers::{CallbackList, Subscription};
    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use chromium_proto::remoting::proto::control::VideoLayout;
    use remoting_host_s1::base::screen_controls::ScreenControls;
    use remoting_host_s1::base::screen_resolution::ScreenResolution;
    use remoting_host_s1::desktop_display_info::{DesktopDisplayInfo, DisplayGeometry};
    use remoting_host_s1::desktop_display_info_monitor::DesktopDisplayInfoMonitor;
    use remoting_host_s1::webrtc_types::{DesktopSize, DesktopVector, ScreenId};
    use remoting_host_s2::desktop_resizer::DesktopResizer;

    use super::ResizingHostObserver;

    /// `Monitors`: the resolution of each monitor.
    type Monitors = BTreeMap<ScreenId, ScreenResolution>;

    const DEFAULT_DPI: i32 = 96;

    fn make_resolution(width: i32, height: i32) -> ScreenResolution {
        ScreenResolution::new(
            DesktopSize::new(width, height),
            DesktopVector::new(DEFAULT_DPI, DEFAULT_DPI),
        )
    }

    /// `ToDisplayInfo()`: converts a monitor list to display info.
    fn to_display_info(monitors: &Monitors) -> DesktopDisplayInfo {
        let mut result = DesktopDisplayInfo::default();
        for (&id, resolution) in monitors {
            result.add_display(DisplayGeometry::new(
                id,
                0,
                0,
                resolution.dimensions().width() as u32,
                resolution.dimensions().height() as u32,
                resolution.dpi().x() as u32,
                32,
                false,
                "test display".to_string(),
            ));
        }
        result
    }

    /// The counts of the calls of the fake resizer.
    #[derive(Clone, Copy, Default)]
    struct CallCounts {
        set_resolution: i32,
        restore_resolution: i32,
    }

    /// `FakeDesktopResizer`. Its calls change `monitors` and count in
    /// `call_counts`.
    struct FakeDesktopResizer {
        exact_size_supported: bool,
        initial_resolutions: Monitors,
        monitors: Rc<RefCell<Monitors>>,
        supported_resolutions: Vec<ScreenResolution>,
        call_counts: Rc<RefCell<CallCounts>>,
        check_final_resolution: bool,
    }

    impl FakeDesktopResizer {
        /// `ExpectValidId()`: fails the test if the ID is not a monitor.
        fn expect_valid_id(&self, screen_id: ScreenId) {
            assert!(self.monitors.borrow().contains_key(&screen_id));
        }
    }

    impl Drop for FakeDesktopResizer {
        /// `~FakeDesktopResizer()`: the monitors must be back at their initial
        /// resolutions, if the test checks that.
        fn drop(&mut self) {
            if self.check_final_resolution {
                assert_eq!(self.initial_resolutions, *self.monitors.borrow());
            }
        }
    }

    impl DesktopResizer for FakeDesktopResizer {
        fn get_current_resolution(&mut self, screen_id: ScreenId) -> ScreenResolution {
            self.expect_valid_id(screen_id);
            self.monitors.borrow()[&screen_id]
        }

        fn get_supported_resolutions(
            &mut self,
            preferred: &ScreenResolution,
            screen_id: ScreenId,
        ) -> Vec<ScreenResolution> {
            self.expect_valid_id(screen_id);
            let mut result = self.supported_resolutions.clone();
            if self.exact_size_supported {
                result.push(*preferred);
            }
            result
        }

        fn set_resolution(&mut self, resolution: &ScreenResolution, screen_id: ScreenId) {
            self.expect_valid_id(screen_id);
            self.monitors.borrow_mut().insert(screen_id, *resolution);
            self.call_counts.borrow_mut().set_resolution += 1;
        }

        fn restore_resolution(&mut self, resolution: &ScreenResolution, screen_id: ScreenId) {
            self.expect_valid_id(screen_id);
            self.monitors.borrow_mut().insert(screen_id, *resolution);
            self.call_counts.borrow_mut().restore_resolution += 1;
        }

        fn set_video_layout(&mut self, _layout: &VideoLayout) {
            // The C++ calls NOTIMPLEMENTED() here, which does nothing else.
        }
    }

    /// `FakeDesktopDisplayInfoMonitor`.
    #[derive(Default)]
    struct FakeDesktopDisplayInfoMonitor {
        info: Option<DesktopDisplayInfo>,
        callbacks: CallbackList<()>,
    }

    impl FakeDesktopDisplayInfoMonitor {
        /// `callbacks.Notify()`.
        fn notify(&self) {
            self.callbacks.notify(&());
        }
    }

    impl DesktopDisplayInfoMonitor for FakeDesktopDisplayInfoMonitor {
        fn start(&mut self) {}

        fn is_started(&self) -> bool {
            false
        }

        fn get_latest_display_info(&self) -> Option<&DesktopDisplayInfo> {
            self.info.as_ref()
        }

        fn add_callback(&mut self, callback: Rc<dyn Fn()>) -> Subscription {
            self.callbacks.add(move |_: &()| callback())
        }
    }

    /// `ResizingHostObserverTest`.
    struct Fixture {
        monitors: Rc<RefCell<Monitors>>,
        display_info_monitor: Rc<RefCell<FakeDesktopDisplayInfoMonitor>>,
        call_counts: Rc<RefCell<CallCounts>>,
        resizing_host_observer: Option<ResizingHostObserver>,
        clock: TestClock,
        auto_advance_clock: bool,
        task_queue: TaskQueue,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                monitors: Rc::new(RefCell::new(Monitors::new())),
                display_info_monitor: Rc::new(RefCell::new(
                    FakeDesktopDisplayInfoMonitor::default(),
                )),
                call_counts: Rc::new(RefCell::new(CallCounts::default())),
                resizing_host_observer: None,
                clock: TestClock::default(),
                auto_advance_clock: true,
                task_queue: TaskQueue::default(),
            }
        }

        fn observer(&mut self) -> &mut ResizingHostObserver {
            self.resizing_host_observer
                .as_mut()
                .expect("the observer exists")
        }

        /// `InitDesktopResizer()`.
        fn init_desktop_resizer(
            &mut self,
            initial_resolutions: &Monitors,
            exact_size_supported: bool,
            supported_resolutions: Vec<ScreenResolution>,
            restore_resolution: bool,
        ) {
            *self.monitors.borrow_mut() = initial_resolutions.clone();
            *self.call_counts.borrow_mut() = CallCounts::default();
            let resizer = FakeDesktopResizer {
                exact_size_supported,
                initial_resolutions: initial_resolutions.clone(),
                monitors: Rc::clone(&self.monitors),
                supported_resolutions,
                call_counts: Rc::clone(&self.call_counts),
                check_final_resolution: restore_resolution,
            };
            let mut observer = ResizingHostObserver::new(
                Box::new(resizer),
                restore_resolution,
                self.task_queue.clone(),
            );
            let clock: Rc<dyn Clock> = Rc::new(self.clock.clone());
            observer.set_clock_for_testing(clock);
            let monitor: Rc<RefCell<dyn DesktopDisplayInfoMonitor>> =
                self.display_info_monitor.clone();
            observer.register_for_display_changes(&monitor);
            self.resizing_host_observer = Some(observer);
        }

        /// `SetScreenResolution()` of the test: advances the clock by one
        /// second after the call, if the clock is automatic.
        fn set_screen_resolution(&mut self, client_size: ScreenResolution, id: Option<ScreenId>) {
            self.observer().set_screen_resolution(&client_size, id);
            if self.auto_advance_clock {
                self.clock.advance(TimeDelta::from_secs(1));
            }
        }

        /// `GetBestResolution()`.
        fn get_best_resolution(
            &mut self,
            client_size: ScreenResolution,
            id: Option<ScreenId>,
        ) -> ScreenResolution {
            self.set_screen_resolution(client_size, id);
            match id {
                Some(id) => self.monitors.borrow()[&id],
                None => *self.monitors.borrow().values().next().expect("a monitor"),
            }
        }

        /// `VerifySizes()`: for single-monitor tests.
        fn verify_sizes(
            &mut self,
            client_sizes: &[ScreenResolution],
            expected_sizes: &[ScreenResolution],
        ) {
            assert_eq!(
                client_sizes.len(),
                expected_sizes.len(),
                "Client and expected vectors must have the same length"
            );
            for (client, expected) in client_sizes.iter().zip(expected_sizes) {
                let best_size = self.get_best_resolution(*client, None);
                assert_eq!(best_size, *expected, "Input resolution = {client}");
            }
        }

        /// `NotifyDisplayInfo()`: sends the current monitors to the observer.
        fn notify_display_info(&self) {
            self.display_info_monitor.borrow_mut().info =
                Some(to_display_info(&self.monitors.borrow()));
            self.display_info_monitor.borrow().notify();
        }

        /// `reset()` of the observer in the tests: the observer is dropped.
        fn reset_observer(&mut self) {
            self.resizing_host_observer = None;
        }
    }

    #[test]
    fn no_restore_resolution() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(640, 480))]),
            false,
            Vec::new(),
            true,
        );
        fixture.notify_display_info();
        fixture.reset_observer();
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 0);
    }

    #[test]
    fn empty_get_supported_sizes() {
        let mut fixture = Fixture::new();
        let initial = make_resolution(640, 480);
        fixture.init_desktop_resizer(&Monitors::from([(123, initial)]), false, Vec::new(), true);
        fixture.notify_display_info();
        fixture.verify_sizes(
            &[make_resolution(200, 100), make_resolution(100, 200)],
            &[initial, initial],
        );
        fixture.reset_observer();
        assert_eq!(fixture.call_counts.borrow().set_resolution, 0);
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 0);
    }

    #[test]
    fn restore_flag() {
        let mut fixture = Fixture::new();
        let initial = make_resolution(640, 480);
        let supported_sizes = vec![make_resolution(640, 480), make_resolution(1024, 768)];
        let client_sizes = [make_resolution(1024, 768)];

        // Flag false.
        fixture.init_desktop_resizer(
            &Monitors::from([(123, initial)]),
            false,
            supported_sizes.clone(),
            false,
        );
        fixture.notify_display_info();
        fixture.verify_sizes(&client_sizes, &client_sizes);
        fixture.reset_observer();
        assert_eq!(fixture.call_counts.borrow().set_resolution, 1);
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 0);
        assert_eq!(fixture.monitors.borrow()[&123], make_resolution(1024, 768));

        // Flag true.
        fixture.init_desktop_resizer(
            &Monitors::from([(123, initial)]),
            false,
            supported_sizes,
            true,
        );
        fixture.notify_display_info();
        fixture.verify_sizes(&client_sizes, &client_sizes);
        fixture.reset_observer();
        assert_eq!(fixture.call_counts.borrow().set_resolution, 1);
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 1);
        assert_eq!(fixture.monitors.borrow()[&123], make_resolution(640, 480));
    }

    #[test]
    fn restore_on_empty_client_resolution() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(640, 480))]),
            true,
            Vec::new(),
            true,
        );
        fixture.notify_display_info();
        fixture.set_screen_resolution(make_resolution(200, 100), Some(123));
        assert_eq!(fixture.call_counts.borrow().set_resolution, 1);
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 0);
        assert_eq!(fixture.monitors.borrow()[&123], make_resolution(200, 100));

        fixture.set_screen_resolution(make_resolution(0, 0), Some(123));
        assert_eq!(fixture.call_counts.borrow().set_resolution, 1);
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 1);
        assert_eq!(fixture.monitors.borrow()[&123], make_resolution(640, 480));
    }

    #[test]
    fn select_exact_size() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(640, 480))]),
            true,
            Vec::new(),
            true,
        );
        fixture.notify_display_info();
        let client_sizes = [
            make_resolution(200, 100),
            make_resolution(100, 200),
            make_resolution(640, 480),
            make_resolution(480, 640),
            make_resolution(1280, 1024),
        ];
        fixture.verify_sizes(&client_sizes, &client_sizes);
        fixture.reset_observer();
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 1);
    }

    #[test]
    fn select_best_smaller_size() {
        let mut fixture = Fixture::new();
        let supported_sizes = vec![make_resolution(639, 479), make_resolution(640, 480)];
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(640, 480))]),
            false,
            supported_sizes.clone(),
            true,
        );
        fixture.notify_display_info();
        fixture.verify_sizes(
            &[
                make_resolution(639, 479),
                make_resolution(640, 480),
                make_resolution(641, 481),
                make_resolution(999, 999),
            ],
            &[
                supported_sizes[0],
                supported_sizes[1],
                supported_sizes[1],
                supported_sizes[1],
            ],
        );
    }

    #[test]
    fn select_best_scale_factor() {
        let mut fixture = Fixture::new();
        let supported_sizes = vec![make_resolution(100, 100), make_resolution(200, 100)];
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(200, 100))]),
            false,
            supported_sizes.clone(),
            true,
        );
        fixture.notify_display_info();
        fixture.verify_sizes(
            &[
                make_resolution(1, 1),
                make_resolution(99, 99),
                make_resolution(199, 99),
            ],
            &[supported_sizes[0], supported_sizes[0], supported_sizes[1]],
        );
    }

    #[test]
    fn select_widest() {
        let mut fixture = Fixture::new();
        let supported_sizes = vec![make_resolution(640, 480), make_resolution(480, 640)];
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(480, 640))]),
            false,
            supported_sizes.clone(),
            true,
        );
        fixture.notify_display_info();
        fixture.verify_sizes(
            &[
                make_resolution(100, 100),
                make_resolution(480, 480),
                make_resolution(500, 500),
                make_resolution(640, 640),
                make_resolution(1000, 1000),
            ],
            &[supported_sizes[0]; 5],
        );
    }

    #[test]
    fn no_set_size_for_same_size() {
        let mut fixture = Fixture::new();
        let supported_sizes = vec![make_resolution(640, 480), make_resolution(480, 640)];
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(480, 640))]),
            false,
            supported_sizes.clone(),
            true,
        );
        fixture.notify_display_info();
        fixture.verify_sizes(
            &[
                make_resolution(640, 640),
                make_resolution(1024, 768),
                make_resolution(640, 480),
            ],
            &[supported_sizes[0]; 3],
        );
        assert_eq!(fixture.call_counts.borrow().set_resolution, 1);
    }

    #[test]
    fn rate_limited() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(640, 480))]),
            true,
            Vec::new(),
            true,
        );
        fixture.notify_display_info();
        fixture.auto_advance_clock = false;
        assert_eq!(
            fixture.get_best_resolution(make_resolution(100, 100), None),
            make_resolution(100, 100)
        );
        fixture.clock.advance(TimeDelta::from_millis(900));
        assert_eq!(
            fixture.get_best_resolution(make_resolution(200, 200), None),
            make_resolution(100, 100)
        );
        fixture.clock.advance(TimeDelta::from_millis(99));
        assert_eq!(
            fixture.get_best_resolution(make_resolution(300, 300), None),
            make_resolution(100, 100)
        );
        fixture.clock.advance(TimeDelta::from_millis(1));
        // The final resize is queued 900 + 99 ms after the first one, so the
        // queue needs 1 more millisecond.
        fixture
            .task_queue
            .fast_forward_by(TimeDelta::from_millis(1));
        // If the final resize was not processed, it is a test failure.
        assert_eq!(fixture.monitors.borrow()[&123], make_resolution(300, 300));
    }

    #[test]
    fn not_rate_limited_for_different_monitors() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([
                (123, make_resolution(640, 480)),
                (234, make_resolution(800, 600)),
            ]),
            true,
            Vec::new(),
            false,
        );
        fixture.notify_display_info();
        fixture.auto_advance_clock = false;
        assert_eq!(
            fixture.get_best_resolution(make_resolution(100, 100), Some(123)),
            make_resolution(100, 100)
        );
        fixture.clock.advance(TimeDelta::from_millis(900));
        assert_eq!(
            fixture.get_best_resolution(make_resolution(200, 200), Some(234)),
            make_resolution(200, 200)
        );
    }

    #[test]
    fn pending_resolution_applied_to_first_monitor() {
        // An anonymous resolution request is remembered and applied as soon as
        // the first display info is provided.
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(640, 480))]),
            true,
            Vec::new(),
            false,
        );
        fixture.set_screen_resolution(make_resolution(200, 100), None);
        assert_eq!(fixture.call_counts.borrow().set_resolution, 0);
        fixture.notify_display_info();
        assert_eq!(fixture.call_counts.borrow().set_resolution, 1);
        assert_eq!(
            *fixture.monitors.borrow(),
            Monitors::from([(123, make_resolution(200, 100))])
        );
    }

    #[test]
    fn anonymous_request_dropped_if_multiple_monitors() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([
                (123, make_resolution(640, 480)),
                (234, make_resolution(800, 600)),
            ]),
            true,
            Vec::new(),
            false,
        );
        fixture.notify_display_info();
        fixture.set_screen_resolution(make_resolution(200, 100), None);
        assert_eq!(fixture.call_counts.borrow().set_resolution, 0);
    }

    #[test]
    fn request_dropped_for_unknown_monitor() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([(123, make_resolution(640, 480))]),
            true,
            Vec::new(),
            false,
        );
        fixture.notify_display_info();
        fixture.set_screen_resolution(make_resolution(200, 100), Some(234));
        assert_eq!(fixture.call_counts.borrow().set_resolution, 0);
        fixture.set_screen_resolution(make_resolution(200, 100), Some(123));
        assert_eq!(fixture.call_counts.borrow().set_resolution, 1);
    }

    #[test]
    fn multiple_monitor_sizes_restored() {
        let mut fixture = Fixture::new();
        fixture.init_desktop_resizer(
            &Monitors::from([
                (123, make_resolution(1230, 1230)),
                (234, make_resolution(2340, 2340)),
                (345, make_resolution(3450, 3450)),
            ]),
            true,
            Vec::new(),
            false,
        );
        fixture.notify_display_info();
        fixture.set_screen_resolution(make_resolution(999, 999), Some(123));
        fixture.set_screen_resolution(make_resolution(999, 999), Some(234));
        fixture.set_screen_resolution(make_resolution(999, 999), Some(345));
        assert_eq!(fixture.call_counts.borrow().set_resolution, 3);
        fixture.set_screen_resolution(ScreenResolution::default(), Some(123));
        fixture.set_screen_resolution(ScreenResolution::default(), Some(345));
        assert_eq!(fixture.call_counts.borrow().restore_resolution, 2);
        assert_eq!(
            *fixture.monitors.borrow(),
            Monitors::from([
                (123, make_resolution(1230, 1230)),
                (234, make_resolution(999, 999)),
                (345, make_resolution(3450, 3450)),
            ])
        );
    }
}
