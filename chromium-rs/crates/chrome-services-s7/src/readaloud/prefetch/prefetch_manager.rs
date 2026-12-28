// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/prefetch/prefetch_manager.{h,cc}`.
//!
//! Differences from the C++:
//! - The timeline is shared as `Rc<RefCell<PlaybackTimeline>>`, because the
//!   C++ keeps a non-owning pointer that the owner changes between calls.
//!   Borrows of the timeline are never held while the synthesis callback runs.
//! - `base::WeakPtr` is a `Weak<()>` token. `ResetSession` replaces the token,
//!   so older tokens stop upgrading, as `InvalidateWeakPtrs()` does in C++.
//! - `LOG(WARNING)` and the C++ `SEQUENCE_CHECKER` are not ported.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use chrome_services_s2::readaloud::timeline::playback_timeline::PlaybackTimeline;
use chromium_base::time::TimeDelta;
use chromium_mojom::chrome::common::readaloud::read_aloud::Speaker;
use media_base_s10::read_aloud_constants::AUDIO_BUFFER_PREFETCH_WATERMARK;
use media_base_s5::decoder_buffer::DecoderBuffer;

use crate::readaloud::prefetch::prefetch_mode_scheduler::{PrefetchMode, PrefetchModeScheduler};
use chrome_installer_s1::chrome::services::readaloud::word_timing::WordTiming;

/// Maximum number of sentence chunks to prefetch ahead in a single evaluation.
const MAX_PREFETCH_LOOKAHEAD: usize = 5;

/// `readaloud::SynthesisResultStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SynthesisResultStatus {
    #[default]
    Success = 0,
    /// MES service failure or empty audio payload.
    SynthesisError = 1,
    /// Malformed Opus or unparseable payload.
    CorruptData = 2,
}

/// `readaloud::CachedCompressedSegment`: compressed audio, status and word
/// timings of one sentence chunk.
#[derive(Clone, Default)]
pub struct CachedCompressedSegment {
    /// `status`.
    pub status: SynthesisResultStatus,
    /// `opus_buffer`. `None` is the null `scoped_refptr`.
    pub opus_buffer: Option<Rc<DecoderBuffer>>,
    /// `timings`.
    pub timings: Vec<WordTiming>,
}

impl CachedCompressedSegment {
    /// `CachedCompressedSegment(opus_buffer, timings, status)`.
    pub fn new(
        opus_buffer: Option<Rc<DecoderBuffer>>,
        timings: Vec<WordTiming>,
        status: SynthesisResultStatus,
    ) -> Self {
        Self {
            status,
            opus_buffer,
            timings,
        }
    }
}

/// The callback that `RequestSynthesisCallback` is: `(chunk_index, text,
/// speaker)`.
pub type RequestSynthesisCallback = Box<dyn FnMut(u32, &[u16], Speaker)>;

/// `readaloud::PrefetchManager`.
pub struct PrefetchManager {
    /// `timeline_`: the document timeline, owned by the controller.
    timeline: Rc<RefCell<PlaybackTimeline>>,
    /// `mode_scheduler_`.
    mode_scheduler: PrefetchModeScheduler,
    /// `session_cache_`, indexed by chunk index.
    session_cache: BTreeMap<u32, CachedCompressedSegment>,
    /// `request_synthesis_callback_`.
    request_synthesis_callback: Option<RequestSynthesisCallback>,
    /// `inflight_requests_`.
    inflight_requests: BTreeSet<u32>,
    /// `pending_requests_`.
    pending_requests: VecDeque<u32>,
    /// `session_sequence_id_`.
    session_sequence_id: u64,
    /// The token that `GetWeakPtr()` hands out. It is replaced on `ResetSession()`.
    weak_token: Rc<()>,
}

impl PrefetchManager {
    /// `kMaxConcurrentRequests`.
    pub const MAX_CONCURRENT_REQUESTS: usize = 3;

    /// `PrefetchManager(timeline)`.
    pub fn new(timeline: Rc<RefCell<PlaybackTimeline>>) -> Self {
        Self {
            timeline,
            mode_scheduler: PrefetchModeScheduler::new(),
            session_cache: BTreeMap::new(),
            request_synthesis_callback: None,
            inflight_requests: BTreeSet::new(),
            pending_requests: VecDeque::new(),
            session_sequence_id: 0,
            weak_token: Rc::new(()),
        }
    }

    /// `SetRequestSynthesisCallback(callback)`. Also issues the pending requests.
    pub fn set_request_synthesis_callback(&mut self, callback: RequestSynthesisCallback) {
        self.request_synthesis_callback = Some(callback);
        self.maybe_issue_synthesis_request();
    }

    /// `ResetSession()`: clears the cache, resets the mode, cancels requests
    /// and invalidates the weak pointers.
    pub fn reset_session(&mut self) {
        self.session_cache.clear();
        self.mode_scheduler.reset();
        self.cancel_inflight_requests();
        self.weak_token = Rc::new(());
    }

    /// `CancelInflightRequests()`: bumps the sequence ID and clears the in-flight
    /// and pending requests.
    pub fn cancel_inflight_requests(&mut self) {
        self.session_sequence_id += 1;
        self.inflight_requests.clear();
        self.pending_requests.clear();
    }

    /// `SchedulePrefetch(chunk_index)`.
    pub fn schedule_prefetch(&mut self, chunk_index: u32) {
        if chunk_index as usize >= self.get_timeline_chunk_count() {
            return;
        }
        if self.session_cache.contains_key(&chunk_index)
            || self.inflight_requests.contains(&chunk_index)
            || self.pending_requests.contains(&chunk_index)
        {
            return;
        }
        self.pending_requests.push_back(chunk_index);
        self.maybe_issue_synthesis_request();
    }

    /// `OnSynthesisResponse(sequence_id, chunk_index, opus_buffer, timings)`.
    /// Responses for another session sequence, or for a chunk that is not in
    /// flight, are dropped.
    pub fn on_synthesis_response(
        &mut self,
        sequence_id: u64,
        chunk_index: u32,
        opus_buffer: Option<Rc<DecoderBuffer>>,
        timings: Vec<WordTiming>,
    ) {
        if sequence_id != self.session_sequence_id {
            return;
        }
        if !self.inflight_requests.contains(&chunk_index) {
            return;
        }
        self.inflight_requests.remove(&chunk_index);

        match opus_buffer {
            Some(buffer) if !buffer.empty() => {
                self.insert_cached_segment(
                    chunk_index,
                    Some(buffer),
                    timings,
                    SynthesisResultStatus::Success,
                );
            }
            // Synthesis error or empty audio buffer.
            _ => {
                self.insert_cached_segment(
                    chunk_index,
                    None,
                    Vec::new(),
                    SynthesisResultStatus::SynthesisError,
                );
            }
        }
        self.maybe_issue_synthesis_request();
    }

    /// `UpdatePrefetchMode(current_buffered_duration)`.
    pub fn update_prefetch_mode(&mut self, current_buffered_duration: TimeDelta) -> PrefetchMode {
        self.mode_scheduler.update_mode(current_buffered_duration)
    }

    /// `GetPrefetchMode()`.
    pub fn get_prefetch_mode(&self) -> PrefetchMode {
        self.mode_scheduler.get_prefetch_mode()
    }

    /// `GetTargetPrefetchDuration()`.
    pub fn get_target_prefetch_duration(&self) -> TimeDelta {
        self.mode_scheduler.get_target_prefetch_duration()
    }

    /// `HasCachedSegment(chunk_index)`: true only for a successful, non-empty
    /// segment.
    pub fn has_cached_segment(&self, chunk_index: u32) -> bool {
        self.session_cache.get(&chunk_index).is_some_and(|segment| {
            segment.status == SynthesisResultStatus::Success
                && segment
                    .opus_buffer
                    .as_ref()
                    .is_some_and(|buffer| !buffer.empty())
        })
    }

    /// `GetCachedSegment(chunk_index)`.
    pub fn get_cached_segment(&self, chunk_index: u32) -> Option<&CachedCompressedSegment> {
        self.session_cache.get(&chunk_index)
    }

    /// `InsertCachedSegment(chunk_index, opus_buffer, timings, status)`.
    /// An index past the end of a non-empty timeline is ignored.
    pub fn insert_cached_segment(
        &mut self,
        chunk_index: u32,
        opus_buffer: Option<Rc<DecoderBuffer>>,
        timings: Vec<WordTiming>,
        status: SynthesisResultStatus,
    ) {
        let count = self.get_timeline_chunk_count();
        if count > 0 && chunk_index as usize >= count {
            return;
        }
        self.session_cache.insert(
            chunk_index,
            CachedCompressedSegment::new(opus_buffer, timings, status),
        );
    }

    /// `ClearCache()`: drops the cached audio and resets the mode.
    pub fn clear_cache(&mut self) {
        self.session_cache.clear();
        self.mode_scheduler.reset();
    }

    /// `GetTimelineChunkCount()`.
    pub fn get_timeline_chunk_count(&self) -> usize {
        self.timeline.borrow().get_chunk_count()
    }

    /// `GetCurrentSequenceId()`.
    pub fn get_current_sequence_id(&self) -> u64 {
        self.session_sequence_id
    }

    /// `GetInflightRequestCount()`.
    pub fn get_inflight_request_count(&self) -> usize {
        self.inflight_requests.len()
    }

    /// `GetWeakPtr()`. The token stays upgradable until the next `ResetSession()`.
    pub fn get_weak_ptr(&self) -> Weak<()> {
        Rc::downgrade(&self.weak_token)
    }

    /// `GetRequiredPrefetchChunks(current_chunk_index, current_buffered_duration)`.
    ///
    /// Returns the uncached indices in the lookahead window that starts at
    /// `current_chunk_index`. Returns nothing when the buffer already holds the
    /// watermark, or when the duration is negative.
    pub fn get_required_prefetch_chunks(
        &self,
        current_chunk_index: usize,
        current_buffered_duration: TimeDelta,
    ) -> Vec<u32> {
        let total_chunks = self.get_timeline_chunk_count();
        if current_chunk_index >= total_chunks
            || current_buffered_duration < TimeDelta::ZERO
            || current_buffered_duration >= AUDIO_BUFFER_PREFETCH_WATERMARK
        {
            return Vec::new();
        }
        let end_idx = total_chunks.min(current_chunk_index + MAX_PREFETCH_LOOKAHEAD);
        (current_chunk_index..end_idx)
            .map(|i| i as u32)
            .filter(|chunk_idx| !self.session_cache.contains_key(chunk_idx))
            .collect()
    }

    /// `MaybeIssueSynthesisRequest()`: dispatches pending requests while there
    /// are free concurrency slots.
    fn maybe_issue_synthesis_request(&mut self) {
        if self.request_synthesis_callback.is_none() {
            return;
        }
        while !self.pending_requests.is_empty()
            && self.inflight_requests.len() < Self::MAX_CONCURRENT_REQUESTS
        {
            let Some(next_index) = self.pending_requests.pop_front() else {
                break;
            };
            // Copy the text out, so that no timeline borrow is held during the callback.
            let chunk = {
                let timeline = self.timeline.borrow();
                let chunks = timeline.chunks();
                chunks
                    .get(next_index as usize)
                    .map(|chunk| (chunk.text.to_vec(), chunk.speaker))
            };
            let Some((text, speaker)) = chunk else {
                // Out of bounds.
                continue;
            };
            if self.session_cache.contains_key(&next_index)
                || self.inflight_requests.contains(&next_index)
            {
                // Already cached, or already in flight.
                continue;
            }
            self.inflight_requests.insert(next_index);
            if let Some(callback) = self.request_synthesis_callback.as_mut() {
                callback(next_index, &text, speaker);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_services_s1::readaloud::chunking::text_chunker::SentenceBreaker;
    use chrome_services_s2::readaloud::timeline::playback_timeline::{WordBreaker, WordSegment};
    use chromium_mojom::chrome::common::readaloud::read_aloud::TextSegment;

    /// A sentence and word breaker that stands in for ICU: a sentence ends after
    /// each full stop and the spaces that follow it, and words are runs of
    /// letters and digits.
    struct FakeBreaker;

    impl SentenceBreaker for FakeBreaker {
        fn sentence_ends(&self, text: &[u16], _locale_tag: Option<&str>) -> Option<Vec<usize>> {
            let mut ends = Vec::new();
            let mut i = 0;
            while i < text.len() {
                if text[i] == u16::from(b'.') {
                    let mut end = i + 1;
                    while end < text.len() && text[end] == u16::from(b' ') {
                        end += 1;
                    }
                    ends.push(end);
                    i = end;
                } else {
                    i += 1;
                }
            }
            if !text.is_empty() && ends.last() != Some(&text.len()) {
                ends.push(text.len());
            }
            Some(ends)
        }
    }

    fn is_word_unit(unit: u16) -> bool {
        char::from_u32(u32::from(unit)).is_some_and(char::is_alphanumeric)
    }

    impl WordBreaker for FakeBreaker {
        fn word_segments(&self, text: &[u16]) -> Option<Vec<WordSegment>> {
            let mut segments = Vec::new();
            let mut start = 0;
            while start < text.len() {
                let is_word = is_word_unit(text[start]);
                let mut end = start + 1;
                while end < text.len() && is_word_unit(text[end]) == is_word {
                    end += 1;
                }
                segments.push(WordSegment {
                    start,
                    end,
                    is_word,
                });
                start = end;
            }
            Some(segments)
        }
    }

    fn new_timeline() -> Rc<RefCell<PlaybackTimeline>> {
        Rc::new(RefCell::new(PlaybackTimeline::new(Box::new(FakeBreaker))))
    }

    /// `SetTimelineFromStrings`: resets the session, then replaces the text.
    fn set_timeline_from_strings(
        manager: &mut PrefetchManager,
        timeline: &Rc<RefCell<PlaybackTimeline>>,
        texts: &[&str],
    ) {
        manager.reset_session();
        set_timeline_text(timeline, texts, Speaker::kSpeaker1);
    }

    fn set_timeline_text(
        timeline: &Rc<RefCell<PlaybackTimeline>>,
        texts: &[&str],
        speaker: Speaker,
    ) {
        let mut timeline = timeline.borrow_mut();
        timeline.clear();
        let segments: Vec<Option<TextSegment>> = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                Some(TextSegment {
                    segment_index: i as u32,
                    text: (*text).to_string(),
                    speaker,
                })
            })
            .collect();
        timeline.set_text_content(&segments, None);
    }

    fn opus() -> Option<Rc<DecoderBuffer>> {
        Some(Rc::new(DecoderBuffer::copy_from(&[0x4F, 0x67, 0x67, 0x53])))
    }

    /// Installs a callback that records the chunk indices it is given.
    fn record_indices(manager: &mut PrefetchManager) -> Rc<RefCell<Vec<u32>>> {
        let out = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&out);
        manager.set_request_synthesis_callback(Box::new(move |index, _text, _speaker| {
            sink.borrow_mut().push(index);
        }));
        out
    }

    #[test]
    fn default_constructor() {
        let timeline = new_timeline();
        let manager = PrefetchManager::new(timeline);
        assert!(!manager.has_cached_segment(0));
        assert!(manager.get_cached_segment(0).is_none());
        assert_eq!(manager.get_timeline_chunk_count(), 0);
        assert_eq!(manager.get_current_sequence_id(), 0);
        assert_eq!(manager.get_inflight_request_count(), 0);
    }

    #[test]
    fn insert_and_retrieve_cached_segment() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(timeline);
        let timings = vec![
            WordTiming {
                start_time: TimeDelta::from_millis(0),
                end_time: TimeDelta::from_millis(200),
                start_character_offset: 0,
                end_character_offset: 5,
            },
            WordTiming {
                start_time: TimeDelta::from_millis(200),
                end_time: TimeDelta::from_millis(500),
                start_character_offset: 6,
                end_character_offset: 11,
            },
        ];
        manager.insert_cached_segment(
            0,
            Some(Rc::new(DecoderBuffer::copy_from(&[0x4F, 0x67, 0x67, 0x53]))),
            timings.clone(),
            SynthesisResultStatus::Success,
        );
        assert!(manager.has_cached_segment(0));
        assert!(!manager.has_cached_segment(1));
        let cached = manager.get_cached_segment(0).expect("cached");
        let buffer = cached.opus_buffer.as_ref().expect("buffer");
        assert_eq!(buffer.size(), 4);
        assert_eq!(buffer.begin().next(), Some(&0x4F));
        assert_eq!(cached.timings, timings);
    }

    #[test]
    fn reset_session_clears_cache() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Hello Chromium."]);
        manager.insert_cached_segment(0, opus(), Vec::new(), SynthesisResultStatus::Success);
        assert!(manager.has_cached_segment(0));
        manager.reset_session();
        assert!(!manager.has_cached_segment(0));
        assert!(manager.get_cached_segment(0).is_none());
    }

    #[test]
    fn clear_cache_purges_audio_without_clearing_timeline() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Hello Chromium."]);
        manager.insert_cached_segment(0, opus(), Vec::new(), SynthesisResultStatus::Success);
        assert_eq!(manager.get_timeline_chunk_count(), 1);
        assert!(manager.has_cached_segment(0));
        manager.clear_cache();
        assert_eq!(manager.get_timeline_chunk_count(), 1);
        assert!(!manager.has_cached_segment(0));
    }

    #[test]
    fn get_cached_segment_with_uncached_index_returns_none() {
        let manager = PrefetchManager::new(new_timeline());
        assert!(!manager.has_cached_segment(999));
        assert!(manager.get_cached_segment(999).is_none());
    }

    #[test]
    fn insert_cached_segment_ignores_null_or_empty_buffer() {
        let mut manager = PrefetchManager::new(new_timeline());
        manager.insert_cached_segment(0, None, Vec::new(), SynthesisResultStatus::Success);
        assert!(!manager.has_cached_segment(0));
        manager.insert_cached_segment(
            0,
            Some(Rc::new(DecoderBuffer::copy_from(&[]))),
            Vec::new(),
            SynthesisResultStatus::Success,
        );
        assert!(!manager.has_cached_segment(0));
    }

    #[test]
    fn insert_cached_segment_ignores_out_of_bounds_index() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Single sentence."]);
        assert_eq!(manager.get_timeline_chunk_count(), 1);
        manager.insert_cached_segment(1, opus(), Vec::new(), SynthesisResultStatus::Success);
        assert!(!manager.has_cached_segment(1));
    }

    #[test]
    fn schedule_prefetch_throttles_to_max_concurrent_requests() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(
            &mut manager,
            &timeline,
            &[
                "Sentence zero.",
                "Sentence one.",
                "Sentence two.",
                "Sentence three.",
                "Sentence four.",
            ],
        );
        let dispatched = record_indices(&mut manager);
        for i in 0..5 {
            manager.schedule_prefetch(i);
        }
        assert_eq!(*dispatched.borrow(), vec![0, 1, 2]);
    }

    #[test]
    fn on_synthesis_response_removes_inflight_and_schedules_next() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(
            &mut manager,
            &timeline,
            &[
                "Sentence zero.",
                "Sentence one.",
                "Sentence two.",
                "Sentence three.",
            ],
        );
        let dispatched = record_indices(&mut manager);
        for i in 0..4 {
            manager.schedule_prefetch(i);
        }
        assert_eq!(*dispatched.borrow(), vec![0, 1, 2]);
        let seq_id = manager.get_current_sequence_id();
        manager.on_synthesis_response(seq_id, 0, opus(), Vec::new());
        assert!(manager.has_cached_segment(0));
        assert_eq!(*dispatched.borrow(), vec![0, 1, 2, 3]);
    }

    #[test]
    fn on_synthesis_response_with_null_buffer_releases_inflight_and_schedules_next() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(
            &mut manager,
            &timeline,
            &[
                "Sentence zero.",
                "Sentence one.",
                "Sentence two.",
                "Sentence three.",
            ],
        );
        let dispatched = record_indices(&mut manager);
        for i in 0..=PrefetchManager::MAX_CONCURRENT_REQUESTS {
            manager.schedule_prefetch(i as u32);
        }
        assert_eq!(
            dispatched.borrow().len(),
            PrefetchManager::MAX_CONCURRENT_REQUESTS
        );
        let seq_id = manager.get_current_sequence_id();
        // Simulate a synthesis error response with a null buffer.
        manager.on_synthesis_response(seq_id, 0, None, Vec::new());
        assert!(!manager.has_cached_segment(0));
        let cached0 = manager.get_cached_segment(0).expect("cached");
        assert_eq!(cached0.status, SynthesisResultStatus::SynthesisError);
        assert!(cached0.opus_buffer.is_none());
        assert_eq!(
            dispatched.borrow().len(),
            PrefetchManager::MAX_CONCURRENT_REQUESTS + 1
        );
        assert_eq!(
            *dispatched.borrow().last().expect("dispatched"),
            PrefetchManager::MAX_CONCURRENT_REQUESTS as u32
        );
    }

    #[test]
    fn records_synthesis_error_status_in_cache() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Chunk zero."]);
        manager.insert_cached_segment(0, None, Vec::new(), SynthesisResultStatus::SynthesisError);
        assert!(!manager.has_cached_segment(0));
        let cached = manager.get_cached_segment(0).expect("cached");
        assert_eq!(cached.status, SynthesisResultStatus::SynthesisError);
        assert!(cached.opus_buffer.is_none());
    }

    #[test]
    fn records_corrupt_data_status_in_cache() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Chunk zero."]);
        let corrupt = Rc::new(DecoderBuffer::copy_from(&[0xff, 0xff]));
        manager.insert_cached_segment(
            0,
            Some(corrupt),
            Vec::new(),
            SynthesisResultStatus::CorruptData,
        );
        assert!(!manager.has_cached_segment(0));
        let cached = manager.get_cached_segment(0).expect("cached");
        assert_eq!(cached.status, SynthesisResultStatus::CorruptData);
    }

    #[test]
    fn stale_or_out_of_order_response_is_discarded() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Hello Chromium."]);
        let old_seq_id = manager.get_current_sequence_id();
        manager.schedule_prefetch(0);
        manager.reset_session();
        assert_eq!(manager.get_current_sequence_id(), old_seq_id + 1);
        manager.on_synthesis_response(old_seq_id, 0, None, Vec::new());
        assert!(!manager.has_cached_segment(0));
    }

    #[test]
    fn schedule_prefetch_ignores_duplicate_pending_request() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(
            &mut manager,
            &timeline,
            &[
                "Sentence zero.",
                "Sentence one.",
                "Sentence two.",
                "Sentence three.",
                "Sentence four.",
            ],
        );
        // Saturate the concurrency slots.
        for i in 0..PrefetchManager::MAX_CONCURRENT_REQUESTS {
            manager.schedule_prefetch(i as u32);
        }
        // Chunk 3 is scheduled several times while the slots are full.
        manager.schedule_prefetch(3);
        manager.schedule_prefetch(3);
        manager.schedule_prefetch(3);
        let count_3 = Rc::new(RefCell::new(0));
        let sink = Rc::clone(&count_3);
        manager.set_request_synthesis_callback(Box::new(move |index, _text, _speaker| {
            if index == 3 {
                *sink.borrow_mut() += 1;
            }
        }));
        let seq_id = manager.get_current_sequence_id();
        for i in 0..PrefetchManager::MAX_CONCURRENT_REQUESTS {
            manager.on_synthesis_response(seq_id, i as u32, None, Vec::new());
        }
        // Chunk 3 is dispatched exactly once.
        assert_eq!(*count_3.borrow(), 1);
    }

    #[test]
    fn schedule_prefetch_with_null_callback_does_not_leak_inflight_slots() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Sentence zero."]);
        // No callback yet: the request stays pending.
        manager.schedule_prefetch(0);
        let dispatched = record_indices(&mut manager);
        assert_eq!(*dispatched.borrow(), vec![0]);
    }

    #[test]
    fn update_prefetch_mode_delegates_to_mode_scheduler() {
        let mut manager = PrefetchManager::new(new_timeline());
        assert_eq!(manager.get_prefetch_mode(), PrefetchMode::Speed);
        assert_eq!(
            manager.update_prefetch_mode(TimeDelta::from_secs(15)),
            PrefetchMode::Quality
        );
        assert_eq!(manager.get_prefetch_mode(), PrefetchMode::Quality);
        manager.reset_session();
        assert_eq!(manager.get_prefetch_mode(), PrefetchMode::Speed);
    }

    #[test]
    fn get_required_prefetch_chunks_returns_uncached_ahead() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Sentence."; 10]);
        assert_eq!(
            manager.get_required_prefetch_chunks(0, TimeDelta::ZERO),
            vec![0, 1, 2, 3, 4]
        );
    }

    #[test]
    fn get_required_prefetch_chunks_skips_cached_chunks() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Sentence."; 10]);
        manager.insert_cached_segment(1, opus(), Vec::new(), SynthesisResultStatus::Success);
        manager.insert_cached_segment(3, opus(), Vec::new(), SynthesisResultStatus::Success);
        // The window [0, 5) holds 0..=4. Chunks 1 and 3 are cached.
        assert_eq!(
            manager.get_required_prefetch_chunks(0, TimeDelta::ZERO),
            vec![0, 2, 4]
        );
    }

    #[test]
    fn get_required_prefetch_chunks_does_not_scan_beyond_max_lookahead() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Sentence."; 10]);
        for i in 0..5 {
            manager.insert_cached_segment(i, opus(), Vec::new(), SynthesisResultStatus::Success);
        }
        // The lookahead window [0, 5) is fully cached, so chunks 5..9 are not scanned.
        assert!(manager
            .get_required_prefetch_chunks(0, TimeDelta::ZERO)
            .is_empty());
    }

    #[test]
    fn get_required_prefetch_chunks_returns_empty_when_window_full() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Sentence."; 10]);
        assert!(manager
            .get_required_prefetch_chunks(0, TimeDelta::from_secs(15))
            .is_empty());
        // A negative buffered duration also gives an empty vector.
        assert!(manager
            .get_required_prefetch_chunks(0, TimeDelta::from_secs(-1))
            .is_empty());
    }

    #[test]
    fn get_required_prefetch_chunks_respects_timeline_bounds() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Sentence."; 10]);
        assert_eq!(
            manager.get_required_prefetch_chunks(8, TimeDelta::ZERO),
            vec![8, 9]
        );
    }

    #[test]
    fn cancel_inflight_requests_clears_queues_and_invalidates_sequence_id() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(
            &mut manager,
            &timeline,
            &[
                "Sentence one.",
                "Sentence two.",
                "Sentence three.",
                "Sentence four.",
                "Sentence five.",
                "Sentence six.",
            ],
        );
        let seq_id = manager.get_current_sequence_id();
        let dispatched = record_indices(&mut manager);
        // Three requests go in flight and two wait in the pending queue.
        for i in 0..5 {
            manager.schedule_prefetch(i);
        }
        assert_eq!(dispatched.borrow().len(), 3);
        assert_eq!(manager.get_inflight_request_count(), 3);
        manager.cancel_inflight_requests();
        assert_eq!(manager.get_inflight_request_count(), 0);
        assert!(manager.get_current_sequence_id() > seq_id);
        // A stale response is ignored.
        manager.on_synthesis_response(seq_id, 0, None, Vec::new());
        assert!(!manager.has_cached_segment(0));
    }

    #[test]
    fn preserves_speaker_per_segment() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        {
            let mut tl = timeline.borrow_mut();
            tl.clear();
            tl.set_text_content(
                &[
                    Some(TextSegment {
                        segment_index: 0,
                        text: "Host speaking.".to_string(),
                        speaker: Speaker::kSpeaker1,
                    }),
                    Some(TextSegment {
                        segment_index: 1,
                        text: "Guest answering.".to_string(),
                        speaker: Speaker::kSpeaker2,
                    }),
                ],
                None,
            );
        }
        let speakers = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&speakers);
        manager.set_request_synthesis_callback(Box::new(move |_index, _text, speaker| {
            sink.borrow_mut().push(speaker);
        }));
        manager.schedule_prefetch(0);
        manager.schedule_prefetch(1);
        assert_eq!(
            *speakers.borrow(),
            vec![Speaker::kSpeaker1, Speaker::kSpeaker2]
        );
    }

    #[test]
    fn reset_session_cancels_inflight_requests() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(&mut manager, &timeline, &["Old sentence."]);
        manager.set_request_synthesis_callback(Box::new(|_index, _text, _speaker| {}));
        manager.schedule_prefetch(0);
        assert_eq!(manager.get_inflight_request_count(), 1);
        manager.reset_session();
        assert_eq!(manager.get_inflight_request_count(), 0);
    }

    #[test]
    fn empty_timeline_disables_prefetch() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        let count = Rc::new(RefCell::new(0));
        let sink = Rc::clone(&count);
        manager.set_request_synthesis_callback(Box::new(move |_index, _text, _speaker| {
            *sink.borrow_mut() += 1;
        }));
        set_timeline_from_strings(&mut manager, &timeline, &["Initial sentence."]);
        assert_eq!(manager.get_timeline_chunk_count(), 1);
        manager.reset_session();
        {
            let mut tl = timeline.borrow_mut();
            tl.clear();
            tl.set_text_content(&[], None);
        }
        assert_eq!(manager.get_timeline_chunk_count(), 0);
        manager.schedule_prefetch(0);
        assert_eq!(manager.get_inflight_request_count(), 0);
        assert_eq!(*count.borrow(), 0);
    }

    #[test]
    fn empty_timeline_requires_no_prefetch_chunks() {
        let timeline = new_timeline();
        let manager = PrefetchManager::new(Rc::clone(&timeline));
        timeline.borrow_mut().set_text_content(&[], None);
        assert_eq!(manager.get_timeline_chunk_count(), 0);
        assert!(manager
            .get_required_prefetch_chunks(0, TimeDelta::ZERO)
            .is_empty());
    }

    #[test]
    fn skips_pending_chunk_cached_before_dequeue() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(
            &mut manager,
            &timeline,
            &["Chunk 0.", "Chunk 1.", "Chunk 2.", "Chunk 3.", "Chunk 4."],
        );
        let dispatched = record_indices(&mut manager);
        // Chunks 0, 1 and 2 go in flight. Chunks 3 and 4 wait.
        for i in 0..5 {
            manager.schedule_prefetch(i);
        }
        assert_eq!(*dispatched.borrow(), vec![0, 1, 2]);
        assert_eq!(manager.get_inflight_request_count(), 3);
        // Chunk 3 is cached while it still waits.
        manager.insert_cached_segment(3, None, Vec::new(), SynthesisResultStatus::Success);
        // Completing chunk 0 frees a slot. Chunk 3 is skipped, and chunk 4 goes.
        manager.on_synthesis_response(manager.get_current_sequence_id(), 0, None, Vec::new());
        assert_eq!(*dispatched.borrow(), vec![0, 1, 2, 4]);
        assert_eq!(manager.get_inflight_request_count(), 3);
    }

    #[test]
    fn skips_out_of_bounds_pending_chunk() {
        let timeline = new_timeline();
        let mut manager = PrefetchManager::new(Rc::clone(&timeline));
        set_timeline_from_strings(
            &mut manager,
            &timeline,
            &["Chunk 0.", "Chunk 1.", "Chunk 2.", "Chunk 3.", "Chunk 4."],
        );
        let dispatched = record_indices(&mut manager);
        for i in 0..5 {
            manager.schedule_prefetch(i);
        }
        assert_eq!(*dispatched.borrow(), vec![0, 1, 2]);
        // Shrink the timeline to four chunks, without resetting the manager. Pending
        // chunk 4 is then out of bounds when it is dequeued.
        set_timeline_text(
            &timeline,
            &["Chunk 0. Chunk 1. Chunk 2. Chunk 3."],
            Speaker::kSpeaker1,
        );
        assert_eq!(manager.get_timeline_chunk_count(), 4);
        let seq = manager.get_current_sequence_id();
        // Completing chunks 0 and 1 dequeues chunk 3, and skips chunk 4.
        manager.on_synthesis_response(seq, 0, None, Vec::new());
        manager.on_synthesis_response(seq, 1, None, Vec::new());
        assert_eq!(*dispatched.borrow(), vec![0, 1, 2, 3]);
        assert_eq!(manager.get_inflight_request_count(), 2);
    }
}
