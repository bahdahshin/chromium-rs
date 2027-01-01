// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/page/content_to_visible_time_request.h`
//! and `third_party/blink/common/page/content_to_visible_time_request.cc`.
//!
//! The C++ moves events with `std::partition`, which does not keep their
//! order. The extraction functions here keep the order of the events in both
//! the moved and the remaining events.

use chromium_base::time::TimeTicks;

/// The reason of a tab switch that made a page visible.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
pub struct TabSwitchReason {
    pub destination_is_loaded: bool,
    pub had_saved_frame_at_start: bool,
    pub destination_is_frozen: bool,
}

/// The reason of a back-forward cache restore. It has no fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
pub struct BfCacheRestoreReason;

/// The reason of a visible-time event, the C++ `std::variant`. The first
/// alternative is the default, as in C++.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum VisibleTimeEventReason {
    TabSwitch(TabSwitchReason),
    BfCacheRestore(BfCacheRestoreReason),
}

impl Default for VisibleTimeEventReason {
    fn default() -> Self {
        Self::TabSwitch(TabSwitchReason::default())
    }
}

/// An event that made the page visible.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
pub struct VisibleTimeEvent {
    pub event_start_time: TimeTicks,
    pub reason: VisibleTimeEventReason,
}

/// A request to record the content-to-visible time of some events.
#[derive(Debug, Clone, Default, PartialEq, PartialOrd)]
pub struct RecordContentToVisibleTimeRequest {
    pub events: Vec<VisibleTimeEvent>,
    /// The time when the browser sent this request to the renderer. `None` for
    /// requests that are not sent to the renderer (for example those passed to
    /// `DelegatedFrameHost`).
    pub browser_dispatch_time: Option<TimeTicks>,
}

impl RecordContentToVisibleTimeRequest {
    /// Moves the events that match `should_move` to a new request and returns
    /// it, or `None` if no event matches. The events that do not match stay
    /// in `self.events`, which may then be empty.
    fn extract_events<F>(&mut self, should_move: F) -> Option<Self>
    where
        F: Fn(&VisibleTimeEvent) -> bool,
    {
        let (moved, kept): (Vec<VisibleTimeEvent>, Vec<VisibleTimeEvent>) =
            std::mem::take(&mut self.events)
                .into_iter()
                .partition(|event| should_move(event));
        if moved.is_empty() {
            self.events = kept;
            return None;
        }
        self.events = kept;
        Some(Self {
            events: moved,
            browser_dispatch_time: None,
        })
    }

    /// Moves all the events with reason [`VisibleTimeEventReason::TabSwitch`] to
    /// a new request and returns it, or `None` if there are none.
    pub fn extract_all_tab_switch_events(&mut self) -> Option<Self> {
        self.extract_events(|event| matches!(event.reason, VisibleTimeEventReason::TabSwitch(_)))
    }

    /// Moves all the events with reason [`VisibleTimeEventReason::TabSwitch`]
    /// and `had_saved_frame_at_start` to a new request and returns it, or `None`
    /// if there are none.
    pub fn extract_tab_switch_events_with_saved_frame(&mut self) -> Option<Self> {
        self.extract_events(|event| match event.reason {
            VisibleTimeEventReason::TabSwitch(tab_switch) => tab_switch.had_saved_frame_at_start,
            VisibleTimeEventReason::BfCacheRestore(_) => false,
        })
    }

    /// Returns true if there is one or more event, and all of them are tab
    /// switches.
    pub fn all_events_are_tab_switches(&self) -> bool {
        !self.events.is_empty()
            && self
                .events
                .iter()
                .all(|event| matches!(event.reason, VisibleTimeEventReason::TabSwitch(_)))
    }

    /// Returns true if there is one or more event, and all of them are tab
    /// switches with `had_saved_frame_at_start` set.
    pub fn all_events_are_tab_switches_with_saved_frame(&self) -> bool {
        !self.events.is_empty()
            && self.events.iter().all(|event| match event.reason {
                VisibleTimeEventReason::TabSwitch(tab_switch) => {
                    tab_switch.had_saved_frame_at_start
                }
                VisibleTimeEventReason::BfCacheRestore(_) => false,
            })
    }
}

/// The traits of `third_party/blink/common/page/record_content_to_visible_time_request_mojom_traits.cc`.
///
/// The generated `blink::mojom::RecordContentToVisibleTimeRequest` types are not
/// in `chromium-mojom`, so the mojom shapes are written here with the names of
/// the mojom file. The Mojo wire encoding is not part of this crate, so a round
/// trip here is a conversion to the mojom shape and back.
pub mod mojom_traits {
    use super::*;

    /// `blink::mojom::VisibleTimeTabSwitchReason`.
    #[derive(Debug, Clone, Copy, Default, PartialEq)]
    pub struct VisibleTimeTabSwitchReasonData {
        pub destination_is_loaded: bool,
        pub had_saved_frame_at_start: bool,
        pub destination_is_frozen: bool,
    }

    /// `blink::mojom::VisibleTimeEventReason`, a union.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum VisibleTimeEventReasonData {
        TabSwitch(VisibleTimeTabSwitchReasonData),
        BfcacheRestore,
    }

    /// `blink::mojom::VisibleTimeEvent`.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct VisibleTimeEventData {
        pub event_start_time: TimeTicks,
        pub reason: VisibleTimeEventReasonData,
    }

    /// `blink::mojom::RecordContentToVisibleTimeRequest`.
    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct RecordContentToVisibleTimeRequestData {
        pub events: Vec<VisibleTimeEventData>,
        pub browser_dispatch_time: Option<TimeTicks>,
    }

    /// `StructTraits<VisibleTimeTabSwitchReasonDataView, TabSwitchReason>`, the
    /// writing side.
    pub fn tab_switch_reason_to_mojom(reason: &TabSwitchReason) -> VisibleTimeTabSwitchReasonData {
        VisibleTimeTabSwitchReasonData {
            destination_is_loaded: reason.destination_is_loaded,
            had_saved_frame_at_start: reason.had_saved_frame_at_start,
            destination_is_frozen: reason.destination_is_frozen,
        }
    }

    /// `StructTraits<VisibleTimeTabSwitchReasonDataView, TabSwitchReason>::Read`.
    pub fn tab_switch_reason_from_mojom(data: &VisibleTimeTabSwitchReasonData) -> TabSwitchReason {
        TabSwitchReason {
            destination_is_loaded: data.destination_is_loaded,
            had_saved_frame_at_start: data.had_saved_frame_at_start,
            destination_is_frozen: data.destination_is_frozen,
        }
    }

    /// `UnionTraits<VisibleTimeEventReasonDataView, Reason>::GetTag` and the
    /// writing side of the union.
    pub fn reason_to_mojom(reason: &VisibleTimeEventReason) -> VisibleTimeEventReasonData {
        match reason {
            VisibleTimeEventReason::TabSwitch(tab_switch) => {
                VisibleTimeEventReasonData::TabSwitch(tab_switch_reason_to_mojom(tab_switch))
            }
            VisibleTimeEventReason::BfCacheRestore(_) => VisibleTimeEventReasonData::BfcacheRestore,
        }
    }

    /// `UnionTraits<VisibleTimeEventReasonDataView, Reason>::Read`.
    pub fn reason_from_mojom(data: &VisibleTimeEventReasonData) -> VisibleTimeEventReason {
        match data {
            VisibleTimeEventReasonData::TabSwitch(tab_switch) => {
                VisibleTimeEventReason::TabSwitch(tab_switch_reason_from_mojom(tab_switch))
            }
            VisibleTimeEventReasonData::BfcacheRestore => {
                VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason)
            }
        }
    }

    /// `StructTraits<VisibleTimeEventDataView, VisibleTimeEvent>`.
    pub fn event_to_mojom(event: &VisibleTimeEvent) -> VisibleTimeEventData {
        VisibleTimeEventData {
            event_start_time: event.event_start_time,
            reason: reason_to_mojom(&event.reason),
        }
    }

    /// `StructTraits<VisibleTimeEventDataView, VisibleTimeEvent>::Read`.
    pub fn event_from_mojom(data: &VisibleTimeEventData) -> VisibleTimeEvent {
        VisibleTimeEvent {
            event_start_time: data.event_start_time,
            reason: reason_from_mojom(&data.reason),
        }
    }

    /// `StructTraits<RecordContentToVisibleTimeRequestDataView, RecordContentToVisibleTimeRequest>`.
    pub fn request_to_mojom(
        request: &RecordContentToVisibleTimeRequest,
    ) -> RecordContentToVisibleTimeRequestData {
        RecordContentToVisibleTimeRequestData {
            events: request.events.iter().map(event_to_mojom).collect(),
            browser_dispatch_time: request.browser_dispatch_time,
        }
    }

    /// `StructTraits<RecordContentToVisibleTimeRequestDataView, RecordContentToVisibleTimeRequest>::Read`.
    pub fn request_from_mojom(
        data: &RecordContentToVisibleTimeRequestData,
    ) -> RecordContentToVisibleTimeRequest {
        RecordContentToVisibleTimeRequest {
            events: data.events.iter().map(event_from_mojom).collect(),
            browser_dispatch_time: data.browser_dispatch_time,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    /// `ContentToVisibleTimeRequestTest.MojoRoundTrip`, as a conversion to the
    /// mojom shape and back.
    #[test]
    fn mojo_round_trip() {
        let input = RecordContentToVisibleTimeRequest {
            events: vec![VisibleTimeEvent {
                event_start_time: TimeTicks::from_origin(TimeDelta::from_millis(1234)),
                reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason {
                    destination_is_loaded: true,
                    had_saved_frame_at_start: false,
                    destination_is_frozen: true,
                }),
            }],
            browser_dispatch_time: Some(TimeTicks::from_origin(TimeDelta::from_millis(1234))),
        };
        let output = mojom_traits::request_from_mojom(&mojom_traits::request_to_mojom(&input));
        assert_eq!(input, output);
    }

    /// `ContentToVisibleTimeRequestTest.MojoRoundTripWithoutBrowserDispatchTime`:
    /// a request without a dispatch time stays without one.
    #[test]
    fn mojo_round_trip_without_browser_dispatch_time() {
        let input = RecordContentToVisibleTimeRequest {
            events: vec![VisibleTimeEvent {
                event_start_time: TimeTicks::from_origin(TimeDelta::from_millis(1234)),
                reason: VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason),
            }],
            browser_dispatch_time: None,
        };
        let output = mojom_traits::request_from_mojom(&mojom_traits::request_to_mojom(&input));
        assert_eq!(output.browser_dispatch_time, None);
        assert_eq!(input, output);
    }

    fn tab_switch(had_saved_frame_at_start: bool) -> VisibleTimeEvent {
        VisibleTimeEvent {
            event_start_time: TimeTicks::default(),
            reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason {
                had_saved_frame_at_start,
                ..Default::default()
            }),
        }
    }

    fn bfcache() -> VisibleTimeEvent {
        VisibleTimeEvent {
            event_start_time: TimeTicks::default(),
            reason: VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason),
        }
    }

    #[test]
    fn default_reason_is_first_alternative() {
        assert_eq!(
            VisibleTimeEvent::default().reason,
            VisibleTimeEventReason::TabSwitch(TabSwitchReason::default())
        );
    }

    #[test]
    fn all_events_are_tab_switches() {
        let mut request = RecordContentToVisibleTimeRequest::default();
        assert!(!request.all_events_are_tab_switches());
        request.events.push(tab_switch(false));
        assert!(request.all_events_are_tab_switches());
        assert!(!request.all_events_are_tab_switches_with_saved_frame());
        request.events.push(bfcache());
        assert!(!request.all_events_are_tab_switches());
    }

    #[test]
    fn extract_all_tab_switch_events_moves_only_tab_switches() {
        let mut request = RecordContentToVisibleTimeRequest {
            events: vec![bfcache(), tab_switch(false), bfcache()],
            browser_dispatch_time: Some(TimeTicks::default()),
        };
        let moved = request
            .extract_all_tab_switch_events()
            .expect("one tab switch");
        assert_eq!(moved.events, vec![tab_switch(false)]);
        assert_eq!(moved.browser_dispatch_time, None);
        assert_eq!(request.events, vec![bfcache(), bfcache()]);
        assert_eq!(request.browser_dispatch_time, Some(TimeTicks::default()));
        assert!(request.extract_all_tab_switch_events().is_none());
    }

    #[test]
    fn extract_with_saved_frame_keeps_other_events() {
        let mut request = RecordContentToVisibleTimeRequest {
            events: vec![tab_switch(false), tab_switch(true), bfcache()],
            browser_dispatch_time: None,
        };
        let moved = request
            .extract_tab_switch_events_with_saved_frame()
            .expect("one event with a saved frame");
        assert_eq!(moved.events, vec![tab_switch(true)]);
        assert_eq!(request.events, vec![tab_switch(false), bfcache()]);
        assert!(request
            .extract_tab_switch_events_with_saved_frame()
            .is_none());
    }

    #[test]
    fn with_saved_frame_predicates() {
        let request = RecordContentToVisibleTimeRequest {
            events: vec![tab_switch(true), tab_switch(true)],
            browser_dispatch_time: None,
        };
        assert!(request.all_events_are_tab_switches_with_saved_frame());
        let empty = RecordContentToVisibleTimeRequest::default();
        assert!(!empty.all_events_are_tab_switches_with_saved_frame());
    }

    fn ts(destination_is_loaded: bool, had_saved_frame_at_start: bool) -> VisibleTimeEvent {
        VisibleTimeEvent {
            event_start_time: TimeTicks::default(),
            reason: VisibleTimeEventReason::TabSwitch(TabSwitchReason {
                destination_is_loaded,
                had_saved_frame_at_start,
                destination_is_frozen: false,
            }),
        }
    }

    fn request(events: Vec<VisibleTimeEvent>) -> RecordContentToVisibleTimeRequest {
        RecordContentToVisibleTimeRequest {
            events,
            browser_dispatch_time: None,
        }
    }

    /// Returns the events of `events` as a sorted list of debug strings, so that
    /// the comparison does not depend on order, as `UnorderedElementsAre` does.
    fn unordered(events: &[VisibleTimeEvent]) -> Vec<String> {
        let mut names: Vec<String> = events.iter().map(|event| format!("{event:?}")).collect();
        names.sort();
        names
    }

    #[test]
    fn extract_tab_switch_events_empty() {
        let mut empty = request(Vec::new());
        assert_eq!(empty.extract_tab_switch_events_with_saved_frame(), None);
        assert!(!empty.all_events_are_tab_switches_with_saved_frame());
    }

    #[test]
    fn extract_all_tab_switch_events_empty() {
        let mut empty = request(Vec::new());
        assert_eq!(empty.extract_all_tab_switch_events(), None);
        assert!(!empty.all_events_are_tab_switches());
    }

    #[test]
    fn extract_tab_switch_events_no_matches() {
        let event1 = bfcache();
        let event2 = ts(false, false);
        let mut req = request(vec![event1, event2]);
        assert_eq!(req.extract_tab_switch_events_with_saved_frame(), None);
        assert_eq!(unordered(&req.events), unordered(&[event1, event2]));
        assert!(!req.all_events_are_tab_switches_with_saved_frame());
    }

    #[test]
    fn extract_all_tab_switch_events_no_matches() {
        let event1 = bfcache();
        let mut req = request(vec![event1]);
        assert_eq!(req.extract_all_tab_switch_events(), None);
        assert_eq!(unordered(&req.events), unordered(&[event1]));
        assert!(!req.all_events_are_tab_switches());
    }

    #[test]
    fn extract_tab_switch_events_all_matches() {
        let event1 = ts(true, true);
        let event2 = ts(false, true);
        let mut req = request(vec![event1, event2]);
        assert!(req.all_events_are_tab_switches_with_saved_frame());
        let moved = req
            .extract_tab_switch_events_with_saved_frame()
            .expect("all events match");
        assert_eq!(unordered(&moved.events), unordered(&[event1, event2]));
        assert!(moved.all_events_are_tab_switches_with_saved_frame());
        assert!(req.events.is_empty());
        assert!(!req.all_events_are_tab_switches_with_saved_frame());
    }

    #[test]
    fn extract_all_tab_switch_events_all_matches() {
        let event1 = ts(true, true);
        let event2 = ts(false, true);
        let event3 = ts(false, false);
        let mut req = request(vec![event1, event2, event3]);
        assert!(req.all_events_are_tab_switches());
        let moved = req
            .extract_all_tab_switch_events()
            .expect("all events match");
        assert_eq!(
            unordered(&moved.events),
            unordered(&[event1, event2, event3])
        );
        assert!(moved.all_events_are_tab_switches());
        assert!(req.events.is_empty());
        assert!(!req.all_events_are_tab_switches());
    }

    #[test]
    fn extract_tab_switch_events_mixed() {
        let event1 = ts(true, true);
        let event2 = bfcache();
        let event3 = ts(false, true);
        let event4 = ts(true, false);
        let mut req = request(vec![event1, event2, event3, event4]);
        assert!(!req.all_events_are_tab_switches_with_saved_frame());
        let moved = req
            .extract_tab_switch_events_with_saved_frame()
            .expect("two events match");
        assert_eq!(unordered(&moved.events), unordered(&[event1, event3]));
        assert!(moved.all_events_are_tab_switches_with_saved_frame());
        assert_eq!(unordered(&req.events), unordered(&[event2, event4]));
        assert!(!req.all_events_are_tab_switches_with_saved_frame());
    }

    #[test]
    fn extract_all_tab_switch_events_mixed() {
        let event1 = ts(true, true);
        let event2 = bfcache();
        let event3 = ts(false, true);
        let event4 = ts(true, false);
        let mut req = request(vec![event1, event2, event3, event4]);
        assert!(!req.all_events_are_tab_switches());
        let moved = req
            .extract_all_tab_switch_events()
            .expect("three events match");
        assert_eq!(
            unordered(&moved.events),
            unordered(&[event1, event3, event4])
        );
        assert!(moved.all_events_are_tab_switches());
        assert_eq!(unordered(&req.events), unordered(&[event2]));
        assert!(!req.all_events_are_tab_switches());
    }
}
