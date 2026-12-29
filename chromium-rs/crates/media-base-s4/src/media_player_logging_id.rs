// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_player_logging_id.h` and `.cc`.

use std::sync::atomic::{AtomicU64, Ordering};

/// `MediaPlayerLoggingID`: an ID that identifies a media player in logs. The C++
/// type is `base::IdTypeU64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediaPlayerLoggingId(u64);

impl MediaPlayerLoggingId {
    /// Makes the ID with the number `value`.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The number of the ID.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// A count of all media logs created in the process. Used to generate unique
/// IDs. Like the C++ `AtomicSequenceNumber`, it counts from 0 and is shared by
/// all threads.
static NEXT_PLAYER_ID: AtomicU64 = AtomicU64::new(0);

/// `GetNextMediaPlayerLoggingID`: returns a new ID, different from every ID
/// returned before in this process.
pub fn get_next_media_player_logging_id() -> MediaPlayerLoggingId {
    MediaPlayerLoggingId::new(NEXT_PLAYER_ID.fetch_add(1, Ordering::Relaxed))
}
