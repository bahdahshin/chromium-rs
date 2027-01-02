// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/page/content_to_visible_time_reporter.h`
//! and `third_party/blink/common/page/content_to_visible_time_reporter.cc`.
//!
//! The reporter records UMA histograms for a tab switch, and for a
//! back-forward cache restore, when a frame is presented. The histograms go to
//! a [`Histograms`] that the reporter holds. Times are recorded in
//! milliseconds, as `UmaHistogramMediumTimes` does. Booleans are 0 or 1, and
//! enum values are their numbers.
//!
//! The callback returned by [`ContentToVisibleTimeReporter::tab_was_shown`] is
//! a no-op once the state has been overwritten, as the C++ `WeakPtr` makes it.
//! The trace events of the C++ are not ported.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_mojom::services::viz::public::mojom::compositing::frame_timing_details::FrameTimingDetails;
use third_party_blink_s4::content_to_visible_time_request::{
    RecordContentToVisibleTimeRequest, TabSwitchReason, VisibleTimeEventReason,
};

/// The result of a tab switch. Matches the `TabSwitchResult2` enum in
/// `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TabSwitchResult {
    /// A frame was successfully presented after a tab switch.
    Success = 0,
    /// Tab was hidden before a frame was presented after a tab switch.
    Incomplete = 1,
    /// TabWasShown called twice for a frame without TabWasHidden between. Treat
    /// the first TabWasShown as an incomplete tab switch.
    MissedTabHide = 2,
}

impl TabSwitchResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::MissedTabHide;
}

/// The callback that `TabWasShown` returns. It takes the timing of the frame
/// that was presented.
pub type SuccessfulPresentationTimeCallback = Box<dyn FnOnce(&FrameTimingDetails)>;

const TAB_SWITCH_RESULT_HISTOGRAM: &str = "Browser.Tabs.TabSwitchResult3";
const TOTAL_SWITCH_DURATION_HISTOGRAM: &str = "Browser.Tabs.TotalSwitchDuration3";
const TOTAL_INCOMPLETE_SWITCH_DURATION_HISTOGRAM: &str =
    "Browser.Tabs.TotalIncompleteSwitchDuration3";
const BOTH_REASONS_HISTOGRAM: &str = "Browser.Tabs.TabShowReason.BothTabSwitchingAndBfcache";
const BFCACHE_RESTORE_HISTOGRAM: &str = "BackForwardCache.Restore.NavigationToFirstPaint";
const PHASE_DURATION_PREFIX: &str = "Browser.Tabs.NoSavedFramesLoaded.SwitchPhaseDuration.";

fn saved_frame_histogram_suffix(start_state: &TabSwitchReason) -> &'static str {
    if start_state.had_saved_frame_at_start {
        "WithSavedFrames"
    } else if start_state.destination_is_loaded {
        "NoSavedFrames_Loaded"
    } else {
        "NoSavedFrames_NotLoaded"
    }
}

fn frozen_state_histogram_suffix(start_state: &TabSwitchReason) -> &'static str {
    if !start_state.destination_is_loaded {
        "FrozenState.NotLoaded"
    } else if start_state.destination_is_frozen {
        "FrozenState.Loaded_Frozen"
    } else {
        "FrozenState.Loaded_Unfrozen"
    }
}

/// The histogram name, and its two variants: the saved frame state and the
/// frozen state.
fn tab_switch_histogram_variants(
    histogram_name: &str,
    start_state: &TabSwitchReason,
) -> [String; 3] {
    [
        histogram_name.to_owned(),
        format!(
            "{histogram_name}.{}",
            saved_frame_histogram_suffix(start_state)
        ),
        format!(
            "{histogram_name}.{}",
            frozen_state_histogram_suffix(start_state)
        ),
    ]
}

/// `UmaHistogramMediumTimes` and `UmaHistogramCustomTimes`: the sample is the
/// duration in milliseconds.
fn record_time(histograms: &Histograms, name: &str, delta: TimeDelta) {
    histograms.record(name, delta.in_millis());
}

fn record_back_forward_cache_restore_metric(
    histograms: &Histograms,
    requested_time: TimeTicks,
    presentation_timestamp: TimeTicks,
) {
    let delta = presentation_timestamp - requested_time;
    // The bucket limits of the C++ (10 ms to 10 minutes, 100 buckets) are not
    // used: the sample is kept as it is.
    record_time(histograms, BFCACHE_RESTORE_HISTOGRAM, delta);
}

/// Intermediate timestamps of a tab switch presented by the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RendererTabSwitchTimestamps {
    /// `RecordContentToVisibleTimeRequest::browser_dispatch_time`: when
    /// `content::RenderWidgetHostImpl` sent the WasShown or
    /// RequestSuccessfulPresentationTimeForNextFrame IPC to the renderer.
    browser_dispatch_time: TimeTicks,
    /// When the renderer main thread started handling that IPC.
    renderer_main_thread_start_time: TimeTicks,
}

/// `base::TimeTicks::IsConsistentAcrossProcesses()`. On Linux and ChromeOS the
/// C++ returns true (`base/time/time_now_posix.cc`).
fn is_consistent_across_processes() -> bool {
    true
}

/// Records the duration of each phase of a tab switch to a loaded tab without a
/// saved frame. The phases add up to
/// `Browser.Tabs.TotalSwitchDuration3.NoSavedFrames_Loaded`.
fn record_no_saved_frames_loaded_phase_durations(
    histograms: &Histograms,
    start_time: TimeTicks,
    renderer_timestamps: RendererTabSwitchTimestamps,
    presentation_timestamp: TimeTicks,
) {
    let record_phase = |phase: &str, begin: TimeTicks, end: TimeTicks| {
        // Clamp because timestamps come from different processes.
        let delta = (end - begin).max(TimeDelta::ZERO);
        let name = format!("{PHASE_DURATION_PREFIX}{phase}");
        record_time(histograms, &name, delta);
    };
    record_phase(
        "BrowserMainThread",
        start_time,
        renderer_timestamps.browser_dispatch_time,
    );
    record_phase(
        "BrowserToRendererMainThread",
        renderer_timestamps.browser_dispatch_time,
        renderer_timestamps.renderer_main_thread_start_time,
    );
    record_phase(
        "RendererMainThreadToPresentation",
        renderer_timestamps.renderer_main_thread_start_time,
        presentation_timestamp,
    );
}

/// Records the result and the duration of one tab switch.
fn record_tab_switch_histograms(
    histograms: &Histograms,
    tab_switch_result: TabSwitchResult,
    start_time: TimeTicks,
    presentation_timestamp: TimeTicks,
    start_state: &TabSwitchReason,
    renderer_timestamps: Option<RendererTabSwitchTimestamps>,
) {
    let tab_switch_duration = presentation_timestamp - start_time;

    // Record result histogram.
    for name in tab_switch_histogram_variants(TAB_SWITCH_RESULT_HISTOGRAM, start_state) {
        histograms.record(&name, tab_switch_result as i64);
    }

    // Record latency histogram.
    match tab_switch_result {
        TabSwitchResult::Success => {
            for name in tab_switch_histogram_variants(TOTAL_SWITCH_DURATION_HISTOGRAM, start_state)
            {
                record_time(histograms, &name, tab_switch_duration);
            }
            if let Some(renderer_timestamps) = renderer_timestamps {
                if start_state.destination_is_loaded && !start_state.had_saved_frame_at_start {
                    record_no_saved_frames_loaded_phase_durations(
                        histograms,
                        start_time,
                        renderer_timestamps,
                        presentation_timestamp,
                    );
                }
            }
        }
        TabSwitchResult::MissedTabHide | TabSwitchResult::Incomplete => {
            for name in tab_switch_histogram_variants(
                TOTAL_INCOMPLETE_SWITCH_DURATION_HISTOGRAM,
                start_state,
            ) {
                record_time(histograms, &name, tab_switch_duration);
            }
        }
    }
}

/// The state that the reporter keeps between calls.
struct State {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// The information about the last tab switch request, or `None` if there is
    /// no incomplete tab switch.
    tab_switch_start_state: Option<RecordContentToVisibleTimeRequest>,
    renderer_main_thread_start_time: Option<TimeTicks>,
    /// Changes every time the callbacks of the current state are invalidated,
    /// so that an old callback does nothing when it runs.
    generation: u64,
}

/// Generates UMA metric to track the duration of tab switching from when the
/// active tab is changed until the frame presentation time. The metric will be
/// separated into two whether the tab switch has saved frames or not.
pub struct ContentToVisibleTimeReporter {
    state: Rc<RefCell<State>>,
}

impl Default for ContentToVisibleTimeReporter {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentToVisibleTimeReporter {
    /// Reads the time from the system clock, and records to a new [`Histograms`].
    pub fn new() -> Self {
        Self::with_clock_and_histograms(Rc::new(SystemClock), Histograms::default())
    }

    /// Reads the time from `clock`, and records to `histograms`. Tests use a
    /// `TestClock`, which moves only when told to.
    pub fn with_clock_and_histograms(clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                clock,
                histograms,
                tab_switch_start_state: None,
                renderer_main_thread_start_time: None,
                generation: 0,
            })),
        }
    }

    /// The histograms that this reporter records to.
    pub fn histograms(&self) -> Histograms {
        self.state.borrow().histograms.clone()
    }

    /// Invoked when the tab associated with this recorder is shown. Returns a
    /// callback to invoke the next time a frame is presented for this tab. When
    /// called from `blink::WidgetBase`, `renderer_main_thread_start_time` is when
    /// the renderer main thread started handling the WasShown or
    /// RequestSuccessfulPresentationTimeForNextFrame IPC.
    ///
    /// # Panics
    ///
    /// Panics if `start_state.browser_dispatch_time` and
    /// `renderer_main_thread_start_time` are not both set or both unset, as the
    /// C++ `CHECK_EQ` does.
    pub fn tab_was_shown(
        &self,
        start_state: RecordContentToVisibleTimeRequest,
        renderer_main_thread_start_time: Option<TimeTicks>,
    ) -> SuccessfulPresentationTimeCallback {
        for event in &start_state.events {
            debug_assert!(!event.event_start_time.is_null());
        }
        // Requests sent to the renderer by `content::RenderWidgetHostImpl` have a
        // `browser_dispatch_time`, and `blink::WidgetBase` provides
        // `renderer_main_thread_start_time` for them. Other requests have neither.
        assert_eq!(
            start_state.browser_dispatch_time.is_some(),
            renderer_main_thread_start_time.is_some()
        );

        let has_tab_switch = start_state
            .events
            .iter()
            .any(|event| matches!(event.reason, VisibleTimeEventReason::TabSwitch(_)));
        let has_bfcache_restore = start_state
            .events
            .iter()
            .any(|event| matches!(event.reason, VisibleTimeEventReason::BfCacheRestore(_)));

        let (histograms, previous_events) = {
            let state = self.state.borrow();
            (
                state.histograms.clone(),
                state
                    .tab_switch_start_state
                    .as_ref()
                    .map(|previous| previous.events.clone()),
            )
        };
        histograms.record(
            BOTH_REASONS_HISTOGRAM,
            i64::from(has_tab_switch && has_bfcache_restore),
        );

        if let (Some(previous_events), true) = (previous_events, has_tab_switch) {
            for event in &previous_events {
                if let VisibleTimeEventReason::TabSwitch(reason) = &event.reason {
                    // Missed a tab hide, so record an incomplete tab switch before
                    // resetting the state.
                    //
                    // This can happen when the tab is backgrounded, but still visible in a
                    // visible capturer or VR, so the widget is never notified to hide.
                    // `TabWasHidden` is only called correctly for *hidden* capturers (such
                    // as picture-in-picture).
                    let now = self.now();
                    record_tab_switch_histograms(
                        &histograms,
                        TabSwitchResult::MissedTabHide,
                        event.event_start_time,
                        now,
                        reason,
                        None,
                    );
                }
            }
        }
        // Note: Usually `tab_switch_start_state` should be empty here, but sometimes
        // it isn't (in practice, this happens on Mac). This can happen if
        // `tab_was_shown` gets called twice without `tab_was_hidden` in between,
        // which is supposed to be impossible.

        self.overwrite_tab_switch_start_state(Some(start_state), renderer_main_thread_start_time);

        // `tab_switch_start_state` is only reset by `reset_tab_switch_start_state`
        // once the metrics have been emitted.
        let generation = self.state.borrow().generation;
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        Box::new(move |frame_timing_details: &FrameTimingDetails| {
            if let Some(state) = weak.upgrade() {
                if state.borrow().generation == generation {
                    let presentation_timestamp =
                        frame_timing_details.presentation_feedback.timestamp;
                    record_histograms_and_trace_events(
                        &state,
                        TabSwitchResult::Success,
                        presentation_timestamp,
                    );
                }
            }
        })
    }

    /// Indicates that the tab associated with this recorder was hidden. If no
    /// frame was presented since the last tab switch, failure is reported to UMA.
    pub fn tab_was_hidden(&self) {
        let (histograms, events) = {
            let state = self.state.borrow();
            (
                state.histograms.clone(),
                state
                    .tab_switch_start_state
                    .as_ref()
                    .map(|start| start.events.clone()),
            )
        };
        if let Some(events) = events {
            for event in &events {
                if let VisibleTimeEventReason::TabSwitch(reason) = &event.reason {
                    let now = self.now();
                    record_tab_switch_histograms(
                        &histograms,
                        TabSwitchResult::Incomplete,
                        event.event_start_time,
                        now,
                        reason,
                        None,
                    );
                }
            }
        }
        // No matter what the show reason, clear `tab_switch_start_state` which is no
        // longer valid.
        self.reset_tab_switch_start_state();
    }

    /// Called when starting a new tab switch or clearing the current one.
    /// Replaces the tracked tab-switch state and cancels any pending presentation
    /// callbacks from a prior `tab_was_shown` call so they become no-ops.
    fn overwrite_tab_switch_start_state(
        &self,
        state: Option<RecordContentToVisibleTimeRequest>,
        renderer_main_thread_start_time: Option<TimeTicks>,
    ) {
        overwrite(&self.state, state, renderer_main_thread_start_time);
    }

    /// Called after recording metrics on presentation or when the tab is hidden.
    /// Ends tracking of the current tab switch and cancels any pending
    /// presentation callbacks.
    fn reset_tab_switch_start_state(&self) {
        self.overwrite_tab_switch_start_state(None, None);
    }

    fn now(&self) -> TimeTicks {
        self.state.borrow().clock.now_ticks()
    }
}

/// `OverwriteTabSwitchStartState`. Callbacks that were issued for the previous
/// state are invalidated, if there was a state.
fn overwrite(
    state: &RefCell<State>,
    new_state: Option<RecordContentToVisibleTimeRequest>,
    renderer_main_thread_start_time: Option<TimeTicks>,
) {
    let mut state = state.borrow_mut();
    if state.tab_switch_start_state.is_some() {
        // Invalidate previously issued callbacks, to avoid accessing
        // `tab_switch_start_state` which is about to be replaced.
        state.generation += 1;
    }
    state.tab_switch_start_state = new_state;
    state.renderer_main_thread_start_time = renderer_main_thread_start_time;
}

/// `RecordHistogramsAndTraceEvents`. Runs when a frame is presented, and then
/// resets the state.
fn record_histograms_and_trace_events(
    state: &RefCell<State>,
    tab_switch_result: TabSwitchResult,
    presentation_timestamp: TimeTicks,
) {
    let (histograms, start_state, renderer_main_thread_start_time) = {
        let state = state.borrow();
        (
            state.histograms.clone(),
            state.tab_switch_start_state.clone(),
            state.renderer_main_thread_start_time,
        )
    };
    let Some(start_state) = start_state else {
        debug_assert!(false, "a presented frame needs a tab switch state");
        return;
    };

    // Phase durations compare timestamps from the browser and renderer
    // processes, which is only meaningful if they use a consistent clock.
    let renderer_timestamps = match (
        renderer_main_thread_start_time,
        start_state.browser_dispatch_time,
        is_consistent_across_processes(),
    ) {
        (Some(renderer_main_thread_start_time), Some(browser_dispatch_time), true) => {
            Some(RendererTabSwitchTimestamps {
                browser_dispatch_time,
                renderer_main_thread_start_time,
            })
        }
        _ => None,
    };
    for event in &start_state.events {
        match &event.reason {
            VisibleTimeEventReason::TabSwitch(tab_switch) => record_tab_switch_histograms(
                &histograms,
                tab_switch_result,
                event.event_start_time,
                presentation_timestamp,
                tab_switch,
                renderer_timestamps,
            ),
            VisibleTimeEventReason::BfCacheRestore(_) => record_back_forward_cache_restore_metric(
                &histograms,
                event.event_start_time,
                presentation_timestamp,
            ),
        }
    }

    overwrite(state, None, None);
}

/// The clock of the system: time since the Unix epoch for `Time`, and time
/// since the first call for `TimeTicks`.
struct SystemClock;

fn process_start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

impl Clock for SystemClock {
    fn now(&self) -> Time {
        let since_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_start().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use chromium_mojom::ui::gfx::mojom::presentation_feedback::PresentationFeedback;
    use third_party_blink_s4::content_to_visible_time_request::{
        BfCacheRestoreReason, VisibleTimeEvent,
    };

    const BFCACHE_HISTOGRAM: &str = "BackForwardCache.Restore.NavigationToFirstPaint";
    const BROWSER_MAIN_THREAD_PHASE: &str =
        "Browser.Tabs.NoSavedFramesLoaded.SwitchPhaseDuration.BrowserMainThread";
    const BROWSER_TO_RENDERER_MAIN_THREAD_PHASE: &str =
        "Browser.Tabs.NoSavedFramesLoaded.SwitchPhaseDuration.BrowserToRendererMainThread";
    const RENDERER_MAIN_THREAD_TO_PRESENTATION_PHASE: &str =
        "Browser.Tabs.NoSavedFramesLoaded.SwitchPhaseDuration.RendererMainThreadToPresentation";

    const DURATION: fn() -> TimeDelta = || TimeDelta::from_millis(42);
    const OTHER_DURATION: fn() -> TimeDelta = || TimeDelta::from_millis(4242);
    const BROWSER_MAIN_THREAD_DURATION: fn() -> TimeDelta = || TimeDelta::from_millis(5);
    const BROWSER_TO_RENDERER_MAIN_THREAD_DURATION: fn() -> TimeDelta =
        || TimeDelta::from_millis(12);

    /// Combinations of tab states relevant to histogram recording.
    #[derive(Clone, Copy)]
    struct TabStateParams {
        has_saved_frames: bool,
        destination_is_loaded: bool,
        destination_is_frozen: bool,
        histogram_suffixes: [&'static str; 2],
        expects_phase_durations: bool,
    }

    const TAB_STATES_TO_TEST: [TabStateParams; 5] = [
        // WithSavedFrames
        TabStateParams {
            has_saved_frames: true,
            destination_is_loaded: true,
            destination_is_frozen: false,
            histogram_suffixes: ["WithSavedFrames", "FrozenState.Loaded_Unfrozen"],
            expects_phase_durations: false,
        },
        // Loaded and frozen, with saved frames.
        TabStateParams {
            has_saved_frames: true,
            destination_is_loaded: true,
            destination_is_frozen: true,
            histogram_suffixes: ["WithSavedFrames", "FrozenState.Loaded_Frozen"],
            expects_phase_durations: false,
        },
        // NoSavedFrames_Loaded
        TabStateParams {
            has_saved_frames: false,
            destination_is_loaded: true,
            destination_is_frozen: false,
            histogram_suffixes: ["NoSavedFrames_Loaded", "FrozenState.Loaded_Unfrozen"],
            expects_phase_durations: true,
        },
        // Loaded and frozen, without saved frames.
        TabStateParams {
            has_saved_frames: false,
            destination_is_loaded: true,
            destination_is_frozen: true,
            histogram_suffixes: ["NoSavedFrames_Loaded", "FrozenState.Loaded_Frozen"],
            expects_phase_durations: true,
        },
        // NoSavedFrames_NotLoaded
        TabStateParams {
            has_saved_frames: false,
            destination_is_loaded: false,
            destination_is_frozen: false,
            histogram_suffixes: ["NoSavedFrames_NotLoaded", "FrozenState.NotLoaded"],
            expects_phase_durations: false,
        },
    ];

    /// The fixture of `ContentToVisibleTimeReporterTest`. Each test runs once for
    /// every entry of `TAB_STATES_TO_TEST`.
    struct Fixture {
        clock: TestClock,
        reporter: ContentToVisibleTimeReporter,
        histograms: Histograms,
        tab_state: TabStateParams,
        duration_histograms: Vec<String>,
        incomplete_duration_histograms: Vec<String>,
        result_histograms: Vec<String>,
    }

    fn for_each_tab_state(test: impl Fn(Fixture)) {
        for tab_state in TAB_STATES_TO_TEST {
            test(Fixture::new(tab_state));
        }
    }

    fn add_expected_histogram_variants(
        tab_state: &TabStateParams,
        histogram_name: &str,
        names: &mut Vec<String>,
    ) {
        names.push(histogram_name.to_owned());
        for suffix in tab_state.histogram_suffixes {
            names.push(format!("{histogram_name}.{suffix}"));
        }
    }

    const ALL_HISTOGRAMS: [&str; 25] = [
        "Browser.Tabs.TotalSwitchDuration3",
        "Browser.Tabs.TotalSwitchDuration3.WithSavedFrames",
        "Browser.Tabs.TotalSwitchDuration3.NoSavedFrames_Loaded",
        "Browser.Tabs.TotalSwitchDuration3.NoSavedFrames_NotLoaded",
        "Browser.Tabs.TotalSwitchDuration3.FrozenState.Loaded_Frozen",
        "Browser.Tabs.TotalSwitchDuration3.FrozenState.Loaded_Unfrozen",
        "Browser.Tabs.TotalSwitchDuration3.FrozenState.NotLoaded",
        "Browser.Tabs.TotalIncompleteSwitchDuration3",
        "Browser.Tabs.TotalIncompleteSwitchDuration3.WithSavedFrames",
        "Browser.Tabs.TotalIncompleteSwitchDuration3.NoSavedFrames_Loaded",
        "Browser.Tabs.TotalIncompleteSwitchDuration3.NoSavedFrames_NotLoaded",
        "Browser.Tabs.TotalIncompleteSwitchDuration3.FrozenState.Loaded_Frozen",
        "Browser.Tabs.TotalIncompleteSwitchDuration3.FrozenState.Loaded_Unfrozen",
        "Browser.Tabs.TotalIncompleteSwitchDuration3.FrozenState.NotLoaded",
        "Browser.Tabs.TabSwitchResult3",
        "Browser.Tabs.TabSwitchResult3.WithSavedFrames",
        "Browser.Tabs.TabSwitchResult3.NoSavedFrames_Loaded",
        "Browser.Tabs.TabSwitchResult3.NoSavedFrames_NotLoaded",
        "Browser.Tabs.TabSwitchResult3.FrozenState.Loaded_Frozen",
        "Browser.Tabs.TabSwitchResult3.FrozenState.Loaded_Unfrozen",
        "Browser.Tabs.TabSwitchResult3.FrozenState.NotLoaded",
        BROWSER_MAIN_THREAD_PHASE,
        BROWSER_TO_RENDERER_MAIN_THREAD_PHASE,
        RENDERER_MAIN_THREAD_TO_PRESENTATION_PHASE,
        // Non-tab switch.
        BFCACHE_HISTOGRAM,
    ];

    impl Fixture {
        fn new(tab_state: TabStateParams) -> Self {
            let clock = TestClock::default();
            let histograms = Histograms::default();
            let reporter = ContentToVisibleTimeReporter::with_clock_and_histograms(
                Rc::new(clock.clone()),
                histograms.clone(),
            );
            let mut duration_histograms = Vec::new();
            let mut incomplete_duration_histograms = Vec::new();
            let mut result_histograms = Vec::new();
            add_expected_histogram_variants(
                &tab_state,
                "Browser.Tabs.TotalSwitchDuration3",
                &mut duration_histograms,
            );
            add_expected_histogram_variants(
                &tab_state,
                "Browser.Tabs.TotalIncompleteSwitchDuration3",
                &mut incomplete_duration_histograms,
            );
            add_expected_histogram_variants(
                &tab_state,
                "Browser.Tabs.TabSwitchResult3",
                &mut result_histograms,
            );
            let fixture = Self {
                clock,
                reporter,
                histograms,
                tab_state,
                duration_histograms,
                incomplete_duration_histograms,
                result_histograms,
            };
            // Expect all histograms to be empty.
            fixture.expect_histograms_empty_except(&[]);
            fixture
        }

        fn now(&self) -> TimeTicks {
            self.clock.now_ticks()
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.clock.advance(delta);
        }

        fn create_tab_switch_event(&self, start_time: TimeTicks) -> VisibleTimeEvent {
            VisibleTimeEvent {
                event_start_time: start_time,
                reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason {
                    destination_is_loaded: self.tab_state.destination_is_loaded,
                    had_saved_frame_at_start: self.tab_state.has_saved_frames,
                    destination_is_frozen: self.tab_state.destination_is_frozen,
                }),
            }
        }

        fn create_bfcache_restore_event(&self, start_time: TimeTicks) -> VisibleTimeEvent {
            VisibleTimeEvent {
                event_start_time: start_time,
                reason: VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason),
            }
        }

        fn request(events: Vec<VisibleTimeEvent>) -> RecordContentToVisibleTimeRequest {
            RecordContentToVisibleTimeRequest {
                events,
                browser_dispatch_time: None,
            }
        }

        /// Checks that every histogram of `ALL_HISTOGRAMS` that is not in
        /// `with_values` has no sample.
        fn expect_histograms_empty_except(&self, with_values: &[String]) {
            let unexpected: Vec<&str> = ALL_HISTOGRAMS
                .iter()
                .copied()
                .filter(|name| !with_values.iter().any(|value| value == name))
                .collect();
            self.expect_total_samples(&unexpected, 0);
        }

        fn expect_total_samples(&self, names: &[impl AsRef<str>], expected: usize) {
            for name in names {
                assert_eq!(
                    self.histograms.total(name.as_ref()),
                    expected,
                    "samples in {}",
                    name.as_ref()
                );
            }
        }

        fn expect_time_bucket_counts(
            &self,
            names: &[impl AsRef<str>],
            value: TimeDelta,
            count: usize,
        ) {
            for name in names {
                assert_eq!(
                    self.histograms.count(name.as_ref(), value.in_millis()),
                    count,
                    "time samples of {} in {}",
                    value.in_millis(),
                    name.as_ref()
                );
            }
        }

        fn expect_result_bucket_counts(
            &self,
            names: &[impl AsRef<str>],
            value: TabSwitchResult,
            count: usize,
        ) {
            for name in names {
                assert_eq!(
                    self.histograms.count(name.as_ref(), value as i64),
                    count,
                    "result samples of {:?} in {}",
                    value,
                    name.as_ref()
                );
            }
        }
    }

    fn frame_at(timestamp: TimeTicks) -> FrameTimingDetails {
        FrameTimingDetails {
            presentation_feedback: PresentationFeedback {
                timestamp,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn concat(parts: &[&[String]]) -> Vec<String> {
        parts.iter().flat_map(|part| part.iter().cloned()).collect()
    }

    // Time is properly recorded to histogram if we have a proper matching
    // TabWasShown and callback execution.
    #[test]
    fn time_is_recorded() {
        for_each_tab_state(|f| {
            let start = f.now();
            let callback = f.reporter.tab_was_shown(
                Fixture::request(vec![f.create_tab_switch_event(start)]),
                None,
            );
            let end = start + DURATION();
            callback(&frame_at(end));

            let expected = concat(&[&f.duration_histograms, &f.result_histograms]);
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.duration_histograms, 1);
            f.expect_time_bucket_counts(&f.duration_histograms, DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Success, 1);
        });
    }

    // An incomplete tab switch is reported when no frame is shown before a tab is
    // hidden.
    #[test]
    fn hide_before_present_frame() {
        for_each_tab_state(|f| {
            let start1 = f.now();
            let callback1 = f.reporter.tab_was_shown(
                Fixture::request(vec![f.create_tab_switch_event(start1)]),
                None,
            );

            f.fast_forward_by(DURATION());
            f.reporter.tab_was_hidden();

            let mut expected = concat(&[&f.result_histograms, &f.incomplete_duration_histograms]);
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.incomplete_duration_histograms, 1);
            f.expect_time_bucket_counts(&f.incomplete_duration_histograms, DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Incomplete, 1);

            let start2 = f.now();
            let callback2 = f.reporter.tab_was_shown(
                Fixture::request(vec![f.create_tab_switch_event(start2)]),
                None,
            );

            // Now the tab switch completes, and adds a duration histogram.
            let end2 = start2 + OTHER_DURATION();
            callback1(&frame_at(end2));
            callback2(&frame_at(end2));

            expected.extend(f.duration_histograms.iter().cloned());
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.incomplete_duration_histograms, 1);
            f.expect_time_bucket_counts(&f.incomplete_duration_histograms, DURATION(), 1);
            f.expect_total_samples(&f.duration_histograms, 1);
            f.expect_time_bucket_counts(&f.duration_histograms, OTHER_DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 2);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Incomplete, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Success, 1);
        });
    }

    // If TabWasHidden is not called an incomplete tab switch is reported.
    #[test]
    fn missing_tab_was_hidden() {
        for_each_tab_state(|f| {
            let start1 = f.now();
            let callback1 = f.reporter.tab_was_shown(
                Fixture::request(vec![f.create_tab_switch_event(start1)]),
                None,
            );

            f.fast_forward_by(DURATION());

            f.expect_histograms_empty_except(&[]);

            let start2 = f.now();
            let callback2 = f.reporter.tab_was_shown(
                Fixture::request(vec![f.create_tab_switch_event(start2)]),
                None,
            );
            let end2 = start2 + OTHER_DURATION();
            callback1(&frame_at(end2));
            callback2(&frame_at(end2));

            // IncompleteDuration should be logged for the first TabWasShown, and Duration
            // for the second.
            let expected = concat(&[
                &f.duration_histograms,
                &f.result_histograms,
                &f.incomplete_duration_histograms,
            ]);
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.incomplete_duration_histograms, 1);
            f.expect_time_bucket_counts(&f.incomplete_duration_histograms, DURATION(), 1);
            f.expect_total_samples(&f.duration_histograms, 1);
            f.expect_time_bucket_counts(&f.duration_histograms, OTHER_DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 2);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::MissedTabHide, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Success, 1);
        });
    }

    // Time is properly recorded to histogram when we have bfcache restore event.
    #[test]
    fn bfcache_restore_time_is_recorded() {
        for_each_tab_state(|f| {
            let start = f.now();
            let callback = f.reporter.tab_was_shown(
                Fixture::request(vec![f.create_bfcache_restore_event(start)]),
                None,
            );
            let end = start + DURATION();
            callback(&frame_at(end));

            f.expect_histograms_empty_except(&names(&[BFCACHE_HISTOGRAM]));

            // Bfcache restore.
            f.expect_total_samples(&[BFCACHE_HISTOGRAM], 1);
            f.expect_time_bucket_counts(&[BFCACHE_HISTOGRAM], DURATION(), 1);
        });
    }

    // Time is properly recorded to histogram when we have unoccluded event
    // and some other events too.
    #[test]
    fn multiple_events() {
        for_each_tab_state(|f| {
            // BFCacheRestore happens kDuration msec after tab switch. Frame is presented
            // kOtherDuration msec after that. Each metric should log the difference
            // between `end` and its individual start time.
            let start = f.now();
            let start2 = start + DURATION();
            let end = start + DURATION() + OTHER_DURATION();

            let callback = f.reporter.tab_was_shown(
                Fixture::request(vec![
                    f.create_tab_switch_event(start),
                    f.create_bfcache_restore_event(start2),
                ]),
                None,
            );

            callback(&frame_at(end));

            let expected = concat(&[
                &[BFCACHE_HISTOGRAM.to_owned()],
                &f.duration_histograms,
                &f.result_histograms,
            ]);
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.duration_histograms, 1);
            f.expect_time_bucket_counts(&f.duration_histograms, DURATION() + OTHER_DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Success, 1);

            // Bfcache restore.
            f.expect_total_samples(&[BFCACHE_HISTOGRAM], 1);
            f.expect_time_bucket_counts(&[BFCACHE_HISTOGRAM], OTHER_DURATION(), 1);
        });
    }

    // Incomplete time is only recorded to tab switch histogram when we have
    // unoccluded event and some other events too.
    #[test]
    fn multiple_events_hide_before_present_frame() {
        for_each_tab_state(|f| {
            let start = f.now();
            let callback1 = f.reporter.tab_was_shown(
                Fixture::request(vec![
                    f.create_tab_switch_event(start),
                    f.create_bfcache_restore_event(start),
                ]),
                None,
            );

            f.fast_forward_by(DURATION());
            f.reporter.tab_was_hidden();

            let mut expected = concat(&[&f.result_histograms, &f.incomplete_duration_histograms]);
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.incomplete_duration_histograms, 1);
            f.expect_time_bucket_counts(&f.incomplete_duration_histograms, DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Incomplete, 1);

            let start2 = f.now();
            let callback2 = f.reporter.tab_was_shown(
                Fixture::request(vec![
                    f.create_tab_switch_event(start2),
                    f.create_bfcache_restore_event(start2),
                ]),
                None,
            );

            // Now the tab switch completes, and adds a duration histogram.
            let end2 = start2 + OTHER_DURATION();
            callback1(&frame_at(end2));
            callback2(&frame_at(end2));

            expected.push(BFCACHE_HISTOGRAM.to_owned());
            expected.extend(f.duration_histograms.iter().cloned());
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.incomplete_duration_histograms, 1);
            f.expect_time_bucket_counts(&f.incomplete_duration_histograms, DURATION(), 1);
            f.expect_total_samples(&f.duration_histograms, 1);
            f.expect_time_bucket_counts(&f.duration_histograms, OTHER_DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 2);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Incomplete, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Success, 1);

            // Bfcache restore.
            f.expect_total_samples(&[BFCACHE_HISTOGRAM], 1);
            f.expect_time_bucket_counts(&[BFCACHE_HISTOGRAM], OTHER_DURATION(), 1);
        });
    }

    // If TabWasHidden is not called an incomplete tab switch is reported, but other
    // events ignore it.
    #[test]
    fn multiple_events_missing_tab_was_hidden() {
        for_each_tab_state(|f| {
            let start1 = f.now();
            let callback1 = f.reporter.tab_was_shown(
                Fixture::request(vec![
                    f.create_tab_switch_event(start1),
                    f.create_bfcache_restore_event(start1),
                ]),
                None,
            );

            f.fast_forward_by(DURATION());

            f.expect_histograms_empty_except(&[]);

            let start2 = f.now();
            let callback2 = f.reporter.tab_was_shown(
                Fixture::request(vec![
                    f.create_tab_switch_event(start2),
                    f.create_bfcache_restore_event(start2),
                ]),
                None,
            );
            let end2 = start2 + OTHER_DURATION();
            callback1(&frame_at(end2));
            callback2(&frame_at(end2));

            // IncompleteDuration should be logged for the first TabWasShown, and Duration
            // for the second. kBfcacheRestoreHistogram should be logged only for the
            // second.
            let expected = concat(&[
                &[BFCACHE_HISTOGRAM.to_owned()],
                &f.duration_histograms,
                &f.result_histograms,
                &f.incomplete_duration_histograms,
            ]);
            f.expect_histograms_empty_except(&expected);

            // Duration.
            f.expect_total_samples(&f.incomplete_duration_histograms, 1);
            f.expect_time_bucket_counts(&f.incomplete_duration_histograms, DURATION(), 1);
            f.expect_total_samples(&f.duration_histograms, 1);
            f.expect_time_bucket_counts(&f.duration_histograms, OTHER_DURATION(), 1);

            // Result.
            f.expect_total_samples(&f.result_histograms, 2);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::MissedTabHide, 1);
            f.expect_result_bucket_counts(&f.result_histograms, TabSwitchResult::Success, 1);

            // Bfcache restore.
            f.expect_total_samples(&[BFCACHE_HISTOGRAM], 1);
            f.expect_time_bucket_counts(&[BFCACHE_HISTOGRAM], OTHER_DURATION(), 1);
        });
    }

    #[test]
    fn both_reasons_metric() {
        for_each_tab_state(|f| {
            // Returns the samples that were recorded since `before`.
            let new_samples = |before: usize| -> Vec<i64> {
                f.histograms.samples(BOTH_REASONS_HISTOGRAM)[before..].to_vec()
            };

            let before = f.histograms.total(BOTH_REASONS_HISTOGRAM);
            let _callback = f.reporter.tab_was_shown(
                Fixture::request(vec![
                    VisibleTimeEvent {
                        event_start_time: f.now(),
                        reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason::default()),
                    },
                    VisibleTimeEvent {
                        event_start_time: f.now(),
                        reason: VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason),
                    },
                ]),
                None,
            );
            assert_eq!(new_samples(before), vec![1]);

            let before = f.histograms.total(BOTH_REASONS_HISTOGRAM);
            let _callback = f.reporter.tab_was_shown(
                Fixture::request(vec![VisibleTimeEvent {
                    event_start_time: f.now(),
                    reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason::default()),
                }]),
                None,
            );
            assert_eq!(new_samples(before), vec![0]);

            let before = f.histograms.total(BOTH_REASONS_HISTOGRAM);
            let _callback = f.reporter.tab_was_shown(
                Fixture::request(vec![VisibleTimeEvent {
                    event_start_time: f.now(),
                    reason: VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason),
                }]),
                None,
            );
            assert_eq!(new_samples(before), vec![0]);

            let before = f.histograms.total(BOTH_REASONS_HISTOGRAM);
            let _callback = f.reporter.tab_was_shown(Fixture::request(vec![]), None);
            assert_eq!(new_samples(before), vec![0]);
        });
    }

    fn renderer_request(event: VisibleTimeEvent) -> RecordContentToVisibleTimeRequest {
        RecordContentToVisibleTimeRequest {
            browser_dispatch_time: Some(event.event_start_time + BROWSER_MAIN_THREAD_DURATION()),
            events: vec![event],
        }
    }

    /// When the renderer main thread starts handling the WasShown IPC that
    /// carries a request created by `renderer_request` for a tab switch starting
    /// at `start_time`.
    fn renderer_main_thread_start_time(start_time: TimeTicks) -> TimeTicks {
        start_time + BROWSER_MAIN_THREAD_DURATION() + BROWSER_TO_RENDERER_MAIN_THREAD_DURATION()
    }

    #[test]
    fn phase_durations_recorded_only_on_successful_no_saved_frames_loaded_presentation() {
        for_each_tab_state(|f| {
            let phase_histograms = [
                BROWSER_MAIN_THREAD_PHASE,
                BROWSER_TO_RENDERER_MAIN_THREAD_PHASE,
                RENDERER_MAIN_THREAD_TO_PRESENTATION_PHASE,
            ];

            // 1. Incomplete tab switch (hidden before presentation) does not emit phase
            // durations.
            let start1 = f.now();
            let callback1 = f.reporter.tab_was_shown(
                renderer_request(f.create_tab_switch_event(start1)),
                Some(renderer_main_thread_start_time(start1)),
            );

            f.fast_forward_by(DURATION());
            f.reporter.tab_was_hidden();

            let mut expected = concat(&[&f.result_histograms, &f.incomplete_duration_histograms]);
            f.expect_histograms_empty_except(&expected);

            // 2. Missed tab hide (second `TabWasShown` before presentation) does not emit
            // phase durations.
            let start2 = f.now();
            let callback2 = f.reporter.tab_was_shown(
                renderer_request(f.create_tab_switch_event(start2)),
                Some(renderer_main_thread_start_time(start2)),
            );

            f.fast_forward_by(DURATION());

            let start3 = f.now();
            let callback3 = f.reporter.tab_was_shown(
                renderer_request(f.create_tab_switch_event(start3)),
                Some(renderer_main_thread_start_time(start3)),
            );
            f.expect_histograms_empty_except(&expected);

            // Running invalidated callbacks from aborted switches is a no-op.
            let details = frame_at(start3 + OTHER_DURATION());
            callback1(&details);
            callback2(&details);
            f.expect_histograms_empty_except(&expected);

            // 3. Successful presentation emits phase durations iff the tab is loaded and
            // had no saved frames at start. The phases add up to the total duration.
            callback3(&details);

            expected.extend(f.duration_histograms.iter().cloned());
            let expects_phases = f.tab_state.expects_phase_durations;
            if expects_phases {
                expected.extend(phase_histograms.iter().map(|name| (*name).to_owned()));
            }
            f.expect_histograms_empty_except(&expected);

            if expects_phases {
                f.expect_total_samples(&phase_histograms, 1);
                f.expect_time_bucket_counts(
                    &[BROWSER_MAIN_THREAD_PHASE],
                    BROWSER_MAIN_THREAD_DURATION(),
                    1,
                );
                f.expect_time_bucket_counts(
                    &[BROWSER_TO_RENDERER_MAIN_THREAD_PHASE],
                    BROWSER_TO_RENDERER_MAIN_THREAD_DURATION(),
                    1,
                );
                f.expect_time_bucket_counts(
                    &[RENDERER_MAIN_THREAD_TO_PRESENTATION_PHASE],
                    OTHER_DURATION()
                        - BROWSER_MAIN_THREAD_DURATION()
                        - BROWSER_TO_RENDERER_MAIN_THREAD_DURATION(),
                    1,
                );
            }
        });
    }
}
