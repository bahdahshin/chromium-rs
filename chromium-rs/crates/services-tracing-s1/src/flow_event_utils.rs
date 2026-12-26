// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::FillFlowEvent`: sets the legacy flow fields of a trace event.
//!
//! The C++ code writes into the perfetto event context. Perfetto is not ported,
//! so the context and the legacy event are traits that the caller implements.

/// `TrackEvent::LegacyEvent::FlowDirection`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowDirection {
    Unspecified,
    In,
    Out,
    InOut,
}

/// The fields of `TrackEvent::LegacyEvent` that this function sets.
pub trait LegacyEventSink {
    /// `set_flow_direction`.
    fn set_flow_direction(&mut self, direction: FlowDirection);
    /// `set_bind_id`.
    fn set_bind_id(&mut self, bind_id: u64);
}

/// The event context of a trace event, the C++ `perfetto::EventContext`.
pub trait EventContext {
    /// `ctx.event()->set_legacy_event()`: the legacy event of this event.
    fn legacy_event(&mut self) -> &mut dyn LegacyEventSink;
}

/// `tracing::FillFlowEvent`.
pub fn fill_flow_event(ctx: &mut dyn EventContext, direction: FlowDirection, bind_id: u64) {
    let legacy_event = ctx.legacy_event();
    legacy_event.set_flow_direction(direction);
    legacy_event.set_bind_id(bind_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeLegacyEvent {
        direction: Option<FlowDirection>,
        bind_id: Option<u64>,
    }

    impl LegacyEventSink for FakeLegacyEvent {
        fn set_flow_direction(&mut self, direction: FlowDirection) {
            self.direction = Some(direction);
        }
        fn set_bind_id(&mut self, bind_id: u64) {
            self.bind_id = Some(bind_id);
        }
    }

    #[derive(Default)]
    struct FakeContext {
        legacy_event: FakeLegacyEvent,
    }

    impl EventContext for FakeContext {
        fn legacy_event(&mut self) -> &mut dyn LegacyEventSink {
            &mut self.legacy_event
        }
    }

    #[test]
    fn sets_direction_and_bind_id() {
        let mut ctx = FakeContext::default();
        fill_flow_event(&mut ctx, FlowDirection::Out, 42);
        assert_eq!(ctx.legacy_event.direction, Some(FlowDirection::Out));
        assert_eq!(ctx.legacy_event.bind_id, Some(42));
    }
}
