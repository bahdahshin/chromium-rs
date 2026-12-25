// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::NetLogEntry` from `net/log/net_log_entry.h` and `.cc`.

use crate::net_log::NetLog;
use crate::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use crate::net_log_source::NetLogSource;
use chromium_base::time::TimeTicks;
use chromium_base::value::{Dict, Value};

/// One event of the NetLog, as observers receive it.
#[derive(Debug, PartialEq)]
pub struct NetLogEntry {
    pub r#type: NetLogEventType,
    pub source: NetLogSource,
    pub phase: NetLogEventPhase,
    pub time: TimeTicks,
    pub params: Dict,
}

impl NetLogEntry {
    /// `NetLogEntry(type, source, phase, time, params)`.
    pub fn new(
        r#type: NetLogEventType,
        source: NetLogSource,
        phase: NetLogEventPhase,
        time: TimeTicks,
        params: Dict,
    ) -> Self {
        Self {
            r#type,
            source,
            phase,
            time,
            params,
        }
    }

    /// `ToDict`: the entry as the log file writes it.
    pub fn to_dict(&self) -> Dict {
        let mut entry_dict = Dict::new();

        entry_dict.insert(
            "time".to_owned(),
            Value::String(NetLog::tick_count_to_string(self.time)),
        );

        let mut source_dict = Dict::new();
        source_dict.insert("id".to_owned(), Value::Int(self.source.id as i32));
        source_dict.insert("type".to_owned(), Value::Int(self.source.r#type as i32));
        source_dict.insert(
            "start_time".to_owned(),
            Value::String(NetLog::tick_count_to_string(self.source.start_time)),
        );
        entry_dict.insert("source".to_owned(), Value::Dict(source_dict));

        entry_dict.insert("type".to_owned(), Value::Int(self.r#type as i32));
        entry_dict.insert("phase".to_owned(), Value::Int(self.phase as i32));

        if !self.params.is_empty() {
            entry_dict.insert("params".to_owned(), Value::Dict(self.params.clone()));
        }

        entry_dict
    }

    /// `HasParams`: whether the entry has any parameter.
    pub fn has_params(&self) -> bool {
        !self.params.is_empty()
    }
}

/// `NetLogEntry::Clone()`. The C++ class is not copy constructible, and this
/// copies the parameters.
impl Clone for NetLogEntry {
    fn clone(&self) -> Self {
        Self::new(
            self.r#type,
            self.source,
            self.phase,
            self.time,
            self.params.clone(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_log_source_type::NetLogSourceType;

    #[test]
    fn entry_without_params_has_no_params_key() {
        // Same as NetLogTest.NetLogEntryToValueEmptyParams.
        let entry1 = NetLogEntry::new(
            NetLogEventType::RequestAlive,
            NetLogSource::default(),
            NetLogEventPhase::Begin,
            TimeTicks::default(),
            Dict::new(),
        );

        assert!(entry1.params.is_empty());
        assert!(!entry1.to_dict().contains_key("params"));
        assert!(!entry1.has_params());
    }

    #[test]
    fn to_dict_has_the_fields_of_the_entry() {
        let source = NetLogSource::new(NetLogSourceType::Socket, 9);
        let mut params = Dict::new();
        params.insert("k".to_owned(), Value::Bool(true));
        let entry = NetLogEntry::new(
            NetLogEventType::Failed,
            source,
            NetLogEventPhase::End,
            TimeTicks::default(),
            params.clone(),
        );
        let dict = entry.to_dict();
        assert_eq!(
            dict.get("type"),
            Some(&Value::Int(NetLogEventType::Failed as i32))
        );
        assert_eq!(dict.get("phase"), Some(&Value::Int(2)));
        assert_eq!(dict.get("params"), Some(&Value::Dict(params)));
        let Some(Value::Dict(source_dict)) = dict.get("source") else {
            panic!("no source");
        };
        assert_eq!(source_dict.get("id"), Some(&Value::Int(9)));
        assert_eq!(
            source_dict.get("type"),
            Some(&Value::Int(NetLogSourceType::Socket as i32))
        );
        assert!(entry.has_params());
    }

    #[test]
    fn clone_copies_every_field() {
        let entry = NetLogEntry::new(
            NetLogEventType::Cancelled,
            NetLogSource::default(),
            NetLogEventPhase::None,
            TimeTicks::default(),
            Dict::new(),
        );
        assert_eq!(entry.clone(), entry);
    }
}
