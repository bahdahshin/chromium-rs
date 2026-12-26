// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/events/protocol_event.h` and `.cc`.

use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};

use crate::base::time::in_milliseconds_f_since_unix_epoch;

/// A request that was sent, or a response that was received, by the sync
/// engine. Each implementation supplies the parts, and [`Self::to_value`]
/// assembles them.
pub trait ProtocolEvent: Send {
    /// `Clone`: a copy of the event, which can move to another thread.
    fn clone_event(&self) -> Box<dyn ProtocolEvent>;

    /// The time when the request was sent or received.
    fn timestamp(&self) -> Time;

    /// A short string that names the type of the request.
    fn event_type(&self) -> String;

    /// Details of the request. They may be long, and may hold many lines.
    fn details(&self) -> String;

    /// The protocol buffer of the event, as a dictionary. The specifics are
    /// included only when `include_specifics` is true.
    fn proto_message(&self, include_specifics: bool) -> Dict;

    /// `ToValue`: the time, type, details and protocol message in one dictionary.
    fn to_value(&self, include_specifics: bool) -> Dict {
        let mut dict = Dict::new();
        dict.insert(
            "time".to_owned(),
            Value::Double(in_milliseconds_f_since_unix_epoch(self.timestamp())),
        );
        dict.insert("type".to_owned(), Value::String(self.event_type()));
        dict.insert("details".to_owned(), Value::String(self.details()));
        dict.insert(
            "proto".to_owned(),
            Value::Dict(self.proto_message(include_specifics)),
        );
        dict
    }

    /// `GetTimestampForTesting`: the same time as [`Self::timestamp`].
    fn timestamp_for_testing(&self) -> Time {
        self.timestamp()
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    #[derive(Clone)]
    struct Fake;

    impl ProtocolEvent for Fake {
        fn clone_event(&self) -> Box<dyn ProtocolEvent> {
            Box::new(self.clone())
        }
        fn timestamp(&self) -> Time {
            Time::UNIX_EPOCH + TimeDelta::from_millis(1500)
        }
        fn event_type(&self) -> String {
            "GET_UPDATES".to_owned()
        }
        fn details(&self) -> String {
            "details".to_owned()
        }
        fn proto_message(&self, include_specifics: bool) -> Dict {
            let mut dict = Dict::new();
            dict.insert("specifics".to_owned(), Value::Bool(include_specifics));
            dict
        }
    }

    #[test]
    fn to_value_has_the_four_keys() {
        let value = Fake.to_value(true);
        assert_eq!(Some(&Value::Double(1500.0)), value.get("time"));
        assert_eq!(
            Some(&Value::String("GET_UPDATES".to_owned())),
            value.get("type")
        );
        assert_eq!(
            Some(&Value::String("details".to_owned())),
            value.get("details")
        );
        let Some(Value::Dict(proto)) = value.get("proto") else {
            panic!("proto is not a dictionary");
        };
        assert_eq!(Some(&Value::Bool(true)), proto.get("specifics"));
    }

    #[test]
    fn clone_keeps_the_timestamp() {
        let copy = Fake.clone_event();
        assert_eq!(Fake.timestamp_for_testing(), copy.timestamp_for_testing());
    }
}
