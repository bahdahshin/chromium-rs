// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/no_state_prefetch/browser/no_state_prefetch_history.h` and
//! `.cc`: the list of recent NoState prefetches, newest first, with a capacity.

use std::collections::VecDeque;

use chromium_base::time::Time;
use chromium_base::value::{List, Value};
use components_language_detection_s1::no_state_prefetch_final_status::{
    name_from_final_status, FinalStatus,
};
use components_viz_s3::no_state_prefetch_origin::{name_from_origin_value, ORIGIN_MAX};
use url_s2::gurl::GURL;

/// `prerender::NoStatePrefetchHistory`.
#[derive(Debug)]
pub struct NoStatePrefetchHistory {
    entries: VecDeque<Entry>,
    max_items: usize,
}

/// `NoStatePrefetchHistory::Entry`: one prefetched page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `url`: the URL of the `<link rel="prerender">` tag, not a URL it was
    /// redirected to.
    pub url: GURL,
    /// `final_status`: whether the prefetched page was used, or why it was
    /// cancelled.
    pub final_status: FinalStatus,
    /// `origin`: the value of the `prerender::Origin` that started the
    /// prefetch. A raw value, since the default is `ORIGIN_MAX`, which is not
    /// one of the live origins.
    pub origin: i32,
    /// `end_time`: when the NoStatePrefetchContents was destroyed.
    pub end_time: Time,
}

impl Default for Entry {
    /// `Entry() : final_status(FINAL_STATUS_UNKNOWN), origin(ORIGIN_MAX)`.
    fn default() -> Entry {
        Entry {
            url: GURL::default(),
            final_status: FinalStatus::Unknown,
            origin: ORIGIN_MAX,
            end_time: Time::default(),
        }
    }
}

impl Entry {
    /// `Entry(const GURL& url, FinalStatus, Origin, base::Time)`.
    pub fn new(url: GURL, final_status: FinalStatus, origin: i32, end_time: Time) -> Entry {
        Entry {
            url,
            final_status,
            origin,
            end_time,
        }
    }
}

impl NoStatePrefetchHistory {
    /// `NoStatePrefetchHistory(size_t max_items)`: a history with room for
    /// `max_items` entries.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `max_items` is zero, as the C++ DCHECK does.
    pub fn new(max_items: usize) -> NoStatePrefetchHistory {
        debug_assert!(max_items > 0);
        NoStatePrefetchHistory {
            entries: VecDeque::new(),
            max_items,
        }
    }

    /// `AddEntry(const Entry& entry)`: adds `entry`. If the history is full,
    /// the oldest entry is dropped.
    pub fn add_entry(&mut self, entry: Entry) {
        while self.entries.len() >= self.max_items {
            if self.entries.pop_front().is_none() {
                break;
            }
        }
        self.entries.push_back(entry);
    }

    /// `Clear()`: deletes all entries.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// `CopyEntriesAsValue()`: the entries as a list of dictionaries, newest
    /// first. Each dictionary has `url`, `final_status`, `origin` and
    /// `end_time`, where `end_time` is a string of milliseconds since the
    /// Unix epoch, so that it does not overflow a value integer.
    pub fn copy_entries_as_value(&self) -> List {
        let mut return_list = Vec::with_capacity(self.entries.len());
        for entry in self.entries.iter().rev() {
            let mut entry_dict = chromium_base::value::Dict::new();
            // A canonical spec is ASCII, so this text is exact.
            entry_dict.insert(
                "url".to_string(),
                Value::String(String::from_utf8_lossy(entry.url.spec()).into_owned()),
            );
            entry_dict.insert(
                "final_status".to_string(),
                Value::String(name_from_final_status(entry.final_status).to_string()),
            );
            entry_dict.insert(
                "origin".to_string(),
                Value::String(
                    name_from_origin_value(entry.origin)
                        .unwrap_or("None")
                        .to_string(),
                ),
            );
            let end_time_ms = (entry.end_time - Time::UNIX_EPOCH).in_millis();
            entry_dict.insert(
                "end_time".to_string(),
                Value::String(end_time_ms.to_string()),
            );
            return_list.push(Value::Dict(entry_dict));
        }
        return_list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use components_viz_s3::no_state_prefetch_origin::Origin;

    fn list_entry_matches(
        list: &List,
        index: usize,
        expected_url: &str,
        expected_final_status: FinalStatus,
        expected_origin: Origin,
        expected_end_time: &str,
    ) -> bool {
        let Some(Value::Dict(dict)) = list.get(index) else {
            return false;
        };
        if dict.len() != 4 {
            return false;
        }
        let find = |key: &str| match dict.get(key) {
            Some(Value::String(text)) => Some(text.as_str()),
            _ => None,
        };
        find("url") == Some(expected_url)
            && find("final_status") == Some(name_from_final_status(expected_final_status))
            && find("origin")
                == Some(
                    components_viz_s3::no_state_prefetch_origin::name_from_origin(expected_origin),
                )
            && find("end_time") == Some(expected_end_time)
    }

    #[test]
    fn get_as_value() {
        // Room for only two values.
        let mut history = NoStatePrefetchHistory::new(2);
        assert!(history.copy_entries_as_value().is_empty());

        // Every event is given a time 1 millisecond after the previous one.
        let epoch_start = Time::UNIX_EPOCH;

        let first_url = "http://www.alpha.com/";
        let first_final_status = FinalStatus::Used;
        let first_origin = Origin::LinkRelPrerenderCrossDomain;
        history.add_entry(Entry::new(
            url_parse_s1::gurl(first_url),
            first_final_status,
            first_origin as i32,
            epoch_start,
        ));
        let value = history.copy_entries_as_value();
        assert_eq!(value.len(), 1);
        assert!(list_entry_matches(
            &value,
            0,
            first_url,
            first_final_status,
            first_origin,
            "0"
        ));

        let second_url = "http://www.beta.com/";
        let second_final_status = FinalStatus::Duplicate;
        let second_origin = Origin::LinkRelPrerenderSameDomain;
        history.add_entry(Entry::new(
            url_parse_s1::gurl(second_url),
            second_final_status,
            second_origin as i32,
            epoch_start + TimeDelta::from_millis(1),
        ));
        let value = history.copy_entries_as_value();
        assert_eq!(value.len(), 2);
        assert!(list_entry_matches(
            &value,
            0,
            second_url,
            second_final_status,
            second_origin,
            "1"
        ));
        assert!(list_entry_matches(
            &value,
            1,
            first_url,
            first_final_status,
            first_origin,
            "0"
        ));

        // A third entry drops the first one.
        let third_url = "http://www.gamma.com/";
        let third_final_status = FinalStatus::AuthNeeded;
        let third_origin = Origin::LinkRelPrerenderCrossDomain;
        history.add_entry(Entry::new(
            url_parse_s1::gurl(third_url),
            third_final_status,
            third_origin as i32,
            epoch_start + TimeDelta::from_millis(2),
        ));
        let value = history.copy_entries_as_value();
        assert_eq!(value.len(), 2);
        assert!(list_entry_matches(
            &value,
            0,
            third_url,
            third_final_status,
            third_origin,
            "2"
        ));
        assert!(list_entry_matches(
            &value,
            1,
            second_url,
            second_final_status,
            second_origin,
            "1"
        ));

        history.clear();
        assert!(history.copy_entries_as_value().is_empty());
    }

    #[test]
    fn default_entry_has_unknown_status_and_max_origin() {
        let entry = Entry::default();
        assert_eq!(entry.final_status, FinalStatus::Unknown);
        assert_eq!(entry.origin, ORIGIN_MAX);
        let mut history = NoStatePrefetchHistory::new(1);
        history.add_entry(entry);
        let value = history.copy_entries_as_value();
        let Some(Value::Dict(dict)) = value.first() else {
            panic!("one entry is expected");
        };
        assert_eq!(dict.get("origin"), Some(&Value::String("Max".to_string())));
    }
}
