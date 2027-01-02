// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/services/playback_events_recorder.h` and `.cc`.
//!
//! The recorder receives the playback events of a renderer, and records them
//! as user actions with their times. Each event is recorded with the time of
//! the clock of the recorder, as `base::TimeTicks::Now()` in C++.
//!
//! The mojom interface `PlaybackEventsRecorder` of `playback_events_recorder.mojom`
//! is not generated into `chromium-mojom`, so its trait is written in this
//! module with the same methods.

use crate::self_owned::make_self_owned;
use crate::user_metrics::record_computed_action_at;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_mojom::bindings::PendingReceiver;
use media_base_s4::status::StatusCodes;
use media_base_s5::pipeline_status::{PipelineStatistics, PipelineStatus};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use ui_gfx_s1::geometry::size::Size;

/// The generated trait of `media.mojom.PlaybackEventsRecorder`.
pub mod mojom {
    use super::{PipelineStatistics, PipelineStatus, Size};

    /// The calls that the renderer sends to the recorder.
    pub trait PlaybackEventsRecorder {
        fn on_playing(&self);
        fn on_paused(&self);
        fn on_seeking(&self);
        fn on_ended(&self);
        fn on_buffering(&self);
        fn on_buffering_complete(&self);
        fn on_error(&self, status: &PipelineStatus);
        fn on_natural_size_changed(&self, size: &Size);
        fn on_pipeline_statistics(&self, stats: &PipelineStatistics);
    }
}

/// `kBitrateReportPeriod`.
const BITRATE_REPORT_PERIOD: TimeDelta = TimeDelta::from_secs(5);

/// The action name of an event: `WebEngine.Media.<name>`.
fn action_name(name: &str) -> String {
    format!("WebEngine.Media.{name}")
}

/// The action name of an event with a value: `WebEngine.Media.<name>:<value>`.
fn action_name_with_value(name: &str, value: i64) -> String {
    format!("WebEngine.Media.{name}:{value}")
}

/// `RecordEventWithValueAt`: records the event `WebEngine.Media.<name>:<value>`
/// at `time`.
fn record_event_with_value_at(name: &str, value: i64, time: TimeTicks) {
    record_computed_action_at(&action_name_with_value(name, value), time);
}

/// `RecordEventWithValue`: records the event with the time of `clock`.
fn record_event_with_value(clock: &dyn Clock, name: &str, value: i64) {
    record_event_with_value_at(name, value, clock.now_ticks());
}

/// An action that is recorded after the state of the recorder is released.
type PendingAction = (String, TimeTicks);

/// Records the pending actions in order. The callbacks that receive them run
/// here, with no borrow of the recorder held.
fn record_all(actions: Vec<PendingAction>) {
    for (action, time) in actions {
        record_computed_action_at(&action, time);
    }
}

/// The time of `base::TimeTicks::Now()`, from a process-wide origin. The
/// system clock is used for `Time`.
struct SystemClock;

static TICKS_ORIGIN: OnceLock<std::time::Instant> = OnceLock::new();

impl Clock for SystemClock {
    fn now(&self) -> Time {
        match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(since_epoch) => {
                let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
                Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
            }
            Err(_) => Time::UNIX_EPOCH,
        }
    }

    fn now_ticks(&self) -> TimeTicks {
        let origin = TICKS_ORIGIN.get_or_init(std::time::Instant::now);
        let micros = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `PlaybackEventsRecorder::BitrateEstimator`: the bitrate of the audio and
/// the video, over periods of five seconds. The counts are `size_t` in C++, and
/// the arithmetic wraps as it does there.
#[derive(Default)]
struct BitrateEstimator {
    time_elapsed: TimeDelta,
    audio_bytes: u64,
    video_bytes: u64,
    last_stats: Option<PipelineStatistics>,
    last_stats_time: TimeTicks,
}

impl BitrateEstimator {
    /// `Update`: adds the bytes since the last statistics, and returns the
    /// bitrate actions when a period has ended. `now` is the time of the
    /// statistics.
    fn update(&mut self, stats: &PipelineStatistics, now: TimeTicks) -> Vec<PendingAction> {
        let mut actions = Vec::new();
        // The statistics come from a renderer, and they are used only to record
        // metrics, so they are trusted as in the C++ code.
        if let Some(last_stats) = self.last_stats {
            self.time_elapsed += now - self.last_stats_time;
            self.audio_bytes = self.audio_bytes.wrapping_add(
                stats
                    .audio_bytes_decoded
                    .wrapping_sub(last_stats.audio_bytes_decoded),
            );
            self.video_bytes = self.video_bytes.wrapping_add(
                stats
                    .video_bytes_decoded
                    .wrapping_sub(last_stats.video_bytes_decoded),
            );
            if self.time_elapsed >= BITRATE_REPORT_PERIOD {
                // The period is at least five seconds, so the divisor is not zero.
                let elapsed_millis = self.time_elapsed.in_millis() as u64;
                let audio_bitrate_kbps = 8u64.wrapping_mul(self.audio_bytes) / elapsed_millis;
                actions.push((
                    action_name_with_value("AudioBitrate", audio_bitrate_kbps as i64),
                    now,
                ));

                let video_bitrate_kbps = 8u64.wrapping_mul(self.video_bytes) / elapsed_millis;
                actions.push((
                    action_name_with_value("VideoBitrate", video_bitrate_kbps as i64),
                    now,
                ));

                self.time_elapsed = TimeDelta::default();
                self.audio_bytes = 0;
                self.video_bytes = 0;
            }
        }

        self.last_stats = Some(*stats);
        self.last_stats_time = now;
        actions
    }

    /// `OnPause`: the next statistics start a new period.
    fn on_pause(&mut self) {
        self.last_stats = None;
    }
}

/// The state of the buffering, as the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BufferingState {
    InitialBuffering,
    Buffering,
    Buffered,
}

/// The state of a recorder that the calls change.
struct State {
    buffering_state: BufferingState,
    buffering_start_time: TimeTicks,
    last_buffering_end_time: TimeTicks,
    bitrate_estimator: BitrateEstimator,
}

/// `PlaybackEventsRecorder`: records the playback events of a renderer.
pub struct PlaybackEventsRecorder {
    clock: Rc<dyn Clock>,
    state: RefCell<State>,
}

impl Default for PlaybackEventsRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackEventsRecorder {
    /// The constructor, which reads the system clock.
    pub fn new() -> Self {
        Self::with_clock(Rc::new(SystemClock))
    }

    /// A recorder that reads the times from `clock`.
    pub fn with_clock(clock: Rc<dyn Clock>) -> Self {
        Self {
            clock,
            state: RefCell::new(State {
                buffering_state: BufferingState::InitialBuffering,
                buffering_start_time: TimeTicks::default(),
                last_buffering_end_time: TimeTicks::default(),
                bitrate_estimator: BitrateEstimator::default(),
            }),
        }
    }

    /// `PlaybackEventsRecorder::Create`: serves a new recorder on `receiver`,
    /// until the remote end is dropped.
    pub fn create(receiver: PendingReceiver<dyn mojom::PlaybackEventsRecorder>) {
        let target: Rc<dyn mojom::PlaybackEventsRecorder> = Rc::new(PlaybackEventsRecorder::new());
        make_self_owned(receiver, target);
    }
}

impl mojom::PlaybackEventsRecorder for PlaybackEventsRecorder {
    fn on_playing(&self) {
        record_all(vec![(action_name("Playing"), self.clock.now_ticks())]);
    }

    fn on_paused(&self) {
        let now = self.clock.now_ticks();
        {
            let mut state = self.state.borrow_mut();
            state.bitrate_estimator.on_pause();
        }
        record_all(vec![(action_name("Pause"), now)]);
    }

    fn on_seeking(&self) {
        self.state.borrow_mut().buffering_state = BufferingState::InitialBuffering;
    }

    fn on_ended(&self) {
        record_all(vec![(action_name("Ended"), self.clock.now_ticks())]);
    }

    fn on_buffering(&self) {
        let now = self.clock.now_ticks();
        {
            let mut state = self.state.borrow_mut();
            // `CHECK(buffering_state_ == kBuffered, NotFatalUntil::M163)`. The
            // check is not fatal until M163: a call in the wrong order is
            // handled as below, and nothing stops the process.
            state.buffering_start_time = now;
            state.buffering_state = BufferingState::Buffering;
            state.bitrate_estimator.on_pause();
        }
    }

    fn on_buffering_complete(&self) {
        let now = self.clock.now_ticks();
        let actions = {
            let mut state = self.state.borrow_mut();
            let mut actions = Vec::new();
            if state.buffering_state == BufferingState::Buffering {
                let time_between_buffering =
                    state.buffering_start_time - state.last_buffering_end_time;
                actions.push((
                    action_name_with_value(
                        "PlayTimeBeforeAutoPause",
                        time_between_buffering.in_millis(),
                    ),
                    now,
                ));

                let buffering_user_time = now - state.buffering_start_time;
                actions.push((
                    action_name_with_value("AutoPauseTime", buffering_user_time.in_millis()),
                    now,
                ));
            }

            state.buffering_state = BufferingState::Buffered;
            state.last_buffering_end_time = now;
            actions
        };
        record_all(actions);
    }

    fn on_error(&self, status: &PipelineStatus) {
        // The C++ code records the numeric code. The status gives its code only
        // when it is one of the known codes. An unknown code is not recorded.
        let Some(code) = status.code() else {
            return;
        };
        record_event_with_value(
            self.clock.as_ref(),
            "Error",
            i64::from(code.to_status_code()),
        );
    }

    fn on_natural_size_changed(&self, size: &Size) {
        let now = self.clock.now_ticks();
        // The width and the height share one number, as in the C++ code.
        let encoded_video_resolution = (size.width() << 16) | size.height();
        record_all(vec![(
            format!("WebEngine.Media.VideoResolution:{encoded_video_resolution}"),
            now,
        )]);
    }

    fn on_pipeline_statistics(&self, stats: &PipelineStatistics) {
        let now = self.clock.now_ticks();
        let actions = self.state.borrow_mut().bitrate_estimator.update(stats, now);
        record_all(actions);
    }
}

#[cfg(test)]
mod tests {
    use super::mojom::PlaybackEventsRecorder as _;
    use super::*;
    use crate::self_owned::live_count;
    use crate::user_metrics::{add_action_callback, remove_action_callback, ActionCallback};
    use chromium_base::time::TestClock;
    use chromium_mojom::bindings;
    use media_base_s5::pipeline_status::PipelineStatusCodes;
    use std::cell::RefCell;

    const SECOND: TimeDelta = TimeDelta::from_secs(1);

    /// The actions of one test: each action name and its time.
    struct Fixture {
        clock: TestClock,
        recorder: PlaybackEventsRecorder,
        recorded: Rc<RefCell<Vec<(String, TimeTicks)>>>,
        callback: ActionCallback,
        time_base: TimeTicks,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = TestClock::default();
            let recorder = PlaybackEventsRecorder::with_clock(Rc::new(clock.clone()));
            let recorded = Rc::new(RefCell::new(Vec::new()));
            let sink = recorded.clone();
            let callback: ActionCallback = Rc::new(move |name: &str, time: TimeTicks| {
                sink.borrow_mut().push((name.to_string(), time));
            });
            add_action_callback(callback.clone());
            let time_base = clock.clone().now_ticks();
            Self {
                clock,
                recorder,
                recorded,
                callback,
                time_base,
            }
        }

        fn advance(&self, delta: TimeDelta) {
            self.clock.clone().advance(delta);
        }

        /// Checks the recorded actions in order, as the C++ `ExpectEvents`.
        fn expect_events(&self, expected: &[(TimeTicks, &str)]) {
            let recorded = self.recorded.borrow();
            assert_eq!(recorded.len(), expected.len());
            for (actual, (time, name)) in recorded.iter().zip(expected) {
                assert_eq!(actual.1, *time);
                assert_eq!(actual.0, *name);
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            remove_action_callback(&self.callback);
        }
    }

    #[test]
    fn play_and_pause() {
        let f = Fixture::new();
        f.recorder.on_natural_size_changed(&Size::new(640, 480));
        f.recorder.on_playing();
        f.advance(TimeDelta::from_secs(2));
        f.recorder.on_paused();

        // VideoResolution is (640 << 16) + 480.
        f.expect_events(&[
            (f.time_base, "WebEngine.Media.VideoResolution:41943520"),
            (f.time_base, "WebEngine.Media.Playing"),
            (
                f.time_base + TimeDelta::from_secs(2),
                "WebEngine.Media.Pause",
            ),
        ]);
    }

    #[test]
    fn error() {
        let f = Fixture::new();
        f.recorder.on_playing();
        f.advance(TimeDelta::from_secs(2));
        let status = PipelineStatus::from_code(PipelineStatusCodes::PipelineErrorDecode);
        f.recorder.on_error(&status);

        f.expect_events(&[
            (f.time_base, "WebEngine.Media.Playing"),
            (
                f.time_base + TimeDelta::from_secs(2),
                "WebEngine.Media.Error:3",
            ),
        ]);
    }

    #[test]
    fn buffering() {
        let f = Fixture::new();
        f.recorder.on_playing();
        f.recorder.on_buffering_complete();
        f.advance(TimeDelta::from_secs(2));
        f.recorder.on_buffering();
        f.advance(TimeDelta::from_secs(3));
        f.recorder.on_buffering_complete();

        f.expect_events(&[
            (f.time_base, "WebEngine.Media.Playing"),
            (
                f.time_base + TimeDelta::from_secs(5),
                "WebEngine.Media.PlayTimeBeforeAutoPause:2000",
            ),
            (
                f.time_base + TimeDelta::from_secs(5),
                "WebEngine.Media.AutoPauseTime:3000",
            ),
        ]);
    }

    #[test]
    fn bitrate() {
        let f = Fixture::new();
        f.recorder.on_playing();
        f.recorder.on_buffering_complete();

        let mut stats = PipelineStatistics::default();
        f.recorder.on_pipeline_statistics(&stats);

        for _ in 0..5 {
            stats.audio_bytes_decoded += 5000;
            stats.video_bytes_decoded += 10000;
            f.advance(SECOND);
            f.recorder.on_pipeline_statistics(&stats);
        }

        f.expect_events(&[
            (f.time_base, "WebEngine.Media.Playing"),
            (
                f.time_base + TimeDelta::from_secs(5),
                "WebEngine.Media.AudioBitrate:40",
            ),
            (
                f.time_base + TimeDelta::from_secs(5),
                "WebEngine.Media.VideoBitrate:80",
            ),
        ]);
    }

    #[test]
    fn bitrate_after_pause() {
        let f = Fixture::new();
        f.recorder.on_playing();
        f.recorder.on_buffering_complete();

        let mut stats = PipelineStatistics::default();
        f.recorder.on_pipeline_statistics(&stats);

        for _ in 0..3 {
            stats.audio_bytes_decoded += 5000;
            stats.video_bytes_decoded += 10000;
            f.advance(SECOND);
            f.recorder.on_pipeline_statistics(&stats);
        }

        f.recorder.on_paused();
        f.advance(TimeDelta::from_secs(10));
        f.recorder.on_playing();

        for _ in 0..3 {
            stats.audio_bytes_decoded += 5000;
            stats.video_bytes_decoded += 10000;
            f.advance(SECOND);
            f.recorder.on_pipeline_statistics(&stats);
        }

        f.expect_events(&[
            (f.time_base, "WebEngine.Media.Playing"),
            (
                f.time_base + TimeDelta::from_secs(3),
                "WebEngine.Media.Pause",
            ),
            (
                f.time_base + TimeDelta::from_secs(13),
                "WebEngine.Media.Playing",
            ),
            (
                f.time_base + TimeDelta::from_secs(16),
                "WebEngine.Media.AudioBitrate:40",
            ),
            (
                f.time_base + TimeDelta::from_secs(16),
                "WebEngine.Media.VideoBitrate:80",
            ),
        ]);
    }

    #[test]
    fn bitrate_after_buffering() {
        let f = Fixture::new();
        f.recorder.on_playing();
        f.recorder.on_buffering_complete();

        let mut stats = PipelineStatistics::default();
        f.recorder.on_pipeline_statistics(&stats);

        for _ in 0..3 {
            stats.audio_bytes_decoded += 5000;
            stats.video_bytes_decoded += 10000;
            f.advance(SECOND);
            f.recorder.on_pipeline_statistics(&stats);
        }

        f.recorder.on_buffering();
        f.advance(TimeDelta::from_secs(10));
        f.recorder.on_buffering_complete();

        for _ in 0..3 {
            stats.audio_bytes_decoded += 5000;
            stats.video_bytes_decoded += 10000;
            f.advance(SECOND);
            f.recorder.on_pipeline_statistics(&stats);
        }

        f.expect_events(&[
            (f.time_base, "WebEngine.Media.Playing"),
            (
                f.time_base + TimeDelta::from_secs(13),
                "WebEngine.Media.PlayTimeBeforeAutoPause:3000",
            ),
            (
                f.time_base + TimeDelta::from_secs(13),
                "WebEngine.Media.AutoPauseTime:10000",
            ),
            (
                f.time_base + TimeDelta::from_secs(16),
                "WebEngine.Media.AudioBitrate:40",
            ),
            (
                f.time_base + TimeDelta::from_secs(16),
                "WebEngine.Media.VideoBitrate:80",
            ),
        ]);
    }

    #[test]
    fn natural_size_encodes_both_dimensions() {
        let f = Fixture::new();
        f.recorder.on_natural_size_changed(&Size::new(1, 2));
        f.expect_events(&[(f.time_base, "WebEngine.Media.VideoResolution:65538")]);
    }

    #[test]
    fn seeking_starts_the_initial_buffering_again() {
        let f = Fixture::new();
        f.recorder.on_playing();
        f.recorder.on_buffering_complete();
        f.recorder.on_seeking();
        // After a seek the buffering is initial, so a buffering complete
        // records nothing for the earlier buffering.
        f.advance(SECOND);
        f.recorder.on_buffering_complete();
        f.expect_events(&[(f.time_base, "WebEngine.Media.Playing")]);
    }

    #[test]
    fn buffering_twice_is_handled_without_stopping() {
        // The C++ CHECK for this order is not fatal until M163, so the second
        // `OnBuffering` restarts the buffering time and nothing stops.
        let f = Fixture::new();
        f.recorder.on_playing();
        f.recorder.on_buffering_complete();
        f.recorder.on_buffering();
        f.advance(SECOND);
        f.recorder.on_buffering();
        f.advance(TimeDelta::from_secs(2));
        f.recorder.on_buffering_complete();

        f.expect_events(&[
            (f.time_base, "WebEngine.Media.Playing"),
            (
                f.time_base + TimeDelta::from_secs(3),
                "WebEngine.Media.PlayTimeBeforeAutoPause:1000",
            ),
            (
                f.time_base + TimeDelta::from_secs(3),
                "WebEngine.Media.AutoPauseTime:2000",
            ),
        ]);
    }

    #[test]
    fn ended_is_recorded() {
        let f = Fixture::new();
        f.recorder.on_ended();
        f.expect_events(&[(f.time_base, "WebEngine.Media.Ended")]);
    }

    #[test]
    fn self_owned_recorder_is_released_with_its_pipe() {
        use chromium_base::task::{RunLoop, TaskQueue};

        let queue = TaskQueue::default();
        let (remote, receiver) = bindings::pipe::<dyn mojom::PlaybackEventsRecorder>(&queue);
        let recorded = Rc::new(RefCell::new(Vec::new()));
        let sink = recorded.clone();
        let callback: ActionCallback = Rc::new(move |name: &str, _time: TimeTicks| {
            sink.borrow_mut().push(name.to_string());
        });
        add_action_callback(callback.clone());

        let before = live_count();
        PlaybackEventsRecorder::create(receiver);
        assert_eq!(live_count(), before + 1);

        let remote = remote.bind();
        remote.call(|recorder| recorder.on_playing());
        RunLoop::default().run(&queue);
        assert_eq!(
            *recorded.borrow(),
            vec!["WebEngine.Media.Playing".to_string()]
        );

        // Dropping the remote end closes the pipe, which releases the recorder.
        drop(remote);
        RunLoop::default().run(&queue);
        assert_eq!(live_count(), before);

        remove_action_callback(&callback);
    }
}
