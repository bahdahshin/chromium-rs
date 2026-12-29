// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/overlay_info.h` and `.cc`.

use chromium_base::token::UnguessableToken;
use std::rc::Rc;

/// `OverlayInfo::RoutingToken`. An unset routing token means "do not use any
/// routing token". A null routing token cannot be serialized, which is why
/// `None` is used for "unset".
pub type RoutingToken = Option<UnguessableToken>;

/// `OverlayInfo`: the information that the decoder needs to make an overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OverlayInfo {
    /// The routing token for AndroidOverlay, if any.
    pub routing_token: RoutingToken,
    /// Is the player in fullscreen?
    pub is_fullscreen: bool,
    /// Is the player persistent video (PiP)?
    pub is_persistent_video: bool,
}

impl OverlayInfo {
    /// Returns true if and only if this specifies a routing token. That is,
    /// if there is enough information to create an overlay.
    pub fn has_valid_routing_token(&self) -> bool {
        self.routing_token.is_some()
    }

    /// Returns true if `other` refers to the same routing token as `self`.
    pub fn refers_to_same_overlay_as(&self, other: &OverlayInfo) -> bool {
        self.routing_token == other.routing_token
    }
}

/// `ProvideOverlayInfoCB`: a `RepeatingCallback`, as `Rc<dyn Fn>`. Used by the
/// player to provide overlay information to the decoder.
pub type ProvideOverlayInfoCb = Rc<dyn Fn(&OverlayInfo)>;

/// `RequestOverlayInfoCB`: a `RepeatingCallback` that takes a
/// `ProvideOverlayInfoCb`. The decoder can ask for overlay information
/// repeatedly with it.
pub type RequestOverlayInfoCb = Rc<dyn Fn(ProvideOverlayInfoCb)>;
