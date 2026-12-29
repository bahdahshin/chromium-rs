// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::NetLogSource` from `net/log/net_log_source.h` and `.cc`.

use crate::clock::ticks_now;
use crate::net_log_source_type::NetLogSourceType;
use chromium_base::time::TimeTicks;
use chromium_base::value::{Dict, Value};

/// `net::NetLogSource`: the source of an entry, which groups the entries of one
/// object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetLogSource {
    pub r#type: NetLogSourceType,
    pub id: u32,
    pub start_time: TimeTicks,
}

impl NetLogSource {
    /// `NetLogSource::kInvalidId`.
    pub const INVALID_ID: u32 = 0;

    /// `NetLogSource(type, id)`, which starts now.
    pub fn new(r#type: NetLogSourceType, id: u32) -> Self {
        Self::with_start_time(r#type, id, ticks_now())
    }

    /// `NetLogSource(type, id, start_time)`.
    pub const fn with_start_time(r#type: NetLogSourceType, id: u32, start_time: TimeTicks) -> Self {
        Self {
            r#type,
            id,
            start_time,
        }
    }

    /// `IsValid`: whether the source has an id.
    pub const fn is_valid(&self) -> bool {
        self.id != Self::INVALID_ID
    }

    /// `AddToEventParameters`: adds the source to `event_params`, under the
    /// name `source_dependency`.
    pub fn add_to_event_parameters(&self, event_params: &mut Dict) {
        let mut dict = Dict::new();
        dict.insert("type".to_owned(), Value::Int(self.r#type as i32));
        dict.insert("id".to_owned(), Value::Int(self.id as i32));
        event_params.insert("source_dependency".to_owned(), Value::Dict(dict));
    }

    /// `ToEventParameters`: a dictionary with the single entry
    /// `source_dependency`, or an empty one for an invalid source.
    pub fn to_event_parameters(&self) -> Dict {
        let mut event_params = Dict::new();
        if self.is_valid() {
            self.add_to_event_parameters(&mut event_params);
        }
        event_params
    }
}

/// The default source has type `NONE`, the invalid id and the time it was made.
impl Default for NetLogSource {
    fn default() -> Self {
        Self::new(NetLogSourceType::None, Self::INVALID_ID)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_source_is_invalid_and_has_no_parameters() {
        let source = NetLogSource::default();
        assert_eq!(source.r#type, NetLogSourceType::None);
        assert!(!source.is_valid());
        assert!(!source.start_time.is_null());
        assert!(source.to_event_parameters().is_empty());
    }

    #[test]
    fn valid_source_is_added_under_source_dependency() {
        let source = NetLogSource::new(NetLogSourceType::Socket, 7);
        assert!(source.is_valid());
        let params = source.to_event_parameters();
        let Some(Value::Dict(dependency)) = params.get("source_dependency") else {
            panic!("no source_dependency");
        };
        assert_eq!(
            dependency.get("type"),
            Some(&Value::Int(NetLogSourceType::Socket as i32))
        );
        assert_eq!(dependency.get("id"), Some(&Value::Int(7)));
        assert_eq!(dependency.len(), 2);
    }

    #[test]
    fn with_start_time_keeps_the_time() {
        let start = TimeTicks::from_origin(chromium_base::time::TimeDelta::from_secs(5));
        let source = NetLogSource::with_start_time(NetLogSourceType::None, 1, start);
        assert_eq!(source.start_time, start);
    }
}
