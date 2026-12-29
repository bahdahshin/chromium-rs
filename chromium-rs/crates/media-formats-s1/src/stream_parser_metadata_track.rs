// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/formats/mp4/stream_parser_metadata_track.{h,cc}`.
//!
//! The C++ `MetadataTrack` class (`media/base/metadata_track.h`) is in no
//! crate, and its `.cc` is in no slice. It is taken here as the trait
//! [`MetadataTrack`], with the four calls that this class makes.

use std::collections::BTreeMap;

use media_base_s5::stream_parser::{BufferQueue, BufferQueueMap, TrackId};

/// `MetadataTrack::IT35PrefixType`: the prefix of an ITU-T T.35 payload in a
/// timed metadata track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IT35PrefixType {
    #[default]
    Unknown,
    SmpteSt2094App5,
}

/// The `MetadataTrack` class that this file uses. `Buffer` is the buffer type
/// of the stream parser.
pub trait MetadataTrack {
    /// The buffer type that metadata is inserted into and attached to.
    type Buffer;

    /// `MetadataTrack(IT35PrefixType)`.
    fn new(prefix_type: IT35PrefixType) -> Self;

    /// `MetadataTrack::InsertMetadataBuffer`: parses the metadata in `buffer`,
    /// which is a sample of the timed metadata track, and caches it.
    fn insert_metadata_buffer(&mut self, buffer: &Self::Buffer);

    /// `MetadataTrack::TryAttachMetadata`: merges the cached metadata for the
    /// timestamp of `buffer` into its side data. Returns false if no metadata
    /// is cached for that timestamp yet.
    #[must_use]
    fn try_attach_metadata(&self, buffer: &mut Self::Buffer) -> bool;

    /// `MetadataTrack::Reset`: erases all cached metadata.
    fn reset(&mut self);
}

/// The calls of `MetadataTrack::TryAttachMetadata` on a buffer that the queues
/// share. The queues hold `Arc` buffers, and the C++ sets the side data of a
/// buffer through a mutable reference. Here the buffer is shared, so its type
/// must set the side data through a shared reference (interior mutability).
/// No buffer type of the crates yet does this: `media-base-s5` and
/// `media-base-s6` set side data only through `&mut`. Until one does, this
/// trait is the one missing piece for attaching metadata to the real buffers.
pub trait SharedBufferMetadataTrack: MetadataTrack {
    /// `MetadataTrack::TryAttachMetadata` on a shared buffer: merges the cached
    /// metadata for the timestamp of `buffer` into its side data. Returns false
    /// if no metadata is cached for that timestamp.
    #[must_use]
    fn try_attach_metadata_shared(&self, buffer: &Self::Buffer) -> bool;
}

/// `StreamParserMetadataTrack::RenderTrack`: one render track that a metadata
/// track attaches to.
pub struct RenderTrack<M: MetadataTrack> {
    /// `held_buffers`: buffers that wait for their metadata.
    pub held_buffers: BufferQueue<M::Buffer>,
    /// `metadata_track`: the metadata cached for this render track.
    pub metadata_track: M,
}

impl<M: MetadataTrack> RenderTrack<M> {
    /// `StreamParserMetadataTrack::RenderTrack::RenderTrack`.
    pub fn new(prefix_type: IT35PrefixType) -> Self {
        Self {
            held_buffers: BufferQueue::new(),
            metadata_track: M::new(prefix_type),
        }
    }
}

/// `StreamParserMetadataTrack`: attaches metadata from a timed metadata track to
/// the buffers of the render tracks that reference it.
pub struct StreamParserMetadataTrack<M: MetadataTrack> {
    /// `render_tracks_`: keyed by track ID, in order.
    render_tracks: BTreeMap<TrackId, RenderTrack<M>>,
    /// `metadata_track_id_`.
    metadata_track_id: TrackId,
}

impl<M: MetadataTrack> StreamParserMetadataTrack<M> {
    /// `StreamParserMetadataTrack::StreamParserMetadataTrack`. Each render track
    /// ID gets its own `RenderTrack`. A repeated ID keeps the first one, as
    /// `base::flat_map::emplace` does.
    pub fn new(
        metadata_track_id: TrackId,
        prefix_type: IT35PrefixType,
        render_track_ids: &[TrackId],
    ) -> Self {
        let mut render_tracks = BTreeMap::new();
        for render_track_id in render_track_ids {
            render_tracks
                .entry(*render_track_id)
                .or_insert_with(|| RenderTrack::new(prefix_type));
        }
        Self {
            render_tracks,
            metadata_track_id,
        }
    }

    /// `StreamParserMetadataTrack::AttachMetadataOrHoldBuffers`.
    ///
    /// Removes the buffers of the metadata track from `buffers`, and inserts
    /// them into every metadata track. Moves the buffers of each render track
    /// to its `held_buffers`. Then attaches the metadata to the held buffers in
    /// order. Buffers without metadata are held, and the ones after them too,
    /// unless `flush_all_buffers` is set: then every held buffer is returned,
    /// and the cached metadata is erased.
    pub fn attach_metadata_or_hold_buffers(
        &mut self,
        buffers: &mut BufferQueueMap<M::Buffer>,
        flush_all_buffers: bool,
    ) where
        M: SharedBufferMetadataTrack,
    {
        // The C++ loops over the map in key order, and erases the entries that
        // it moves.
        let track_ids: Vec<TrackId> = buffers.keys().copied().collect();
        for track_id in track_ids {
            // If this is the metadata track, insert its buffers into all
            // `MetadataTrack` instances.
            if track_id == self.metadata_track_id {
                if let Some(queue) = buffers.remove(&track_id) {
                    for buf in &queue {
                        for render_track in self.render_tracks.values_mut() {
                            render_track.metadata_track.insert_metadata_buffer(&**buf);
                        }
                    }
                }
                continue;
            }

            // If this a render track, move its buffers to `render_tracks_` for
            // later processing.
            if let Some(render_track) = self.render_tracks.get_mut(&track_id) {
                if let Some(mut queue) = buffers.remove(&track_id) {
                    render_track.held_buffers.append(&mut queue);
                }
            }
        }

        for (track_id, render_track) in self.render_tracks.iter_mut() {
            // Count the held buffers that are processed. Without a flush, the
            // loop stops at the first buffer without metadata. With a flush,
            // every buffer is visited, and all of them are returned.
            let mut processed = 0;
            for buf in render_track.held_buffers.iter() {
                let attached = render_track
                    .metadata_track
                    .try_attach_metadata_shared(&**buf);
                if !attached && !flush_all_buffers {
                    break;
                }
                processed += 1;
            }

            // Move all buffers up to (but not including) the first unprocessed
            // one from `held_buffers` to `buffers[track_id]`.
            if processed > 0 {
                let dest_queue = buffers.entry(*track_id).or_default();
                dest_queue.extend(render_track.held_buffers.drain(..processed));
            }
        }

        if flush_all_buffers {
            for render_track in self.render_tracks.values_mut() {
                render_track.metadata_track.reset();
            }
        }
    }

    /// `StreamParserMetadataTrack::Reset`: releases all held buffers, and all
    /// cached metadata. The held buffers are never returned.
    pub fn reset(&mut self) {
        for render_track in self.render_tracks.values_mut() {
            render_track.held_buffers.clear();
            render_track.metadata_track.reset();
        }
    }

    /// The ID of the metadata track.
    pub fn metadata_track_id(&self) -> TrackId {
        self.metadata_track_id
    }

    /// The render tracks, in track ID order.
    pub fn render_tracks(&self) -> &BTreeMap<TrackId, RenderTrack<M>> {
        &self.render_tracks
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A `MetadataTrack` that counts its calls. It is not the real class, so
    /// these tests check only the bookkeeping of `StreamParserMetadataTrack`.
    #[derive(Debug, Default)]
    struct CountingTrack {
        prefix_type: IT35PrefixType,
        inserted: usize,
        resets: usize,
    }

    impl MetadataTrack for CountingTrack {
        type Buffer = u32;

        fn new(prefix_type: IT35PrefixType) -> Self {
            Self {
                prefix_type,
                ..Self::default()
            }
        }

        fn insert_metadata_buffer(&mut self, _buffer: &u32) {
            self.inserted += 1;
        }

        fn try_attach_metadata(&self, _buffer: &mut u32) -> bool {
            false
        }

        fn reset(&mut self) {
            self.resets += 1;
        }
    }

    #[test]
    fn constructor_creates_one_render_track_per_id() {
        let track = StreamParserMetadataTrack::<CountingTrack>::new(
            1,
            IT35PrefixType::SmpteSt2094App5,
            &[3, 2],
        );
        assert_eq!(track.metadata_track_id(), 1);
        let ids: Vec<TrackId> = track.render_tracks().keys().copied().collect();
        assert_eq!(ids, vec![2, 3]);
        for render_track in track.render_tracks().values() {
            assert!(render_track.held_buffers.is_empty());
            assert_eq!(
                render_track.metadata_track.prefix_type,
                IT35PrefixType::SmpteSt2094App5
            );
        }
    }

    #[test]
    fn constructor_keeps_first_render_track_for_repeated_id() {
        let track =
            StreamParserMetadataTrack::<CountingTrack>::new(1, IT35PrefixType::Unknown, &[2, 2]);
        assert_eq!(track.render_tracks().len(), 1);
    }

    #[test]
    fn reset_releases_held_buffers_and_resets_metadata() {
        let mut track =
            StreamParserMetadataTrack::<CountingTrack>::new(1, IT35PrefixType::Unknown, &[2]);
        if let Some(render_track) = track.render_tracks.get_mut(&2) {
            render_track.held_buffers.push_back(Arc::new(7));
        }

        track.reset();

        let render_track = track.render_tracks().get(&2);
        assert!(render_track.is_some_and(|t| t.held_buffers.is_empty()));
        assert_eq!(render_track.map(|t| t.metadata_track.resets), Some(1));
    }

    /// A stream parser buffer for the attach tests. Its side data is set
    /// through a shared reference, as the trait
    /// [`SharedBufferMetadataTrack`] requires for shared buffers.
    #[derive(Debug)]
    struct TestBuffer {
        /// `timestamp()`, in microseconds (`base::TimeDelta`).
        timestamp: i64,
        /// `duration()`, in microseconds.
        duration: i64,
        /// The payload of a metadata buffer: its four bytes, big endian.
        payload: u32,
        /// `side_data()`, as the value that was attached.
        side_data: Mutex<Option<u32>>,
    }

    impl TestBuffer {
        /// The decode timestamp of the C++ tests is not a parameter here:
        /// `AttachMetadataOrHoldBuffers` does not read it, and the buffers are
        /// returned in the order of the queues.
        fn new(timestamp: i64, duration: i64, _decode_timestamp: i64, payload: u32) -> Self {
            Self {
                timestamp,
                duration,
                payload,
                side_data: Mutex::new(None),
            }
        }
    }

    /// `base::Seconds(n)`, in microseconds.
    fn seconds(n: i64) -> i64 {
        n * 1_000_000
    }

    /// The side data of a test buffer. A poisoned lock still holds the value.
    fn lock_side_data(buffer: &TestBuffer) -> std::sync::MutexGuard<'_, Option<u32>> {
        buffer
            .side_data
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The value that was attached to a test buffer.
    fn side_data_of(buffer: &TestBuffer) -> Option<u32> {
        *lock_side_data(buffer)
    }

    /// A metadata track that keeps the payload of each metadata buffer for its
    /// time interval, in the order that they were inserted. The C++ class parses
    /// the payload into the HDR metadata (`SetSerializedAgtm`), and that parse
    /// is not in any crate, so the attached value here is the payload itself.
    #[derive(Debug, Default)]
    struct FakeMetadataTrack {
        /// (start, end, payload) of each interval, half open as `IntervalMap`.
        intervals: Vec<(i64, i64, u32)>,
    }

    impl MetadataTrack for FakeMetadataTrack {
        type Buffer = TestBuffer;

        fn new(_prefix_type: IT35PrefixType) -> Self {
            Self::default()
        }

        fn insert_metadata_buffer(&mut self, buffer: &TestBuffer) {
            self.intervals.push((
                buffer.timestamp,
                buffer.timestamp + buffer.duration,
                buffer.payload,
            ));
        }

        fn try_attach_metadata(&self, buffer: &mut TestBuffer) -> bool {
            self.try_attach_metadata_shared(buffer)
        }

        fn reset(&mut self) {
            self.intervals.clear();
        }
    }

    impl SharedBufferMetadataTrack for FakeMetadataTrack {
        fn try_attach_metadata_shared(&self, buffer: &TestBuffer) -> bool {
            // The latest interval that contains the timestamp wins.
            let found = self
                .intervals
                .iter()
                .rev()
                .find(|(start, end, _)| *start <= buffer.timestamp && buffer.timestamp < *end);
            match found {
                Some((_, _, payload)) => {
                    *lock_side_data(buffer) = Some(*payload);
                    true
                }
                None => false,
            }
        }
    }

    type Queues = BufferQueueMap<TestBuffer>;

    const METADATA_TRACK_ID: TrackId = 1;
    const RENDER_TRACK_ID: TrackId = 2;

    fn new_track() -> StreamParserMetadataTrack<FakeMetadataTrack> {
        StreamParserMetadataTrack::new(
            METADATA_TRACK_ID,
            IT35PrefixType::SmpteSt2094App5,
            &[RENDER_TRACK_ID],
        )
    }

    #[test]
    fn attach_metadata() {
        let mut track = new_track();
        let mut buffers: Queues = BTreeMap::new();

        // A metadata buffer, and a render buffer at the same timestamp.
        // The metadata bytes {0x00, 0x80, 0x07, 0xd0} are the payload.
        let metadata_buffer = Arc::new(TestBuffer::new(seconds(1), seconds(1), 0, 0x0080_07d0));
        buffers
            .entry(METADATA_TRACK_ID)
            .or_default()
            .push_back(metadata_buffer);
        let render_buffer = Arc::new(TestBuffer::new(seconds(1), seconds(1), 0, 0));
        buffers
            .entry(RENDER_TRACK_ID)
            .or_default()
            .push_back(Arc::clone(&render_buffer));

        track.attach_metadata_or_hold_buffers(&mut buffers, false);

        // Metadata track should be removed from buffers.
        assert!(!buffers.contains_key(&METADATA_TRACK_ID));

        // Render track should still be there.
        assert_eq!(buffers.get(&RENDER_TRACK_ID).map(|q| q.len()), Some(1));

        // Metadata should be attached to the render buffer. The C++ test checks
        // that fHdrReferenceWhite is 400, which needs the Skia AGTM parser.
        let buffer = &buffers[&RENDER_TRACK_ID][0];
        assert!(Arc::ptr_eq(buffer, &render_buffer));
        assert_eq!(side_data_of(buffer), Some(0x0080_07d0));
    }

    #[test]
    fn hold_buffers() {
        let mut track = new_track();
        let mut buffers: Queues = BTreeMap::new();

        // A render buffer at a timestamp for which we don't have metadata.
        let render_buffer = Arc::new(TestBuffer::new(seconds(1), seconds(1), 0, 0));
        buffers
            .entry(RENDER_TRACK_ID)
            .or_default()
            .push_back(Arc::clone(&render_buffer));

        track.attach_metadata_or_hold_buffers(&mut buffers, false);

        // Render track should be removed from buffers because it's being held.
        assert!(!buffers.contains_key(&RENDER_TRACK_ID));

        // Now add metadata and call again.
        let metadata_buffer = Arc::new(TestBuffer::new(seconds(1), seconds(1), 0, 0x0080_03e8));
        buffers
            .entry(METADATA_TRACK_ID)
            .or_default()
            .push_back(metadata_buffer);

        track.attach_metadata_or_hold_buffers(&mut buffers, false);

        // Render track should now be returned to buffers.
        assert_eq!(buffers.get(&RENDER_TRACK_ID).map(|q| q.len()), Some(1));

        // Metadata should be attached. The C++ test checks that
        // fHdrReferenceWhite is 200, which needs the Skia AGTM parser.
        let buffer = &buffers[&RENDER_TRACK_ID][0];
        assert!(Arc::ptr_eq(buffer, &render_buffer));
        assert_eq!(side_data_of(buffer), Some(0x0080_03e8));
    }

    #[test]
    fn all_samples_received() {
        let mut track = new_track();
        let mut buffers: Queues = BTreeMap::new();

        // A render buffer at a timestamp for which we don't have metadata.
        let render_buffer = Arc::new(TestBuffer::new(seconds(1), seconds(1), 0, 0));
        buffers
            .entry(RENDER_TRACK_ID)
            .or_default()
            .push_back(render_buffer);

        // With all samples received, the render track is returned even without
        // metadata.
        track.attach_metadata_or_hold_buffers(&mut buffers, true);

        assert_eq!(buffers.get(&RENDER_TRACK_ID).map(|q| q.len()), Some(1));
        let buffer = &buffers[&RENDER_TRACK_ID][0];
        assert_eq!(side_data_of(buffer), None);
    }

    #[test]
    fn order_verification() {
        let mut track = new_track();

        // Buffer 1 (PTS=2, DTS=1), buffer 2 (PTS=1, DTS=2) and buffer 3
        // (PTS=3, DTS=3), all render buffers.
        let buffer1 = Arc::new(TestBuffer::new(seconds(2), seconds(1), seconds(1), 0));
        let buffer2 = Arc::new(TestBuffer::new(seconds(1), seconds(1), seconds(2), 0));
        let buffer3 = Arc::new(TestBuffer::new(seconds(3), seconds(1), seconds(3), 0));

        // The metadata buffer (PTS=0, duration=5).
        let mbuf = Arc::new(TestBuffer::new(0, seconds(5), 0, 0x0080_1a1d));

        let mut buffers: Queues = BTreeMap::new();

        // Send buffers 1 and 2. No metadata yet.
        let queue = buffers.entry(RENDER_TRACK_ID).or_default();
        queue.push_back(Arc::clone(&buffer1));
        queue.push_back(Arc::clone(&buffer2));
        track.attach_metadata_or_hold_buffers(&mut buffers, false);
        assert!(buffers.is_empty());

        // Send buffer 3 and the metadata.
        buffers
            .entry(RENDER_TRACK_ID)
            .or_default()
            .push_back(Arc::clone(&buffer3));
        buffers
            .entry(METADATA_TRACK_ID)
            .or_default()
            .push_back(mbuf);
        track.attach_metadata_or_hold_buffers(&mut buffers, false);

        // All 3 buffers are returned in original order (DTS order).
        assert_eq!(buffers.get(&RENDER_TRACK_ID).map(|q| q.len()), Some(3));
        let buffer_queue = &buffers[&RENDER_TRACK_ID];
        assert!(Arc::ptr_eq(&buffer_queue[0], &buffer1));
        assert!(Arc::ptr_eq(&buffer_queue[1], &buffer2));
        assert!(Arc::ptr_eq(&buffer_queue[2], &buffer3));
        for buffer in buffer_queue {
            assert_eq!(side_data_of(buffer), Some(0x0080_1a1d));
        }
    }
}
