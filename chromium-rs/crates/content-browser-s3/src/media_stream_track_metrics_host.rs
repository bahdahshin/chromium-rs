// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/media/media_stream_track_metrics_host.{h,cc}`.
//!
//! [`MediaStreamTrackMetricsHost`] keeps the media stream tracks of one renderer
//! and records how long each one was connected, in the UMA histograms of the
//! WebRTC tracks. A track still open when the renderer goes away is reported
//! then, as the C++ destructor does.
//!
//! The receivers of the renderer call the host through a target that holds a
//! `Weak` reference to it, so no object owns itself. The interface
//! `blink::mojom::MediaStreamTrackMetricsHost` is not in `chromium-mojom`, so
//! [`blink_mojom`] holds its trait.
//!
//! `base::TimeTicks::Now()` is the clock that is passed in, and the histograms
//! are the [`Histograms`] sink of `chromium-base`. The sink gets each duration
//! in milliseconds. The bucket limits of `UMA_HISTOGRAM_TIMES_16H` are not
//! kept, and the `DVLOG` lines are not written.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeTicks};
use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};

/// `blink::mojom::MediaStreamTrackMetricsHost`, the interface that the
/// renderer calls.
pub mod blink_mojom {
    /// The methods of the interface. The ids are unique per renderer.
    pub trait MediaStreamTrackMetricsHost {
        /// `AddTrack(uint64 id, bool is_audio, bool is_remote)`.
        fn add_track(&self, id: u64, is_audio: bool, is_remote: bool);
        /// `RemoveTrack(uint64 id)`.
        fn remove_track(&self, id: u64);
    }
}

/// `MediaStreamTrackMetricsHost::TrackInfo`: one connected track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TrackInfo {
    /// Whether the track is audio, or video.
    is_audio: bool,
    /// Whether the track is remote (received over a PeerConnection), or local
    /// (sent over a PeerConnection).
    is_remote: bool,
    /// When the track was connected.
    timestamp: TimeTicks,
}

/// The state that the receivers share with the host.
struct Inner {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    /// `tracks_`: the tracks, by their unique id.
    tracks: RefCell<BTreeMap<u64, TrackInfo>>,
    /// `receivers_`.
    receivers: ReceiverSet<dyn blink_mojom::MediaStreamTrackMetricsHost>,
}

impl Inner {
    /// `AddTrack`: a track that is already known keeps its first timestamp.
    fn add_track(&self, id: u64, is_audio: bool, is_remote: bool) {
        let mut tracks = self.tracks.borrow_mut();
        if tracks.contains_key(&id) {
            return;
        }
        let timestamp = self.clock.now_ticks();
        tracks.insert(
            id,
            TrackInfo {
                is_audio,
                is_remote,
                timestamp,
            },
        );
    }

    /// `RemoveTrack`: reports the duration of the track, then forgets it. An
    /// unknown track is ignored.
    fn remove_track(&self, id: u64) {
        // The borrow ends before the report, as the report does not use the map.
        let removed = self.tracks.borrow_mut().remove(&id);
        if let Some(info) = removed {
            self.report_duration(&info);
        }
    }

    /// `ReportDuration`: records the time since the track was connected, in
    /// the histogram of its kind and direction.
    fn report_duration(&self, info: &TrackInfo) {
        let duration = self.clock.now_ticks() - info.timestamp;
        let name = match (info.is_remote, info.is_audio) {
            (true, true) => "WebRTC.ReceivedAudioTrackDuration",
            (true, false) => "WebRTC.ReceivedVideoTrackDuration",
            (false, true) => "WebRTC.SentAudioTrackDuration",
            (false, false) => "WebRTC.SentVideoTrackDuration",
        };
        self.histograms.record(name, duration.in_millis());
    }
}

/// The target of the receivers. It holds a `Weak` reference, so the receivers
/// do not keep the host alive.
struct ReceiverTarget(Weak<Inner>);

impl blink_mojom::MediaStreamTrackMetricsHost for ReceiverTarget {
    fn add_track(&self, id: u64, is_audio: bool, is_remote: bool) {
        if let Some(inner) = self.0.upgrade() {
            inner.add_track(id, is_audio, is_remote);
        }
    }

    fn remove_track(&self, id: u64) {
        if let Some(inner) = self.0.upgrade() {
            inner.remove_track(id);
        }
    }
}

/// `content::MediaStreamTrackMetricsHost`.
pub struct MediaStreamTrackMetricsHost {
    inner: Rc<Inner>,
}

impl MediaStreamTrackMetricsHost {
    /// `MediaStreamTrackMetricsHost()`: the clock gives the times of the
    /// tracks, and the histograms receive the durations.
    pub fn new(clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            inner: Rc::new(Inner {
                clock,
                histograms,
                tracks: RefCell::new(BTreeMap::new()),
                receivers: ReceiverSet::default(),
            }),
        }
    }

    /// `BindReceiver`: the renderer's calls are passed to this host.
    pub fn bind_receiver(
        &self,
        receiver: PendingReceiver<dyn blink_mojom::MediaStreamTrackMetricsHost>,
    ) {
        let target: Rc<dyn blink_mojom::MediaStreamTrackMetricsHost> =
            Rc::new(ReceiverTarget(Rc::downgrade(&self.inner)));
        self.inner.receivers.add(target, receiver);
    }

    /// The number of tracks that are connected.
    pub fn track_count(&self) -> usize {
        self.inner.tracks.borrow().len()
    }
}

impl Drop for MediaStreamTrackMetricsHost {
    /// The renderer has exited, so the tracks that are still open end now.
    fn drop(&mut self) {
        let tracks = std::mem::take(&mut *self.inner.tracks.borrow_mut());
        for info in tracks.values() {
            self.inner.report_duration(info);
        }
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::task::TaskQueue;
    use chromium_base::time::{TestClock, TimeDelta};
    use chromium_mojom::bindings;

    use super::blink_mojom::MediaStreamTrackMetricsHost as _;
    use super::*;

    fn setup() -> (MediaStreamTrackMetricsHost, TestClock, Histograms) {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let host = MediaStreamTrackMetricsHost::new(Rc::new(clock.clone()), histograms.clone());
        (host, clock, histograms)
    }

    #[test]
    fn removing_a_track_reports_its_duration_in_milliseconds() {
        let (host, clock, histograms) = setup();
        let target = ReceiverTarget(Rc::downgrade(&host.inner));
        target.add_track(1, true, false);
        clock.advance(TimeDelta::from_millis(250));
        target.remove_track(1);
        assert_eq!(
            histograms.samples("WebRTC.SentAudioTrackDuration"),
            vec![250]
        );
        assert_eq!(host.track_count(), 0);
    }

    #[test]
    fn each_kind_and_direction_has_its_own_histogram() {
        let (host, clock, histograms) = setup();
        let target = ReceiverTarget(Rc::downgrade(&host.inner));
        target.add_track(1, true, true);
        target.add_track(2, false, true);
        target.add_track(3, false, false);
        clock.advance(TimeDelta::from_millis(10));
        target.remove_track(1);
        target.remove_track(2);
        target.remove_track(3);
        assert_eq!(
            histograms.samples("WebRTC.ReceivedAudioTrackDuration"),
            vec![10]
        );
        assert_eq!(
            histograms.samples("WebRTC.ReceivedVideoTrackDuration"),
            vec![10]
        );
        assert_eq!(
            histograms.samples("WebRTC.SentVideoTrackDuration"),
            vec![10]
        );
        assert!(histograms
            .samples("WebRTC.SentAudioTrackDuration")
            .is_empty());
    }

    #[test]
    fn a_known_track_keeps_its_first_timestamp() {
        let (host, clock, histograms) = setup();
        let target = ReceiverTarget(Rc::downgrade(&host.inner));
        target.add_track(7, false, false);
        clock.advance(TimeDelta::from_millis(5));
        target.add_track(7, true, true);
        clock.advance(TimeDelta::from_millis(5));
        target.remove_track(7);
        assert_eq!(
            histograms.samples("WebRTC.SentVideoTrackDuration"),
            vec![10]
        );
        assert!(histograms
            .samples("WebRTC.ReceivedAudioTrackDuration")
            .is_empty());
    }

    #[test]
    fn removing_an_unknown_track_reports_nothing() {
        let (host, _clock, histograms) = setup();
        ReceiverTarget(Rc::downgrade(&host.inner)).remove_track(99);
        assert_eq!(histograms.total("WebRTC.SentAudioTrackDuration"), 0);
        assert_eq!(histograms.total("WebRTC.SentVideoTrackDuration"), 0);
    }

    #[test]
    fn dropping_the_host_reports_the_open_tracks() {
        let (host, clock, histograms) = setup();
        let target = ReceiverTarget(Rc::downgrade(&host.inner));
        target.add_track(1, true, true);
        clock.advance(TimeDelta::from_millis(40));
        drop(host);
        assert_eq!(
            histograms.samples("WebRTC.ReceivedAudioTrackDuration"),
            vec![40]
        );
    }

    #[test]
    fn calls_through_a_bound_receiver_reach_the_host() {
        let queue = TaskQueue::default();
        let (host, clock, histograms) = setup();
        let (remote_end, receiver_end) =
            bindings::pipe::<dyn blink_mojom::MediaStreamTrackMetricsHost>(&queue);
        host.bind_receiver(receiver_end);
        let remote = remote_end.bind();
        remote.call(|renderer| renderer.add_track(4, true, false));
        queue.run_until_idle();
        assert_eq!(host.track_count(), 1);
        clock.advance(TimeDelta::from_millis(3));
        remote.call(|renderer| renderer.remove_track(4));
        queue.run_until_idle();
        assert_eq!(histograms.samples("WebRTC.SentAudioTrackDuration"), vec![3]);
    }
}
