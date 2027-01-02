// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/renderer_host/visible_time_request_trigger.h` and
//! `.cc`.

use third_party_blink_s4::content_to_visible_time_request::{
    RecordContentToVisibleTimeRequest, VisibleTimeEvent,
};

/// `VisibleTimeRequestTrigger`: collects the visible events of a WebContents
/// into one request until the request is taken.
#[derive(Debug, Default)]
pub struct VisibleTimeRequestTrigger {
    /// The last visible event start request. It is set by `update_request` and
    /// taken by `take_request`.
    last_request: Option<RecordContentToVisibleTimeRequest>,
}

impl VisibleTimeRequestTrigger {
    /// Creates a trigger with no request.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `new_event` to the current request. `new_event.event_start_time`
    /// marks the start of the event, to calculate its duration later.
    pub fn update_request(&mut self, new_event: VisibleTimeEvent) {
        let request = self.last_request.get_or_insert_with(Default::default);
        request.events.push(new_event);
    }

    /// Returns the request that `update_request` built, or `None` if there was
    /// no call since the last take. Resets the request.
    pub fn take_request(&mut self) -> Option<RecordContentToVisibleTimeRequest> {
        self.last_request.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TimeDelta, TimeTicks};
    use third_party_blink_s4::content_to_visible_time_request::{
        BfCacheRestoreReason, TabSwitchReason, VisibleTimeEventReason,
    };

    /// Converts a delta into a `TimeTicks` for `event_start_time`, as
    /// `base::TimeTicks() + delta` does.
    fn start_time_from_delta(delta: TimeDelta) -> TimeTicks {
        TimeTicks::from_origin(delta)
    }

    #[test]
    fn update_and_take_request() {
        let mut trigger = VisibleTimeRequestTrigger::new();
        assert_eq!(trigger.take_request(), None);

        // Calling Update then Take should clear the stored request.
        {
            let event = VisibleTimeEvent {
                event_start_time: start_time_from_delta(TimeDelta::from_secs(1)),
                reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason {
                    destination_is_loaded: false,
                    ..TabSwitchReason::default()
                }),
            };
            let expected = RecordContentToVisibleTimeRequest {
                events: vec![event],
                ..RecordContentToVisibleTimeRequest::default()
            };
            trigger.update_request(event);
            assert_eq!(trigger.take_request(), Some(expected));
            assert_eq!(trigger.take_request(), None);
        }

        // Calling Update multiple times should return all the requests.
        {
            let event1 = VisibleTimeEvent {
                event_start_time: start_time_from_delta(TimeDelta::from_secs(3)),
                reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason {
                    destination_is_loaded: true,
                    ..TabSwitchReason::default()
                }),
            };
            let event2 = VisibleTimeEvent {
                event_start_time: start_time_from_delta(TimeDelta::from_secs(2)),
                reason: VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason),
            };
            let expected = RecordContentToVisibleTimeRequest {
                events: vec![event1, event2],
                ..RecordContentToVisibleTimeRequest::default()
            };
            trigger.update_request(event1);
            trigger.update_request(event2);
            assert_eq!(trigger.take_request(), Some(expected));
            assert_eq!(trigger.take_request(), None);
        }
    }
}
