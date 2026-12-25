// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/demuxer.h` and `demuxer.cc`.
//!
//! [`DemuxerHost`] is the interface that the demuxer's owner implements, and
//! [`Demuxer`] is the interface of a demuxer. A demuxer is a
//! `MediaResource`, so its streams come from `MediaResource::get_all_streams`.
//!
//! The C++ `MediaTracks` class is in `media/base/media_tracks.h`, which no
//! crate has. [`MediaTracksUpdatedCb`] takes it as a type parameter. The
//! C++ `DemuxerHost*` is `Rc<RefCell<dyn DemuxerHost>>` here, because the
//! host must outlive the demuxer, and the demuxer keeps it.

use crate::container_names::MediaContainerName;
use chromium_base::time::{Time, TimeDelta};
use media_base_s3::demuxer_stream::DemuxerStreamType;
use media_base_s3::eme_constants::EmeInitDataType;
use media_base_s4::ranges::Ranges;
use media_base_s5::media_resource::MediaResource;
use media_base_s5::media_track::MediaTrackId;
use media_base_s5::pipeline_status::{PipelineStatus, PipelineStatusCallback};
use std::cell::RefCell;
use std::rc::Rc;

/// `media::DemuxerType`. The values are the C++ values. Value 4 was used by
/// the deprecated media URL demuxer, and is not used here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DemuxerType {
    #[default]
    UnknownDemuxer = 0,
    MockDemuxer = 1,
    FFmpegDemuxer = 2,
    ChunkDemuxer = 3,
    FrameInjectingDemuxer = 5,
    StreamProviderDemuxer = 6,
    ManifestDemuxer = 7,
    SymphoniaDemuxer = 8,
}

/// `media::DemuxerHost`: the owner of a demuxer.
pub trait DemuxerHost {
    /// Tells the host that the buffered time ranges have changed. They can
    /// grow when data is appended, and shrink when data is evicted or removed.
    fn on_buffered_time_ranges_changed(&mut self, ranges: &Ranges<TimeDelta>);

    /// Sets the duration of the media. It may be `kInfiniteDuration` if it is
    /// not known.
    fn set_duration(&mut self, duration: TimeDelta);

    /// Stops the pipeline after a fatal error. It must not be called with
    /// `PIPELINE_OK`. Stopping is not immediate, so demuxers must still soft
    /// fail on later calls.
    fn on_demuxer_error(&mut self, error: PipelineStatus);
}

/// `Demuxer::EncryptedMediaInitDataCB`: a potentially encrypted stream was
/// parsed. It gets the type of the init data and the init data.
pub type EncryptedMediaInitDataCb = Rc<dyn Fn(EmeInitDataType, &[u8])>;

/// `Demuxer::MediaTracksUpdatedCB`: the track configuration was updated. `M`
/// is the `MediaTracks` type of the caller.
pub type MediaTracksUpdatedCb<M> = Rc<dyn Fn(Box<M>)>;

/// `Demuxer::TrackChangeCB`: the demuxer finished enabling or disabling tracks.
/// It gets the stream that changed, or `None` where C++ passes `nullptr`.
pub type TrackChangeCb<S> = Box<dyn FnOnce(Option<&mut S>)>;

/// `media::Demuxer`: a demuxer. It is a `MediaResource`, so its streams are
/// `get_all_streams`.
pub trait Demuxer: MediaResource {
    /// Returns the name of the demuxer, for logs.
    fn get_display_name(&self) -> String;

    /// Returns the type of the demuxer, for identification.
    fn get_demuxer_type(&self) -> DemuxerType;

    /// Completes the initialization of the demuxer. The host outlives the
    /// demuxer. `status_cb` must only be called after this returns.
    fn initialize(&mut self, host: Rc<RefCell<dyn DemuxerHost>>, status_cb: PipelineStatusCallback);

    /// Aborts the pending reads. Each is aborted with `kAborted`. Future reads
    /// are aborted too, until `seek` is called.
    fn abort_pending_reads(&mut self);

    /// Says that a new seek is coming. Pending reads may be aborted, and
    /// future reads may return `kAborted` until `seek` runs. `seek_time` is
    /// the presentation timestamp of the new seek. This must be called before
    /// `seek`.
    fn start_waiting_for_seek(&mut self, seek_time: TimeDelta);

    /// Says that the current seek was replaced by a new one. The ordering
    /// with the canceled seek is not guaranteed. `seek_time` should match the
    /// next `start_waiting_for_seek`, but it may not.
    fn cancel_pending_seek(&mut self, seek_time: TimeDelta);

    /// Seeks to `time`, and calls `status_cb` when done.
    fn seek(&mut self, time: TimeDelta, status_cb: PipelineStatusCallback);

    /// True if the demuxer supports seeking and has a timeline. If false,
    /// `seek`, `cancel_pending_seek`, `start_waiting_for_seek` and
    /// `get_timeline_offset` do nothing.
    fn is_seekable(&self) -> bool;

    /// Stops the demuxer. The demuxer may be destroyed after this. No method
    /// may be called after it.
    fn stop(&mut self);

    /// The starting time of the media. It is always positive.
    fn get_start_time(&self) -> TimeDelta;

    /// The time that presentation timestamp 0 represents. It is the null time
    /// if the timestamps are not tied to a time.
    fn get_timeline_offset(&self) -> Time;

    /// The memory used by the demuxer, in bytes.
    fn get_memory_usage(&self) -> i64;

    /// The container name for metrics. It is `None` where that is not
    /// meaningful. A demuxer that gives a value gives `ContainerUnknown` when
    /// the container is not known.
    fn get_container_for_metrics(&self) -> Option<MediaContainerName>;

    /// Asks the demuxer to switch the enabled track for `track_type`.
    /// `change_completed_cb` is called after the stream changes are made.
    fn on_tracks_changed(
        &mut self,
        track_type: DemuxerStreamType,
        track_id: Option<MediaTrackId>,
        curr_time: TimeDelta,
        change_completed_cb: TrackChangeCb<Self::Stream>,
    );

    /// Tells the demuxer the playback rate. It may change its buffer space.
    fn set_playback_rate(&mut self, rate: f64);

    /// Allows `canChangeType` to be disabled. The default does nothing.
    fn disable_can_change_type(&mut self) {}
}
