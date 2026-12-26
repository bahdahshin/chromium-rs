// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/history/core/browser/journeys/history_backend_for_journeys_sync.h`.
//!
//! `HistoryBackendObserver` is not ported. The observer type is a parameter.

use super::journey::Journey;
use super::journey_row::JourneyRow;

/// `journeys::HistoryBackendForJourneysSync`: the journey storage that sync
/// uses. `Observer` is `history::HistoryBackendObserver`.
pub trait HistoryBackendForJourneysSync<Observer: ?Sized> {
    /// Adds an observer.
    fn add_observer(&mut self, observer: &mut Observer);

    /// Removes an observer.
    fn remove_observer(&mut self, observer: &mut Observer);

    /// Persists or updates the given journeys. Returns false on a database
    /// failure.
    fn add_or_update_journey_rows(&mut self, journeys: &[JourneyRow]) -> bool;

    /// Deletes the journeys with the given IDs. Returns false on a database
    /// failure.
    fn delete_journeys(&mut self, journey_ids: &[String]) -> bool;

    /// Retrieves all persisted journey rows.
    fn get_all_journey_rows(&mut self) -> Vec<JourneyRow>;

    /// Retrieves all stored journeys with history entries resolved to URLs and
    /// titles. Excludes journeys with unresolved visits.
    fn get_all_journeys_with_visits(&mut self) -> Vec<Journey>;

    /// Deletes all journeys. Called when sync stops and local sync data is
    /// cleared. Returns false on a database failure.
    fn delete_all_journeys(&mut self) -> bool;
}
