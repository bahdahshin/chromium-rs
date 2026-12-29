// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/source_buffer_range.h` and `source_buffer_range.cc`.
//!
//! A [`SourceBufferRange`] is a continuous range of buffered data in the
//! presentation timeline. Its buffers are in decode order, grouped by GOP, and
//! the C++ `std::map` of keyframes is a sorted `VecDeque` here. The keyframes
//! are only ever added at the end, and removed from the front or the back, so
//! the sorted order holds. An "iterator" of the C++ map is a position in the
//! deque, and the position `len()` is `end()`.
//!
//! Notes on the port:
//!
//! - The C++ `std::map::insert` keeps the existing entry for an equal key. The
//!   same is done here, since keyframes are added in non-decreasing order.
//! - `CHECK` is an `assert!`, and it panics. `DCHECK` is a `debug_assert!`.
//! - The C++ `int` indices are `i64` here, with `-1` as "no next buffer".
//! - `AppendBuffersToEnd` and `AppendRangeToEnd` are not ported. They must set
//!   the duration of the last buffer of the range when that duration is
//!   estimated. `StreamParserBuffer` is shared through `Arc` and has no way to
//!   set its duration, so this step cannot be done here.
//!
//! ## Not ported
//!
//! - `AppendBuffersToEnd`, `AppendRangeToEnd` and `AdjustEstimatedDurationForNewAppend`,
//!   see above.
//!
//! ## Tests not ported
//!
//! There is no `source_buffer_range_unittest.cc` in the source tree. The
//! behaviour is tested in `source_buffer_stream_unittest.cc`, which is not in
//! this slice.
//!
//! ## Differences from the C++
//!
//! - The C++ `scoped_refptr<StreamParserBuffer>` is an `Arc`. The buffers are
//!   only read here.
//! - `base::RepeatingCallback<TimeDelta()>` is an `Rc<dyn Fn() -> TimeDelta>`.
//! - `DEBUG` only log output is not ported, and the `ToStringForDebugging`
//!   text is kept as it is in a debug build.

use std::cmp::max;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::time::TimeDelta;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s6::stream_parser_buffer::{
    DecodeTimestamp, StreamParserBuffer, NO_DECODE_TIMESTAMP,
};

/// `StreamParser::BufferQueue`: buffers in decode order.
pub type BufferQueue = VecDeque<Arc<StreamParserBuffer>>;

/// `SourceBufferRange::InterbufferDistanceCB`: the largest distance between
/// two buffers seen so far in the stream.
pub type InterbufferDistanceCb = Rc<dyn Fn() -> TimeDelta>;

/// `SourceBufferRange::GapPolicy`: whether gaps are allowed inside a range.
/// Continuous media, such as audio and video, uses `NoGapsAllowed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapPolicy {
    NoGapsAllowed,
    AllowGaps,
}

/// `SourceBufferRange`. See the module documentation.
pub struct SourceBufferRange {
    /// `gap_policy_`: whether gaps are allowed.
    gap_policy: GapPolicy,
    /// `buffers_`: the ordered list of buffers in this range.
    buffers: BufferQueue,
    /// `next_buffer_index_`: index into `buffers` of the next buffer, or -1
    /// after `ResetNextBufferPosition()`.
    next_buffer_index: i64,
    /// `highest_frame_`: the buffer with the highest PTS in the last GOP. It is
    /// `None` when the range is empty.
    highest_frame: Option<Arc<StreamParserBuffer>>,
    /// `interbuffer_distance_cb_`.
    interbuffer_distance_cb: InterbufferDistanceCb,
    /// `memory_usage_in_bytes_`: memory taken by `buffers`.
    memory_usage_in_bytes: usize,
    /// `range_start_pts_`: the start of the coded frame group, or `NO_TIMESTAMP`.
    range_start_pts: TimeDelta,
    /// `keyframe_map_index_base_`: the offset of `keyframe_map` values.
    keyframe_map_index_base: i64,
    /// `keyframe_map_`: presentation timestamp of each keyframe, with the GOP
    /// start index into `buffers` plus `keyframe_map_index_base`.
    keyframe_map: VecDeque<(TimeDelta, i64)>,
}

/// Converts an index that the range keeps as `i64`. The C++ checks that it is
/// not negative with `CHECK_GE`.
///
/// # Panics
///
/// Panics if `value` is negative.
fn to_index(value: i64) -> usize {
    assert!(value >= 0, "negative index {value}");
    value as usize
}

impl SourceBufferRange {
    /// Creates a range with `new_buffers`. The C++ constructor.
    ///
    /// # Panics
    ///
    /// Panics if `new_buffers` is empty or does not start with a keyframe.
    pub fn new(
        gap_policy: GapPolicy,
        new_buffers: &BufferQueue,
        range_start_pts: TimeDelta,
        interbuffer_distance_cb: InterbufferDistanceCb,
    ) -> Self {
        assert!(!new_buffers.is_empty(), "new buffers must not be empty");
        assert!(
            new_buffers.front().is_some_and(|b| b.is_key_frame()),
            "new buffers must start with a keyframe"
        );
        let mut range = SourceBufferRange {
            gap_policy,
            buffers: VecDeque::new(),
            next_buffer_index: -1,
            highest_frame: None,
            interbuffer_distance_cb,
            memory_usage_in_bytes: 0,
            range_start_pts,
            keyframe_map_index_base: 0,
            keyframe_map: VecDeque::new(),
        };
        // The buffers are empty, so the duration of the last appended buffer
        // is not adjusted, as in AppendBuffersToEnd().
        range.append_buffers_to_empty_range(new_buffers, range_start_pts);
        range
    }

    /// Adds the buffers of a new range. The first call of the constructor
    /// reaches this with an empty range, where AdjustEstimatedDurationForNewAppend
    /// returns at once. The loop is the loop of AppendBuffersToEnd().
    fn append_buffers_to_empty_range(
        &mut self,
        new_buffers: &BufferQueue,
        new_buffers_group_start_pts: TimeDelta,
    ) {
        debug_assert!(
            new_buffers_group_start_pts == NO_TIMESTAMP
                || new_buffers.front().is_some_and(|b| b.is_key_frame())
        );
        for buffer in new_buffers {
            self.push_buffer(buffer);
        }
    }

    /// The body of the loop of AppendBuffersToEnd() for one buffer.
    fn push_buffer(&mut self, buffer: &Arc<StreamParserBuffer>) {
        debug_assert!(buffer.timestamp() != NO_TIMESTAMP);
        debug_assert!(buffer.get_decode_timestamp() != NO_DECODE_TIMESTAMP);

        self.buffers.push_back(Arc::clone(buffer));
        self.update_end_time(Arc::clone(buffer));
        self.memory_usage_in_bytes += buffer.get_memory_usage();

        if buffer.is_key_frame() {
            let timestamp = buffer.timestamp();
            let is_later = self
                .keyframe_map
                .back()
                .is_none_or(|(last, _)| timestamp >= *last);
            assert!(is_later, "keyframes must be appended in order");
            // std::map::insert keeps the existing entry for an equal key.
            let keep_existing = self
                .keyframe_map
                .back()
                .is_some_and(|(last, _)| *last == timestamp);
            if !keep_existing {
                let position = self.buffers.len() as i64 - 1 + self.keyframe_map_index_base;
                self.keyframe_map.push_back((timestamp, position));
            }
        }
    }

    /// `DeleteAll(deleted_buffers)`: deletes all buffers in the range.
    pub fn delete_all(&mut self, deleted_buffers: &mut BufferQueue) {
        self.truncate_at_index(0, Some(deleted_buffers));
    }

    /// `SeekToStart()`.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty.
    pub fn seek_to_start(&mut self) {
        assert!(!self.buffers.is_empty());
        self.next_buffer_index = 0;
    }

    /// `GetNextBuffer(out_buffer)`: returns the next buffer, or `None` when
    /// there is not enough data.
    pub fn get_next_buffer(&mut self) -> Option<Arc<StreamParserBuffer>> {
        if !self.has_next_buffer() {
            return None;
        }
        let buffer = self.buffers.get(to_index(self.next_buffer_index))?;
        let buffer = Arc::clone(buffer);
        self.next_buffer_index += 1;
        Some(buffer)
    }

    /// `HasNextBuffer()`.
    pub fn has_next_buffer(&self) -> bool {
        usize::try_from(self.next_buffer_index).is_ok_and(|index| index < self.buffers.len())
    }

    /// `GetNextConfigId()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no next buffer.
    pub fn get_next_config_id(&self) -> i32 {
        assert!(self.has_next_buffer(), "{}", self.next_buffer_index);
        self.buffers[to_index(self.next_buffer_index)].get_config_id()
    }

    /// `HasNextBufferPosition()`: whether the range has been seeked. This does
    /// not mean the range has the next buffer.
    pub fn has_next_buffer_position(&self) -> bool {
        self.next_buffer_index >= 0
    }

    /// `ResetNextBufferPosition()`.
    pub fn reset_next_buffer_position(&mut self) {
        self.next_buffer_index = -1;
    }

    /// `CanAppendRangeToEnd(range)`.
    pub fn can_append_range_to_end(&self, range: &SourceBufferRange) -> bool {
        self.can_append_buffers_to_end(
            &range.buffers,
            self.next_range_start_time_for_append_range_to_end(range),
        )
    }

    /// `AllowableAppendAfterEstimatedDuration(buffers, new_buffers_group_start_pts)`.
    pub fn allowable_append_after_estimated_duration(
        &self,
        buffers: &BufferQueue,
        new_buffers_group_start_pts: TimeDelta,
    ) -> bool {
        let last_estimated = self
            .buffers
            .back()
            .is_some_and(|b| b.is_duration_estimated());
        let front_is_keyframe = buffers.front().is_some_and(|b| b.is_key_frame());
        if self.buffers.is_empty() || !last_estimated || buffers.is_empty() || !front_is_keyframe {
            return false;
        }

        if new_buffers_group_start_pts == NO_TIMESTAMP {
            return buffers
                .front()
                .is_some_and(|b| self.get_buffered_end_timestamp() == b.timestamp());
        }

        self.get_buffered_end_timestamp() == new_buffers_group_start_pts
    }

    /// `CanAppendBuffersToEnd(buffers, new_buffers_group_start_pts)`.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty, or if the group start is set and the
    /// first buffer is not a keyframe.
    pub fn can_append_buffers_to_end(
        &self,
        buffers: &BufferQueue,
        new_buffers_group_start_pts: TimeDelta,
    ) -> bool {
        assert!(!self.buffers.is_empty());
        let front = buffers.front();
        if new_buffers_group_start_pts == NO_TIMESTAMP {
            let Some(front) = front else {
                return false;
            };
            return if front.is_key_frame() {
                self.is_next_in_presentation_sequence(front.timestamp())
                    || self.allowable_append_after_estimated_duration(
                        buffers,
                        new_buffers_group_start_pts,
                    )
            } else {
                self.is_next_in_decode_sequence(front.get_decode_timestamp())
            };
        }
        let Some(front) = front else {
            return false;
        };
        assert!(front.is_key_frame());
        debug_assert!(new_buffers_group_start_pts >= self.get_end_timestamp());
        debug_assert!(front.timestamp() >= new_buffers_group_start_pts);
        self.is_next_in_presentation_sequence(new_buffers_group_start_pts)
            || self.allowable_append_after_estimated_duration(buffers, new_buffers_group_start_pts)
    }

    /// `Seek(timestamp)`: moves the next buffer position to the keyframe at or
    /// before `timestamp`.
    ///
    /// # Panics
    ///
    /// Panics if `can_seek_to(timestamp)` is false, or the keyframe is not in
    /// the range.
    pub fn seek(&mut self, timestamp: TimeDelta) {
        debug_assert!(self.can_seek_to(timestamp));
        assert!(!self.keyframe_map.is_empty());

        let index = self.get_first_keyframe_at_or_before(timestamp);
        let value = self.keyframe_map[index].1;
        self.next_buffer_index = value - self.keyframe_map_index_base;
        assert!(self.next_buffer_index >= 0);
        assert!(
            self.next_buffer_index < self.buffers.len() as i64,
            "{}, size = {}",
            self.next_buffer_index,
            self.buffers.len()
        );
    }

    /// `CanSeekTo(timestamp)`.
    pub fn can_seek_to(&self, timestamp: TimeDelta) -> bool {
        let start_timestamp = max(
            TimeDelta::ZERO,
            self.get_start_timestamp() - self.get_fudge_room(),
        );
        !self.keyframe_map.is_empty()
            && start_timestamp <= timestamp
            && timestamp < self.get_buffered_end_timestamp()
    }

    /// `GetConfigIdAtTime(timestamp)`.
    ///
    /// # Panics
    ///
    /// Panics if `can_seek_to(timestamp)` is false.
    pub fn get_config_id_at_time(&self, timestamp: TimeDelta) -> i32 {
        debug_assert!(self.can_seek_to(timestamp));
        assert!(!self.keyframe_map.is_empty());

        let index = self.get_first_keyframe_at_or_before(timestamp);
        assert!(index < self.keyframe_map.len(), "no keyframe at or before");
        let buffer_index = to_index(self.keyframe_map[index].1 - self.keyframe_map_index_base);
        assert!(
            buffer_index < self.buffers.len(),
            "{}, size = {}",
            buffer_index,
            self.buffers.len()
        );
        self.buffers[buffer_index].get_config_id()
    }

    /// `SameConfigThruRange(start, end)`.
    ///
    /// # Panics
    ///
    /// Panics if `start` or `end` cannot be seeked to, or `start > end`.
    pub fn same_config_thru_range(&self, start: TimeDelta, end: TimeDelta) -> bool {
        debug_assert!(self.can_seek_to(start));
        debug_assert!(self.can_seek_to(end));
        debug_assert!(start <= end);
        assert!(!self.keyframe_map.is_empty());

        if start == end {
            return true;
        }

        let index = self.get_first_keyframe_at_or_before(start);
        assert!(index < self.keyframe_map.len());
        let mut buffer_index = to_index(self.keyframe_map[index].1 - self.keyframe_map_index_base);
        assert!(buffer_index < self.buffers.len());

        let start_config = self.buffers[buffer_index].get_config_id();
        buffer_index += 1;
        while buffer_index < self.buffers.len() && self.buffers[buffer_index].timestamp() <= end {
            if self.buffers[buffer_index].get_config_id() != start_config {
                return false;
            }
            buffer_index += 1;
        }

        true
    }

    /// `SplitRange(timestamp)`: moves the buffers from the first keyframe at or
    /// after `timestamp` into a new range. Returns `None` when there is no such
    /// keyframe, and the range is not changed.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty.
    pub fn split_range(&mut self, timestamp: TimeDelta) -> Option<SourceBufferRange> {
        assert!(!self.buffers.is_empty());

        // Find the first keyframe at or after |timestamp|.
        let new_beginning_keyframe = self.get_first_keyframe_at(timestamp, false);
        if new_beginning_keyframe == self.keyframe_map.len() {
            return None;
        }

        // Remove the data beginning at |keyframe_index| from |buffers_| and save
        // it into |removed_buffers|.
        let keyframe_index =
            to_index(self.keyframe_map[new_beginning_keyframe].1 - self.keyframe_map_index_base);
        assert!(keyframe_index < self.buffers.len());
        let removed_buffers: BufferQueue =
            self.buffers.iter().skip(keyframe_index).cloned().collect();

        let new_range_start_pts = max(timestamp, self.get_start_timestamp());
        debug_assert!(removed_buffers
            .front()
            .is_some_and(|b| new_range_start_pts <= b.timestamp()));

        self.keyframe_map.truncate(new_beginning_keyframe);
        self.free_buffer_range(keyframe_index);
        self.update_end_time_using_last_gop();

        // Create a new range with |removed_buffers|.
        let mut split_range = SourceBufferRange::new(
            self.gap_policy,
            &removed_buffers,
            new_range_start_pts,
            Rc::clone(&self.interbuffer_distance_cb),
        );

        // If the next buffer position is now in |split_range|, update the state
        // of this range and |split_range| accordingly.
        if self.next_buffer_index >= self.buffers.len() as i64 {
            split_range.next_buffer_index = self.next_buffer_index - keyframe_index as i64;

            let split_next = split_range.next_buffer_index;
            assert!(split_next >= 0);
            // The next buffer index can be one past the end of the buffers.
            assert!(split_next <= split_range.buffers.len() as i64);

            self.reset_next_buffer_position();
        }

        Some(split_range)
    }

    /// `TruncateAt(timestamp, deleted_buffers, is_exclusive)`: deletes the
    /// buffers from `timestamp`. Returns true when everything was deleted.
    pub fn truncate_at(
        &mut self,
        timestamp: TimeDelta,
        deleted_buffers: &mut BufferQueue,
        is_exclusive: bool,
    ) -> bool {
        // Find the place in |buffers_| where deleting begins, then truncate.
        let index = self.get_buffer_index_at(timestamp, is_exclusive);
        self.truncate_at_index(index, Some(deleted_buffers))
    }

    /// `DeleteGOPFromFront(deleted_buffers)`. Returns the bytes deleted.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty, or the first GOP holds the next buffer.
    pub fn delete_gop_from_front(&mut self, deleted_buffers: &mut BufferQueue) -> usize {
        debug_assert!(!self.buffers.is_empty());
        debug_assert!(!self.first_gop_contains_next_buffer_position());

        assert!(!self.keyframe_map.is_empty());
        // Delete the keyframe at the start of |keyframe_map_|.
        self.keyframe_map.pop_front();

        // Delete all the buffers that depend on the keyframe just deleted.
        let end_index = match self.keyframe_map.front() {
            Some((_, value)) => to_index(value - self.keyframe_map_index_base),
            None => self.buffers.len(),
        };
        assert!(end_index <= self.buffers.len());

        // Delete buffers from the beginning up to, but not including, the next
        // keyframe.
        let mut total_bytes_deleted = 0usize;
        let mut buffers_deleted = 0i64;
        for _ in 0..end_index {
            let Some(buffer) = self.buffers.pop_front() else {
                break;
            };
            let bytes_deleted = buffer.get_memory_usage();
            debug_assert!(self.memory_usage_in_bytes >= bytes_deleted);
            self.memory_usage_in_bytes -= bytes_deleted;
            total_bytes_deleted += bytes_deleted;
            deleted_buffers.push_back(buffer);
            buffers_deleted += 1;
        }

        // Update |keyframe_map_index_base_| to account for the deleted buffers.
        self.keyframe_map_index_base += buffers_deleted;

        if self.next_buffer_index > -1 {
            self.next_buffer_index -= buffers_deleted;
            assert!(
                self.next_buffer_index >= 0,
                "{}, deleted {}",
                self.next_buffer_index,
                buffers_deleted
            );
        }

        // Invalidate the range start time if the first buffer was deleted.
        if buffers_deleted > 0 {
            self.range_start_pts = NO_TIMESTAMP;
            // Reset the range end time if there are no more buffers.
            if self.buffers.is_empty() {
                self.highest_frame = None;
            }
        }

        total_bytes_deleted
    }

    /// `DeleteGOPFromBack(deleted_buffers)`. Returns the bytes deleted.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty, or the last GOP holds the next buffer.
    pub fn delete_gop_from_back(&mut self, deleted_buffers: &mut BufferQueue) -> usize {
        debug_assert!(!self.buffers.is_empty());
        debug_assert!(!self.last_gop_contains_next_buffer_position());

        // Remove the last GOP's keyframe from the |keyframe_map_|.
        assert!(!self.keyframe_map.is_empty());
        let back_value = self.keyframe_map.back().map(|(_, v)| *v).unwrap_or(0);
        self.keyframe_map.pop_back();

        // The index of the first buffer in the last GOP is the new size of
        // |buffers_| after that GOP is deleted.
        let goal_size = to_index(back_value - self.keyframe_map_index_base);
        assert!(goal_size <= self.buffers.len());

        let mut total_bytes_deleted = 0usize;
        while self.buffers.len() != goal_size {
            let Some(buffer) = self.buffers.pop_back() else {
                break;
            };
            let bytes_deleted = buffer.get_memory_usage();
            debug_assert!(self.memory_usage_in_bytes >= bytes_deleted);
            self.memory_usage_in_bytes -= bytes_deleted;
            total_bytes_deleted += bytes_deleted;
            // Each removed buffer goes to the front, so that |deleted_buffers|
            // is in nondecreasing order.
            deleted_buffers.push_front(buffer);
        }

        self.update_end_time_using_last_gop();

        total_bytes_deleted
    }

    /// `GetRemovalGOP(start, end, bytes_to_free, removal_end_timestamp)`.
    /// Returns the size of the GOPs that would be removed. Sets
    /// `removal_end_timestamp` only when the size is not zero.
    ///
    /// # Panics
    ///
    /// Panics if an index is not in the range, as the C++ `CHECK`s do.
    pub fn get_removal_gop(
        &self,
        start_timestamp: TimeDelta,
        end_timestamp: TimeDelta,
        total_bytes_to_free: usize,
        removal_end_timestamp: &mut TimeDelta,
    ) -> usize {
        let mut bytes_removed = 0usize;

        let mut gop_itr = self.get_first_keyframe_at(start_timestamp, false);
        if gop_itr == self.keyframe_map.len() {
            return 0;
        }
        let keyframe_index = to_index(self.keyframe_map[gop_itr].1 - self.keyframe_map_index_base);
        assert!(keyframe_index < self.buffers.len());
        let mut buffer_index = keyframe_index;
        let mut gop_end = self.keyframe_map.len();
        if end_timestamp < self.get_buffered_end_timestamp() {
            gop_end = self.get_first_keyframe_at_or_before(end_timestamp);
        }

        // Check if the removal range is within a GOP and skip the loop if so.
        // [keyframe]...[start_timestamp]...[end_timestamp]...[keyframe]
        if gop_itr != 0 && gop_itr - 1 == gop_end {
            gop_end = gop_itr;
        }

        while gop_itr != gop_end && bytes_removed < total_bytes_to_free {
            gop_itr += 1;

            let mut gop_size = 0usize;
            let next_gop_index = if gop_itr == self.keyframe_map.len() {
                self.buffers.len()
            } else {
                to_index(self.keyframe_map[gop_itr].1 - self.keyframe_map_index_base)
            };
            assert!(next_gop_index <= self.buffers.len());
            while buffer_index < next_gop_index {
                gop_size += self.buffers[buffer_index].get_memory_usage();
                buffer_index += 1;
            }

            bytes_removed += gop_size;
        }
        if bytes_removed > 0 {
            *removal_end_timestamp = if gop_itr == self.keyframe_map.len() {
                self.get_buffered_end_timestamp()
            } else {
                self.keyframe_map[gop_itr].0
            };
        }
        bytes_removed
    }

    /// `FirstGOPEarlierThanMediaTime(media_time)`.
    ///
    /// # Panics
    ///
    /// Panics if the range has no keyframe.
    pub fn first_gop_earlier_than_media_time(&self, media_time: TimeDelta) -> bool {
        assert!(!self.keyframe_map.is_empty());
        if self.keyframe_map.len() == 1 {
            return self.get_buffered_end_timestamp() <= media_time;
        }
        self.keyframe_map[1].0 <= media_time
    }

    /// `FirstGOPContainsNextBufferPosition()`.
    ///
    /// # Panics
    ///
    /// Panics if the range has a next buffer position but no keyframe.
    pub fn first_gop_contains_next_buffer_position(&self) -> bool {
        if !self.has_next_buffer_position() {
            return false;
        }
        // If there is only one GOP, it must contain the next buffer position.
        assert!(!self.keyframe_map.is_empty());
        if self.keyframe_map.len() == 1 {
            return true;
        }
        self.next_buffer_index < self.keyframe_map[1].1 - self.keyframe_map_index_base
    }

    /// `LastGOPContainsNextBufferPosition()`.
    ///
    /// # Panics
    ///
    /// Panics if the range has a next buffer position but no keyframe.
    pub fn last_gop_contains_next_buffer_position(&self) -> bool {
        if !self.has_next_buffer_position() {
            return false;
        }
        // If there is only one GOP, it must contain the next buffer position.
        assert!(!self.keyframe_map.is_empty());
        if self.keyframe_map.len() == 1 {
            return true;
        }
        let last_gop = self.keyframe_map.back().map(|(_, v)| *v).unwrap_or(0);
        last_gop - self.keyframe_map_index_base <= self.next_buffer_index
    }

    /// `GetNextTimestamp()`.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty or has no next buffer position.
    pub fn get_next_timestamp(&self) -> TimeDelta {
        assert!(!self.buffers.is_empty(), "{}", self.next_buffer_index);
        assert!(
            self.has_next_buffer_position(),
            "{}, size={}",
            self.next_buffer_index,
            self.buffers.len()
        );
        if self.next_buffer_index >= self.buffers.len() as i64 {
            return NO_TIMESTAMP;
        }
        self.buffers[to_index(self.next_buffer_index)].timestamp()
    }

    /// `GetStartTimestamp()`.
    pub fn get_start_timestamp(&self) -> TimeDelta {
        debug_assert!(!self.buffers.is_empty());
        if self.range_start_pts == NO_TIMESTAMP {
            return self
                .buffers
                .front()
                .map(|b| b.timestamp())
                .unwrap_or(NO_TIMESTAMP);
        }
        self.range_start_pts
    }

    /// `GetEndTimestamp()`: the highest presentation timestamp in the last GOP.
    pub fn get_end_timestamp(&self) -> TimeDelta {
        debug_assert!(!self.buffers.is_empty());
        self.highest_frame
            .as_ref()
            .map(|b| b.timestamp())
            .unwrap_or(NO_TIMESTAMP)
    }

    /// `GetLastGOPKeyframeTimestamp()`.
    ///
    /// # Panics
    ///
    /// Panics if the range has no keyframe.
    pub fn get_last_gop_keyframe_timestamp(&self) -> TimeDelta {
        assert!(!self.keyframe_map.is_empty());
        self.keyframe_map
            .back()
            .map(|(t, _)| *t)
            .unwrap_or(NO_TIMESTAMP)
    }

    /// `GetBufferedEndTimestamp()`: the end of the buffered region. A zero
    /// duration of the last buffer is taken as one microsecond.
    pub fn get_buffered_end_timestamp(&self) -> TimeDelta {
        debug_assert!(!self.buffers.is_empty());
        let mut duration = self
            .highest_frame
            .as_ref()
            .map(|b| b.duration())
            .unwrap_or(NO_TIMESTAMP);

        // FrameProcessor should protect against unknown buffer durations.
        debug_assert!(duration != NO_TIMESTAMP);

        // media::Ranges<TimeDelta>::Add() ignores zero duration ranges, so
        // report 1 microsecond for a zero duration buffer.
        if duration == TimeDelta::ZERO {
            duration = TimeDelta::from_micros(1);
        }

        self.get_end_timestamp() + duration
    }

    /// `BelongsToRange(timestamp)`: whether a buffer at `timestamp` would be in
    /// this range, including one appended to the end.
    pub fn belongs_to_range(&self, timestamp: TimeDelta) -> bool {
        debug_assert!(!self.buffers.is_empty());
        self.is_next_in_presentation_sequence(timestamp)
            || (self.get_start_timestamp() <= timestamp && timestamp <= self.get_end_timestamp())
    }

    /// `FindHighestBufferedTimestampAtOrBefore(timestamp)`.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty, or `timestamp` does not belong to it.
    pub fn find_highest_buffered_timestamp_at_or_before(&self, timestamp: TimeDelta) -> TimeDelta {
        debug_assert!(!self.buffers.is_empty());
        debug_assert!(self.belongs_to_range(timestamp));
        assert!(!self.keyframe_map.is_empty());

        let first_keyframe = self.keyframe_map[0].0;
        if first_keyframe > timestamp {
            // If the first keyframe starts after |timestamp|, the range start
            // (which can be earlier) is the result.
            let range_start = self.get_start_timestamp();
            debug_assert!(
                timestamp >= range_start,
                "BelongsToRange() semantics failed."
            );
            return range_start;
        }

        if first_keyframe == timestamp {
            return timestamp;
        }

        let key_index = self.get_first_keyframe_at_or_before(timestamp);
        assert!(
            key_index < self.keyframe_map.len(),
            "BelongsToRange() semantics failed."
        );
        let key_position = to_index(self.keyframe_map[key_index].1 - self.keyframe_map_index_base);
        assert!(key_position < self.buffers.len());

        // Scan forward in |buffers_| for the highest frame with a timestamp at
        // or before |timestamp|. Stop at the first frame after it.
        let mut cur_frame_time = self.buffers[key_position].timestamp();
        let mut result = cur_frame_time;
        let mut search = key_position + 1;
        loop {
            result = max(result, cur_frame_time);
            if search == self.buffers.len() {
                return result;
            }
            cur_frame_time = self.buffers[search].timestamp();
            if cur_frame_time > timestamp {
                return result;
            }
            search += 1;
        }
    }

    /// `NextKeyframeTimestamp(timestamp)`: the timestamp of the keyframe at or
    /// after `timestamp`, or `NO_TIMESTAMP`.
    pub fn next_keyframe_timestamp(&self, timestamp: TimeDelta) -> TimeDelta {
        debug_assert!(!self.keyframe_map.is_empty());

        if timestamp < self.get_start_timestamp() || timestamp >= self.get_buffered_end_timestamp()
        {
            return NO_TIMESTAMP;
        }

        let index = self.get_first_keyframe_at(timestamp, false);
        if index == self.keyframe_map.len() {
            return NO_TIMESTAMP;
        }
        let key = self.keyframe_map[index].0;

        // If the timestamp is in the gap between the start of the coded frame
        // group and the first buffer, pretend there is a keyframe there.
        if index == 0 && timestamp > self.range_start_pts && timestamp < key {
            return timestamp;
        }

        key
    }

    /// `KeyframeBeforeTimestamp(timestamp)`: the closest keyframe at or before
    /// `timestamp`, or `NO_TIMESTAMP`.
    pub fn keyframe_before_timestamp(&self, timestamp: TimeDelta) -> TimeDelta {
        debug_assert!(!self.keyframe_map.is_empty());

        if timestamp < self.get_start_timestamp() || timestamp >= self.get_buffered_end_timestamp()
        {
            return NO_TIMESTAMP;
        }

        self.keyframe_map[self.get_first_keyframe_at_or_before(timestamp)].0
    }

    /// `GetBuffersInRange(start, end, buffers)`: appends the buffers that
    /// overlap `[start, end)`. Returns false when no buffer was added.
    pub fn get_buffers_in_range(
        &self,
        start: TimeDelta,
        end: TimeDelta,
        buffers: &mut BufferQueue,
    ) -> bool {
        // Find the nearest buffer with a timestamp <= start.
        let first_timestamp = self.keyframe_before_timestamp(start);
        if first_timestamp == NO_TIMESTAMP {
            return false;
        }

        // Find all buffers involved in the range.
        let previous_size = buffers.len();
        let mut index = self.get_buffer_itr_at(first_timestamp, false);
        while index < self.buffers.len() {
            let buffer = &self.buffers[index];
            index += 1;
            // Buffers without a duration are not supported, so bail out.
            if buffer.duration() == NO_TIMESTAMP || buffer.duration() <= TimeDelta::ZERO {
                return false;
            }
            if buffer.timestamp() >= end {
                break;
            }

            if buffer.timestamp() + buffer.duration() <= start {
                continue;
            }

            buffers.push_back(Arc::clone(buffer));
        }
        previous_size < buffers.len()
    }

    /// `GetMemoryUsage()`: the memory taken by the buffered data, in bytes.
    pub fn get_memory_usage(&self) -> usize {
        self.memory_usage_in_bytes
    }

    /// `FreeBufferRange(starting_point, ending_point)`. The C++ end point is
    /// always `end()` at the call sites, so only the start is taken here.
    fn free_buffer_range(&mut self, starting_point: usize) {
        for buffer in self.buffers.iter().skip(starting_point) {
            let item_size = buffer.get_memory_usage();
            debug_assert!(self.memory_usage_in_bytes >= item_size);
            self.memory_usage_in_bytes -= item_size;
        }
        self.buffers.truncate(starting_point);
    }

    /// `TruncateAt(starting_point, deleted_buffers)`: deletes the buffers from
    /// index `starting_point`. Returns true when the range is now empty.
    ///
    /// # Panics
    ///
    /// Panics if `starting_point` is past the end of the buffers.
    fn truncate_at_index(
        &mut self,
        starting_point: usize,
        deleted_buffers: Option<&mut BufferQueue>,
    ) -> bool {
        assert!(starting_point <= self.buffers.len());

        // Return if nothing is deleted.
        if starting_point == self.buffers.len() {
            return self.buffers.is_empty();
        }

        // Reset the next buffer index if the buffer that is next is deleted.
        if self.has_next_buffer_position() && to_index(self.next_buffer_index) >= starting_point {
            if self.has_next_buffer() {
                if let Some(deleted) = deleted_buffers {
                    let next = to_index(self.next_buffer_index);
                    let saved: BufferQueue = self.buffers.iter().skip(next).cloned().collect();
                    *deleted = saved;
                }
            }
            self.reset_next_buffer_position();
        }

        // Remove keyframes from |starting_point| onward.
        let starting_timestamp = self.buffers[starting_point].timestamp();
        let first_removed = self
            .keyframe_map
            .partition_point(|(t, _)| *t < starting_timestamp);
        self.keyframe_map.truncate(first_removed);

        // Remove everything from |starting_point| onward.
        self.free_buffer_range(starting_point);

        self.update_end_time_using_last_gop();
        self.buffers.is_empty()
    }

    /// `UpdateEndTimeUsingLastGOP()`: sets `highest_frame` to the frame with the
    /// highest PTS in the last GOP.
    ///
    /// # Panics
    ///
    /// Panics if the range has buffers but no keyframe.
    fn update_end_time_using_last_gop(&mut self) {
        if self.buffers.is_empty() {
            self.highest_frame = None;
            return;
        }

        self.highest_frame = None;

        assert!(!self.keyframe_map.is_empty());
        let last_gop_index = to_index(
            self.keyframe_map.back().map(|(_, v)| *v).unwrap_or(0) - self.keyframe_map_index_base,
        );
        assert!(last_gop_index < self.buffers.len());
        let last_gop: Vec<Arc<StreamParserBuffer>> =
            self.buffers.iter().skip(last_gop_index).cloned().collect();
        for buffer in last_gop {
            self.update_end_time(buffer);
        }
    }

    /// `GetFudgeRoom()`: how far from the start or end of the range a buffer can
    /// be and still count as part of it. Twice the approximate duration.
    fn get_fudge_room(&self) -> TimeDelta {
        self.get_approximate_duration().mul(2)
    }

    /// `GetApproximateDuration()`: the largest interbuffer distance.
    fn get_approximate_duration(&self) -> TimeDelta {
        let max_interbuffer_distance = (self.interbuffer_distance_cb)();
        debug_assert!(max_interbuffer_distance != NO_TIMESTAMP);
        max_interbuffer_distance
    }

    /// `UpdateEndTime(new_buffer)`: sets `highest_frame` if `new_buffer` has a
    /// higher PTS, or the same PTS and at least the same duration, or if the
    /// range was empty.
    fn update_end_time(&mut self, new_buffer: Arc<StreamParserBuffer>) {
        let timestamp = new_buffer.timestamp();
        let duration = new_buffer.duration();
        debug_assert!(timestamp != NO_TIMESTAMP);
        debug_assert!(timestamp >= TimeDelta::ZERO);
        debug_assert!(duration >= TimeDelta::ZERO);

        let replace = match &self.highest_frame {
            None => true,
            Some(highest) => {
                highest.timestamp() < timestamp
                    || (highest.timestamp() == timestamp && highest.duration() <= duration)
            }
        };
        if replace {
            self.highest_frame = Some(new_buffer);
        }
    }

    /// `IsNextInPresentationSequence(timestamp)`: whether `timestamp` may be the
    /// next presentation timestamp after `highest_frame`.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty.
    fn is_next_in_presentation_sequence(&self, timestamp: TimeDelta) -> bool {
        debug_assert!(timestamp != NO_TIMESTAMP);
        assert!(!self.buffers.is_empty());
        let highest_timestamp = self
            .highest_frame
            .as_ref()
            .map(|b| b.timestamp())
            .unwrap_or(NO_TIMESTAMP);
        debug_assert!(highest_timestamp != NO_TIMESTAMP);
        highest_timestamp == timestamp
            || (highest_timestamp < timestamp
                && (self.gap_policy == GapPolicy::AllowGaps
                    || timestamp <= highest_timestamp + self.get_fudge_room()))
    }

    /// `IsNextInDecodeSequence(decode_timestamp)`: whether `decode_timestamp`
    /// may continue the decode sequence after the last buffer.
    ///
    /// # Panics
    ///
    /// Panics if the range is empty.
    fn is_next_in_decode_sequence(&self, decode_timestamp: DecodeTimestamp) -> bool {
        let Some(last) = self.buffers.back() else {
            panic!("the range must not be empty");
        };
        let end = last.get_decode_timestamp();
        end == decode_timestamp
            || (end < decode_timestamp
                && (self.gap_policy == GapPolicy::AllowGaps
                    || decode_timestamp <= end + self.get_fudge_room()))
    }

    /// `NextRangeStartTimeForAppendRangeToEnd(range)`: the start time to use
    /// when `range` is appended to the end of this one, or `NO_TIMESTAMP`.
    ///
    /// # Panics
    ///
    /// Panics if either range is empty.
    fn next_range_start_time_for_append_range_to_end(
        &self,
        range: &SourceBufferRange,
    ) -> TimeDelta {
        assert!(!self.buffers.is_empty());
        assert!(!range.buffers.is_empty());

        let next_range_first_buffer_time = range.buffers[0].timestamp();
        let this_range_end_time = self.get_end_timestamp();
        if next_range_first_buffer_time < this_range_end_time {
            return NO_TIMESTAMP;
        }

        let next_range_start_time = range.get_start_timestamp();
        debug_assert!(next_range_start_time <= next_range_first_buffer_time);

        if next_range_start_time >= this_range_end_time {
            return next_range_start_time;
        }

        this_range_end_time
    }

    /// `GetBufferIndexAt(timestamp, skip_given_timestamp)`: the index of the
    /// first buffer at or after `timestamp` (strictly after when
    /// `skip_given_timestamp`), or `buffers.len()` when there is none.
    ///
    /// # Panics
    ///
    /// Panics if the keyframe index is not in the range.
    fn get_buffer_index_at(&self, timestamp: TimeDelta, skip_given_timestamp: bool) -> usize {
        // Find the GOP containing |timestamp|, or the end when none contains it.
        let gop_iter = self.get_first_keyframe_at_or_before(timestamp);
        if gop_iter == self.keyframe_map.len() {
            return self.buffers.len();
        }

        // Then scan forward in this GOP, in decode order, for the first frame
        // with a PTS at or after |timestamp| (strictly after when skipping).
        // A linear scan is needed since the PTS order may differ from the DTS
        // order inside a GOP.
        debug_assert!(!self.buffers.is_empty());
        let mut search_index =
            to_index(self.keyframe_map[gop_iter].1 - self.keyframe_map_index_base);
        assert!(search_index < self.buffers.len());

        let next_gop_index = if gop_iter + 1 == self.keyframe_map.len() {
            self.buffers.len()
        } else {
            to_index(self.keyframe_map[gop_iter + 1].1 - self.keyframe_map_index_base)
        };
        assert!(next_gop_index <= self.buffers.len());

        while search_index != next_gop_index {
            let buffer_timestamp = self.buffers[search_index].timestamp();
            if buffer_timestamp > timestamp
                || (!skip_given_timestamp && buffer_timestamp == timestamp)
            {
                break;
            }
            search_index += 1;
        }

        search_index
    }

    /// `GetBufferItrAt(timestamp, skip_given_timestamp)`. The C++ iterator is
    /// the index of the buffer here.
    fn get_buffer_itr_at(&self, timestamp: TimeDelta, skip_given_timestamp: bool) -> usize {
        self.get_buffer_index_at(timestamp, skip_given_timestamp)
    }

    /// `GetFirstKeyframeAt(timestamp, skip_given_timestamp)`: the position of
    /// the first keyframe at or after `timestamp` (strictly after when
    /// `skip_given_timestamp`), or the length of the map when there is none.
    fn get_first_keyframe_at(&self, timestamp: TimeDelta, skip_given_timestamp: bool) -> usize {
        if skip_given_timestamp {
            self.keyframe_map.partition_point(|(t, _)| *t <= timestamp)
        } else {
            self.keyframe_map.partition_point(|(t, _)| *t < timestamp)
        }
    }

    /// `GetFirstKeyframeAtOrBefore(timestamp)`: the position of the last
    /// keyframe at or before `timestamp`. The position is the length of the map
    /// when there is no such keyframe.
    fn get_first_keyframe_at_or_before(&self, timestamp: TimeDelta) -> usize {
        let mut result = self.keyframe_map.partition_point(|(t, _)| *t < timestamp);
        // The first keyframe at or after |timestamp| is found, so the previous
        // one is wanted, unless that keyframe is exactly |timestamp|.
        if result != 0
            && (result == self.keyframe_map.len() || self.keyframe_map[result].0 != timestamp)
        {
            result -= 1;
        }
        result
    }

    /// `ToStringForDebugging()`.
    pub fn to_string_for_debugging(&self) -> String {
        let mut result = String::new();
        let _ = writeln!(
            result,
            "keyframe_map_index_base_={}, buffers.size()={}, keyframe_map_.size()={}, keyframe_map_:",
            self.keyframe_map_index_base,
            self.buffers.len(),
            self.keyframe_map.len()
        );
        for (time_delta, idx) in &self.keyframe_map {
            let _ = writeln!(
                result,
                "\t pts {}, unadjusted idx = {}",
                time_delta.in_micros(),
                idx
            );
        }
        result
    }
}
