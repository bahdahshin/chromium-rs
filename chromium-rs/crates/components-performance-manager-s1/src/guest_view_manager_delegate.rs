// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/guest_view/browser/guest_view_manager_delegate.h` and
//! `.cc`.
//!
//! `GuestViewBase` and `GuestViewManager` are classes of the guest view
//! browser code, which is not in this slice. They are empty traits here, so
//! that the delegate can name them.

use chromium_base::value::Dict;
use content_public_s3::web_contents::WebContents;

/// Stands for `guest_view::GuestViewBase`, which is not in this slice.
pub trait GuestViewBase {}

/// Stands for `guest_view::GuestViewManager`, which is not in this slice.
pub trait GuestViewManager {}

/// `GuestViewManagerDelegate`. Every method has the default of the C++ class.
pub trait GuestViewManagerDelegate {
    /// Invoked after `guest_web_contents` is added.
    fn on_guest_added<W: WebContents + ?Sized>(&self, _guest_web_contents: &W) {}

    /// Dispatches the event `event_name` with `args` to the embedder of `guest`,
    /// with `instance_id` for routing.
    fn dispatch_event(
        &mut self,
        _event_name: &str,
        _args: Dict,
        _guest: &mut dyn GuestViewBase,
        _instance_id: i32,
    ) {
    }

    /// Indicates whether `guest` can be used within the context where it was
    /// created. False by default.
    fn is_guest_available_to_context(&self, _guest: &dyn GuestViewBase) -> bool {
        false
    }

    /// Indicates whether `guest` is owned by an extension or Chrome App. False
    /// by default.
    fn is_owned_by_extension(&mut self, _guest: &dyn GuestViewBase) -> bool {
        false
    }

    /// Indicates whether `guest` is owned by a Controlled Frame embedder. False
    /// by default.
    fn is_owned_by_controlled_frame_embedder(&mut self, _guest: &dyn GuestViewBase) -> bool {
        false
    }

    /// Registers additional GuestView types that the manager can create.
    fn register_additional_guest_view_types(&mut self, _manager: &mut dyn GuestViewManager) {}
}
