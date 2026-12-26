// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_event_log_data.{h,cc}`.
//!
//! The log is a list of sections. A new event goes to the last section, and a
//! new section is started when the event would make the last one too big. When
//! there are too many sections, the oldest one is reused. The C++ lock is a
//! `Mutex`, and the `Mutex` guards the same data.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// `WebrtcEventLogData::LogSection`: the bytes of one section.
pub type LogSection = Vec<u8>;

/// `kMaxSections`: the number of sections that are kept.
const K_MAX_SECTIONS: usize = 1000;

/// `kMaxSectionSize`: the size of a section, in bytes, before a new one is started.
const K_MAX_SECTION_SIZE: usize = 102_400;

#[derive(Debug)]
struct Inner {
    sections: VecDeque<LogSection>,
    max_sections: usize,
    max_section_size: usize,
}

impl Inner {
    /// `ClearLocked()`: removes all sections and reserves room for the maximum.
    fn clear_locked(&mut self) {
        self.sections.clear();
        self.sections.reserve(self.max_sections);
    }

    /// `NeedNewSection()`: true if the event of `log_event_size` bytes does not
    /// fit in the last section.
    fn need_new_section(&self, log_event_size: usize) -> bool {
        match self.sections.back() {
            None => true,
            // The event sizes are the sizes of WebRTC packet headers, so the
            // sum does not overflow in practice. Saturating keeps it defined.
            Some(last) => last.len().saturating_add(log_event_size) > self.max_section_size,
        }
    }

    /// `CreateNewSection()`: appends an empty section. When there are already
    /// `max_sections`, the oldest section is emptied and reused instead.
    fn create_new_section(&mut self) {
        if self.sections.len() >= self.max_sections {
            // Recycle the oldest section buffer to avoid a heap allocation.
            if let Some(mut section) = self.sections.pop_front() {
                section.clear();
                self.sections.push_back(section);
            }
        } else {
            self.sections
                .push_back(Vec::with_capacity(self.max_section_size));
        }
    }
}

/// Stores the WebRTC event log of a session, for the sessions to upload.
#[derive(Debug)]
pub struct WebrtcEventLogData {
    inner: Mutex<Inner>,
}

impl Default for WebrtcEventLogData {
    fn default() -> Self {
        Self::new()
    }
}

impl WebrtcEventLogData {
    /// `WebrtcEventLogData::WebrtcEventLogData()`.
    pub fn new() -> Self {
        let mut inner = Inner {
            sections: VecDeque::new(),
            max_sections: K_MAX_SECTIONS,
            max_section_size: K_MAX_SECTION_SIZE,
        };
        // See the caveat for base::circular_deque::reserve(). Reserving here is
        // fine, since sections are only removed once the list is full.
        inner.sections.reserve(inner.max_sections);
        Self {
            inner: Mutex::new(inner),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic in another thread does not stop the log from being used, as
        // the C++ lock does not poison either.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `SetMaxSectionSizeForTest()`: lowers the size of a section. The C++ CHECK
    /// is an `assert!`.
    ///
    /// # Panics
    ///
    /// If `max_section_size` is not positive.
    pub fn set_max_section_size_for_test(&self, max_section_size: i32) {
        assert!(max_section_size > 0, "max_section_size must be positive");
        self.lock().max_section_size = usize::try_from(max_section_size).unwrap_or(0);
    }

    /// `SetMaxSectionsForTest()`: lowers the number of sections.
    ///
    /// # Panics
    ///
    /// If `max_sections` is not positive.
    pub fn set_max_sections_for_test(&self, max_sections: i32) {
        assert!(max_sections > 0, "max_sections must be positive");
        let mut inner = self.lock();
        inner.max_sections = usize::try_from(max_sections).unwrap_or(0);
        let reserve = inner.max_sections;
        inner.sections.reserve(reserve);
    }

    /// `TakeLogData()`: hands the sections to the caller and clears the log.
    /// Event logging can go on while the caller uses the data.
    pub fn take_log_data(&self) -> VecDeque<LogSection> {
        let mut inner = self.lock();
        let result = std::mem::take(&mut inner.sections);
        // The sections are empty now. Clear again so that the capacity is reserved.
        inner.clear_locked();
        result
    }

    /// `Write()`: adds a log event. This may discard the oldest section. The C++
    /// warning for an oversized event is not ported.
    pub fn write(&self, log_event: &[u8]) {
        let mut inner = self.lock();
        if inner.need_new_section(log_event.len()) {
            inner.create_new_section();
        }
        // The last section always exists here: an empty list needs a new section.
        if let Some(section) = inner.sections.back_mut() {
            section.extend_from_slice(log_event);
        }
    }

    /// `Clear()`: removes all event data, so that the log can be reused.
    pub fn clear(&self) {
        self.lock().clear_locked();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_text(section: &LogSection) -> String {
        String::from_utf8_lossy(section).into_owned()
    }

    #[test]
    fn write_single_entry_is_stored() {
        let event_log = WebrtcEventLogData::new();
        event_log.write(b"abc");
        let data = event_log.take_log_data();

        assert_eq!(data.len(), 1);
        assert_eq!(to_text(&data[0]), "abc");
    }

    #[test]
    fn write_beyond_section_overflows_to_new_section() {
        let event_log = WebrtcEventLogData::new();
        event_log.set_max_section_size_for_test(5);
        event_log.write(b"aa");
        event_log.write(b"bb");
        event_log.write(b"cc");
        event_log.write(b"dd");
        event_log.write(b"ee");
        let data = event_log.take_log_data();

        assert_eq!(data.len(), 3);
        assert_eq!(to_text(&data[0]), "aabb");
        assert_eq!(to_text(&data[1]), "ccdd");
        assert_eq!(to_text(&data[2]), "ee");
    }

    #[test]
    fn write_too_much_data_oldest_section_deleted() {
        let event_log = WebrtcEventLogData::new();
        event_log.set_max_section_size_for_test(5);
        event_log.set_max_sections_for_test(2);
        event_log.write(b"aa");
        event_log.write(b"bb");
        event_log.write(b"cc");
        event_log.write(b"dd");
        event_log.write(b"ee");
        let data = event_log.take_log_data();

        assert_eq!(data.len(), 2);
        assert_eq!(to_text(&data[0]), "ccdd");
        assert_eq!(to_text(&data[1]), "ee");
    }

    #[test]
    fn store_then_clear_is_empty() {
        let event_log = WebrtcEventLogData::new();
        event_log.write(b"aaa");
        event_log.clear();
        let data = event_log.take_log_data();

        assert!(data.is_empty());
    }

    #[test]
    fn multi_threaded_access() {
        let event_log = WebrtcEventLogData::new();
        event_log.set_max_section_size_for_test(100);

        const NUM_TASKS: usize = 10;
        std::thread::scope(|scope| {
            for _ in 0..NUM_TASKS {
                scope.spawn(|| {
                    for j in 0..100 {
                        event_log.write(b"test");
                        if j % 10 == 0 {
                            let _ = event_log.take_log_data();
                        }
                    }
                });
            }
        });
    }
}
