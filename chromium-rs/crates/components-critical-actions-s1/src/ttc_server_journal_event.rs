// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ttc/app/public/server_journal_event.h` and `.cc`.

use chromium_base::time::Time;

/// `ttc::ServerJournalEvent::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServerJournalEventType {
    #[default]
    Unspecified,
    Instant,
    AsyncBegin,
    AsyncEnd,
    ClockSync,
}

/// `ttc::ServerJournalEvent::Track`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ServerJournalEventTrack {
    #[default]
    Unspecified,
    Main,
    Turn,
}

/// `ttc::ServerJournalEvent::Details`: one key and value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerJournalEventDetail {
    pub key: String,
    pub value: String,
}

/// `ttc::ServerJournalEvent`: an event recorded in the session journal by the
/// server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerJournalEvent {
    pub timestamp: Time,
    pub event_type: ServerJournalEventType,
    pub name: String,
    pub details: Vec<ServerJournalEventDetail>,
    pub async_event_id: i32,
    pub sync_timestamp: Time,
    pub track: ServerJournalEventTrack,
}
