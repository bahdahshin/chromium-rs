// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/events/protocol_event_buffer.h` and `.cc`.

use std::collections::VecDeque;

use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;
use components_sync_s1::base::command_line_switches::SYNC_PROTOCOL_LOG_BUFFER_SIZE;
use components_sync_s1::engine::events::protocol_event::ProtocolEvent;

/// `ProtocolEventBuffer`: stores up to a maximum number of events, and then
/// drops the oldest one each time a new event is recorded.
pub struct ProtocolEventBuffer {
    buffer_size: usize,
    buffer: VecDeque<Box<dyn ProtocolEvent>>,
}

impl ProtocolEventBuffer {
    /// `kDefaultBufferSize`: the buffer size when the switch is missing or is
    /// not a number.
    pub const DEFAULT_BUFFER_SIZE: usize = 6;

    /// `ProtocolEventBuffer()`. The buffer size is the value of the
    /// `sync-protocol-log-buffer-size` switch in `command_line`, when it is a
    /// valid number. Otherwise it is [`Self::DEFAULT_BUFFER_SIZE`].
    ///
    /// `CommandLine::ForCurrentProcess()` does not exist here, so the caller
    /// passes the command line that C++ would read.
    pub fn new(command_line: &CommandLine) -> Self {
        Self::with_buffer_size(Self::get_buffer_size(command_line))
    }

    /// A buffer that keeps up to `buffer_size` events.
    pub fn with_buffer_size(buffer_size: usize) -> Self {
        Self {
            buffer_size,
            buffer: VecDeque::new(),
        }
    }

    /// `GetBufferSize()`: the switch value, or the default when the switch is
    /// missing or is not a number.
    fn get_buffer_size(command_line: &CommandLine) -> usize {
        let buffer_size = command_line.switch_value(SYNC_PROTOCOL_LOG_BUFFER_SIZE);
        string_to_int::<usize>(buffer_size).unwrap_or(Self::DEFAULT_BUFFER_SIZE)
    }

    /// `RecordProtocolEvent`: records a copy of `event`. This may drop the
    /// oldest event first.
    pub fn record_protocol_event(&mut self, event: &dyn ProtocolEvent) {
        if self.buffer.len() >= self.buffer_size {
            self.buffer.pop_front();
        }
        self.buffer.push_back(event.clone_event());
    }

    /// `GetBufferedProtocolEvents`: copies of the buffered events, oldest first.
    /// The buffer is not cleared.
    pub fn get_buffered_protocol_events(&self) -> Vec<Box<dyn ProtocolEvent>> {
        self.buffer
            .iter()
            .map(|event| event.clone_event())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{Time, TimeDelta};

    use super::*;

    /// A test event with a timestamp only. The C++ test uses
    /// `PollGetUpdatesRequestEvent` (`components/sync/engine/events/
    /// poll_get_updates_request_event.cc`), whose implementation is in no slice.
    #[derive(Clone)]
    struct TestEvent {
        timestamp: Time,
    }

    impl ProtocolEvent for TestEvent {
        fn clone_event(&self) -> Box<dyn ProtocolEvent> {
            Box::new(self.clone())
        }

        fn timestamp(&self) -> Time {
            self.timestamp
        }

        fn event_type(&self) -> String {
            "PollGetUpdates".to_owned()
        }

        fn details(&self) -> String {
            String::new()
        }

        fn proto_message(&self, _include_specifics: bool) -> chromium_base::value::Dict {
            chromium_base::value::Dict::new()
        }
    }

    /// `MakeTestEvent`: the time is `FromDeltaSinceWindowsEpoch(Microseconds(id))`.
    fn make_test_event(id: i64) -> Box<dyn ProtocolEvent> {
        Box::new(TestEvent {
            timestamp: Time::from_origin(TimeDelta::from_micros(id)),
        })
    }

    /// `HasId`: whether the timestamp of `event` is the time of `id`.
    fn has_id(event: &dyn ProtocolEvent, id: i64) -> bool {
        event.timestamp_for_testing() == Time::from_origin(TimeDelta::from_micros(id))
    }

    #[test]
    fn add_then_return_events() {
        let mut buffer =
            ProtocolEventBuffer::with_buffer_size(ProtocolEventBuffer::DEFAULT_BUFFER_SIZE);
        buffer.record_protocol_event(make_test_event(1).as_ref());
        buffer.record_protocol_event(make_test_event(2).as_ref());

        let buffered_events = buffer.get_buffered_protocol_events();
        assert_eq!(buffered_events.len(), 2);
        assert!(has_id(buffered_events[0].as_ref(), 1));
        assert!(has_id(buffered_events[1].as_ref(), 2));
    }

    #[test]
    fn add_then_overflow_then_return_events() {
        let mut buffer =
            ProtocolEventBuffer::with_buffer_size(ProtocolEventBuffer::DEFAULT_BUFFER_SIZE);
        for i in 0..(ProtocolEventBuffer::DEFAULT_BUFFER_SIZE as i64 + 1) {
            buffer.record_protocol_event(make_test_event(i).as_ref());
        }

        let buffered_events = buffer.get_buffered_protocol_events();
        assert_eq!(
            buffered_events.len(),
            ProtocolEventBuffer::DEFAULT_BUFFER_SIZE
        );
        for i in 1..(ProtocolEventBuffer::DEFAULT_BUFFER_SIZE as i64 + 1) {
            assert!(has_id(buffered_events[(i - 1) as usize].as_ref(), i));
        }
    }

    #[test]
    fn buffer_size_comes_from_the_switch() {
        let line = CommandLine::from_argv(["chrome", "--sync-protocol-log-buffer-size=2"]);
        assert_eq!(ProtocolEventBuffer::new(&line).buffer_size, 2);
    }

    #[test]
    fn buffer_size_defaults_when_switch_is_not_a_number() {
        let missing = CommandLine::from_argv(["chrome"]);
        assert_eq!(
            ProtocolEventBuffer::new(&missing).buffer_size,
            ProtocolEventBuffer::DEFAULT_BUFFER_SIZE
        );
        let bad = CommandLine::from_argv(["chrome", "--sync-protocol-log-buffer-size=many"]);
        assert_eq!(
            ProtocolEventBuffer::new(&bad).buffer_size,
            ProtocolEventBuffer::DEFAULT_BUFFER_SIZE
        );
    }
}
