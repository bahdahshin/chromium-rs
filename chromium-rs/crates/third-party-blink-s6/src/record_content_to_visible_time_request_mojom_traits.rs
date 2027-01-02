// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/page/record_content_to_visible_time_request_mojom_traits.h`.
//!
//! The `StructTraits` and `UnionTraits` getters of the header, on the domain
//! types of `third_party_blink_s4::content_to_visible_time_request`, and the
//! `Read` functions and `GetTag` of the `.cc` file. The generated messages of
//! `widget/record_content_to_visible_time_request.mojom` are not in
//! `chromium-mojom`: the domain types stand in for the `DataView`s. Their fields
//! are the fields of the mojom structs, and the mojom has no nullable field
//! except `browser_dispatch_time`, which is an `Option`. So a `Read` here always
//! succeeds, and the `bool` results are `true`, as the C++ returns for valid
//! input. The Mojo wire encoding is not part of this port.

use chromium_base::time::TimeTicks;
use third_party_blink_s4::content_to_visible_time_request::{
    BfCacheRestoreReason, RecordContentToVisibleTimeRequest, TabSwitchReason, VisibleTimeEvent,
    VisibleTimeEventReason,
};

/// `StructTraits<VisibleTimeTabSwitchReasonDataView>::destination_is_loaded`.
pub fn destination_is_loaded(reason: &TabSwitchReason) -> bool {
    reason.destination_is_loaded
}

/// `StructTraits<VisibleTimeTabSwitchReasonDataView>::had_saved_frame_at_start`.
pub fn had_saved_frame_at_start(reason: &TabSwitchReason) -> bool {
    reason.had_saved_frame_at_start
}

/// `StructTraits<VisibleTimeTabSwitchReasonDataView>::destination_is_frozen`.
pub fn destination_is_frozen(reason: &TabSwitchReason) -> bool {
    reason.destination_is_frozen
}

/// `UnionTraits<VisibleTimeEventReasonDataView>::tab_switch`. C++ `std::get`
/// throws when the reason is another alternative, so that is `None` here.
pub fn tab_switch(reason: &VisibleTimeEventReason) -> Option<&TabSwitchReason> {
    match reason {
        VisibleTimeEventReason::TabSwitch(tab_switch) => Some(tab_switch),
        VisibleTimeEventReason::BfCacheRestore(_) => None,
    }
}

/// `UnionTraits<VisibleTimeEventReasonDataView>::bfcache_restore`: always true.
pub fn bfcache_restore(_reason: &VisibleTimeEventReason) -> bool {
    true
}

/// `StructTraits<VisibleTimeEventDataView>::event_start_time`.
pub fn event_start_time(event: &VisibleTimeEvent) -> TimeTicks {
    event.event_start_time
}

/// `StructTraits<VisibleTimeEventDataView>::reason`.
pub fn reason(event: &VisibleTimeEvent) -> &VisibleTimeEventReason {
    &event.reason
}

/// `StructTraits<RecordContentToVisibleTimeRequestDataView>::events`.
pub fn events(request: &RecordContentToVisibleTimeRequest) -> &[VisibleTimeEvent] {
    &request.events
}

/// `StructTraits<RecordContentToVisibleTimeRequestDataView>::browser_dispatch_time`.
pub fn browser_dispatch_time(request: &RecordContentToVisibleTimeRequest) -> Option<TimeTicks> {
    request.browser_dispatch_time
}

/// `UnionTraits<VisibleTimeEventReasonDataView, VisibleTimeEvent::Reason>::GetTag`.
/// The tag names the alternative that the reason holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibleTimeEventReasonTag {
    TabSwitch,
    BfcacheRestore,
}

/// `UnionTraits<VisibleTimeEventReasonDataView, VisibleTimeEvent::Reason>::GetTag`.
pub fn visible_time_event_reason_get_tag(
    reason: &VisibleTimeEventReason,
) -> VisibleTimeEventReasonTag {
    match reason {
        VisibleTimeEventReason::TabSwitch(_) => VisibleTimeEventReasonTag::TabSwitch,
        VisibleTimeEventReason::BfCacheRestore(_) => VisibleTimeEventReasonTag::BfcacheRestore,
    }
}

/// `StructTraits<VisibleTimeTabSwitchReasonDataView, VisibleTimeEvent::TabSwitchReason>::Read`.
pub fn visible_time_tab_switch_reason_read(
    data: &TabSwitchReason,
    out: &mut TabSwitchReason,
) -> bool {
    out.destination_is_loaded = data.destination_is_loaded;
    out.had_saved_frame_at_start = data.had_saved_frame_at_start;
    out.destination_is_frozen = data.destination_is_frozen;
    true
}

/// `UnionTraits<VisibleTimeEventReasonDataView, VisibleTimeEvent::Reason>::Read`.
pub fn visible_time_event_reason_read(
    data: &VisibleTimeEventReason,
    out: &mut VisibleTimeEventReason,
) -> bool {
    match data {
        VisibleTimeEventReason::TabSwitch(tab_switch) => {
            let mut read = TabSwitchReason::default();
            if !visible_time_tab_switch_reason_read(tab_switch, &mut read) {
                return false;
            }
            *out = VisibleTimeEventReason::TabSwitch(read);
            true
        }
        VisibleTimeEventReason::BfCacheRestore(_) => {
            *out = VisibleTimeEventReason::BfCacheRestore(BfCacheRestoreReason);
            true
        }
    }
}

/// `StructTraits<VisibleTimeEventDataView, VisibleTimeEvent>::Read`.
pub fn visible_time_event_read(data: &VisibleTimeEvent, out: &mut VisibleTimeEvent) -> bool {
    out.event_start_time = data.event_start_time;
    visible_time_event_reason_read(&data.reason, &mut out.reason)
}

/// `StructTraits<RecordContentToVisibleTimeRequestDataView, RecordContentToVisibleTimeRequest>::Read`.
/// The events are read first, then the browser dispatch time, as in the C++.
pub fn record_content_to_visible_time_request_read(
    data: &RecordContentToVisibleTimeRequest,
    out: &mut RecordContentToVisibleTimeRequest,
) -> bool {
    let mut events = Vec::with_capacity(data.events.len());
    for event in &data.events {
        let mut read = VisibleTimeEvent::default();
        if !visible_time_event_read(event, &mut read) {
            return false;
        }
        events.push(read);
    }
    out.events = events;
    out.browser_dispatch_time = data.browser_dispatch_time;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab_switch_reason() -> VisibleTimeEventReason {
        VisibleTimeEventReason::TabSwitch(TabSwitchReason {
            destination_is_loaded: true,
            had_saved_frame_at_start: false,
            destination_is_frozen: true,
        })
    }

    #[test]
    fn tab_switch_getters() {
        let reason = tab_switch_reason();
        let Some(tab) = tab_switch(&reason) else {
            panic!("a tab switch reason must give its tab switch");
        };
        assert!(destination_is_loaded(tab));
        assert!(!had_saved_frame_at_start(tab));
        assert!(destination_is_frozen(tab));
    }

    #[test]
    fn bfcache_restore_is_the_other_alternative() {
        let bfcache = VisibleTimeEventReason::BfCacheRestore(Default::default());
        assert!(tab_switch(&bfcache).is_none());
        assert!(bfcache_restore(&bfcache));
        assert!(bfcache_restore(&tab_switch_reason()));
    }

    #[test]
    fn event_and_request_getters() {
        let time = TimeTicks::default();
        let event = VisibleTimeEvent {
            event_start_time: time,
            reason: tab_switch_reason(),
        };
        assert_eq!(event_start_time(&event), time);
        assert_eq!(reason(&event), &tab_switch_reason());

        let request = RecordContentToVisibleTimeRequest {
            events: vec![event],
            browser_dispatch_time: Some(time),
        };
        assert_eq!(events(&request).len(), 1);
        assert_eq!(browser_dispatch_time(&request), Some(time));
    }
}
