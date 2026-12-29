// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/spotlight/spotlight_constants.h`.

use std::rc::Rc;

/// `CrdConnectionState`: the states that `remoting::RemotingClient` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CrdConnectionState {
    Unknown = 0,
    Connecting = 1,
    Connected = 2,
    Disconnected = 3,
    Failed = 4,
    Timeout = 5,
}

/// `SpotlightCrdStateUpdatedCallback`: a `base::RepeatingCallback`, which can be
/// called many times.
pub type SpotlightCrdStateUpdatedCallback = Rc<dyn Fn(CrdConnectionState)>;
