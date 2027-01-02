// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/services/resource_broker/observation_table.h` and `.cc`.

use crate::observation_record::ObservationRecord;
use std::collections::VecDeque;

/// `content::ObservationTable`: the newest records, up to a fixed size.
#[derive(Debug)]
pub struct ObservationTable {
    max_entries: usize,
    records: VecDeque<ObservationRecord>,
    eviction_count: u64,
}

impl ObservationTable {
    /// Creates an empty table.
    ///
    /// # Panics
    ///
    /// Panics if `max_entries` is 0 (`CHECK_GT(max_entries_, 0u)`).
    pub fn new(max_entries: usize) -> Self {
        assert!(max_entries > 0, "max_entries must be greater than 0");
        Self {
            max_entries,
            records: VecDeque::new(),
            eviction_count: 0,
        }
    }

    /// Inserts `record` at the front, evicting the oldest entry if at
    /// capacity.
    pub fn add_record(&mut self, record: ObservationRecord) {
        if self.records.len() == self.max_entries {
            self.records.pop_back();
            self.eviction_count += 1;
        }
        self.records.push_front(record);
    }

    pub fn size(&self) -> usize {
        self.records.len()
    }

    pub fn eviction_count(&self) -> u64 {
        self.eviction_count
    }

    pub fn records(&self) -> &VecDeque<ObservationRecord> {
        &self.records
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_newest_and_counts_evictions() {
        let mut table = ObservationTable::new(3);
        for size in 1..=5u64 {
            let record = ObservationRecord {
                body_size: size,
                ..Default::default()
            };
            table.add_record(record);
        }
        assert_eq!(table.size(), 3);
        assert_eq!(table.eviction_count(), 2);
        assert_eq!(table.records()[0].body_size, 5);
        assert_eq!(table.records()[1].body_size, 4);
        assert_eq!(table.records()[2].body_size, 3);
    }

    #[test]
    #[should_panic]
    fn zero_max_entries_check_fails() {
        let _ = ObservationTable::new(0);
    }
}
