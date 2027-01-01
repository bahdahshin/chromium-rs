// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/vr/create_anchor_request.h` and `.cc`.
//!
//! The C++ types `mojom::XRNativeOriginInformation`, `PlaneId` and `AnchorId`
//! come from mojom and `base::IdTypeU64` headers that no crate has. They are
//! type parameters here: `O` for the origin information (cloned by the
//! constructor, as `Clone()` is in the C++), `P` for the plane id and `A` for
//! the anchor id that the callback receives.

use chromium_base::time::{Clock, TimeTicks};
use ui_gfx_s4::geometry::transform::Transform;

/// `device::CreateAnchorCallback`: `OnceCallback<void(const optional<AnchorId>&)>`.
pub type CreateAnchorCallback<A> = Box<dyn FnOnce(Option<A>)>;

/// `device::CreateAnchorRequest`.
pub struct CreateAnchorRequest<O, P, A> {
    native_origin_information: O,
    native_origin_from_anchor: Transform,
    request_start_time: TimeTicks,
    plane_id: Option<P>,
    callback: Option<CreateAnchorCallback<A>>,
}

impl<O: Clone, P: Copy, A> CreateAnchorRequest<O, P, A> {
    /// The constructor. It copies the origin information and reads the start
    /// time from `clock`, as `TimeTicks::Now()` is read in the C++.
    pub fn new(
        native_origin_information: &O,
        native_origin_from_anchor: Transform,
        plane_id: Option<P>,
        callback: CreateAnchorCallback<A>,
        clock: &dyn Clock,
    ) -> Self {
        Self {
            native_origin_information: native_origin_information.clone(),
            native_origin_from_anchor,
            request_start_time: clock.now_ticks(),
            plane_id,
            callback: Some(callback),
        }
    }

    /// `GetNativeOriginInformation`.
    pub const fn get_native_origin_information(&self) -> &O {
        &self.native_origin_information
    }

    /// `GetNativeOriginFromAnchor`.
    pub const fn get_native_origin_from_anchor(&self) -> &Transform {
        &self.native_origin_from_anchor
    }

    /// `GetRequestStartTime`.
    pub const fn get_request_start_time(&self) -> &TimeTicks {
        &self.request_start_time
    }

    /// `GetPlaneId`.
    pub const fn get_plane_id(&self) -> Option<P> {
        self.plane_id
    }

    /// `TakeCallback`. The callback is moved out, and a second call gives
    /// `None`, as a moved-from `OnceCallback` is null in the C++.
    pub fn take_callback(&mut self) -> Option<CreateAnchorCallback<A>> {
        self.callback.take()
    }
}

#[cfg(test)]
mod tests {
    use super::CreateAnchorRequest;
    use chromium_base::time::{Clock, TestClock, TimeDelta};
    use std::cell::RefCell;
    use std::rc::Rc;
    use ui_gfx_s4::geometry::transform::Transform;

    #[derive(Clone, Debug, PartialEq)]
    struct Origin(String);

    #[test]
    fn keeps_what_it_was_given_and_hands_out_the_callback_once() {
        let clock = TestClock::default();
        let seen: Rc<RefCell<Vec<Option<u64>>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        let origin = Origin("stage".to_string());
        let start = clock.now_ticks();
        let mut request: CreateAnchorRequest<Origin, u32, u64> = CreateAnchorRequest::new(
            &origin,
            Transform::default(),
            Some(7),
            Box::new(move |anchor| sink.borrow_mut().push(anchor)),
            &clock,
        );
        clock.advance(TimeDelta::from_millis(5));

        assert_eq!(&origin, request.get_native_origin_information());
        assert_eq!(
            &Transform::default(),
            request.get_native_origin_from_anchor()
        );
        assert_eq!(&start, request.get_request_start_time());
        assert_eq!(Some(7), request.get_plane_id());

        let callback = request.take_callback();
        assert!(callback.is_some());
        assert!(request.take_callback().is_none());
        if let Some(callback) = callback {
            callback(Some(42));
        }
        assert_eq!(vec![Some(42)], *seen.borrow());
    }
}
