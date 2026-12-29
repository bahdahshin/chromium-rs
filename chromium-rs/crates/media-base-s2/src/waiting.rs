// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/waiting.h`.

use std::rc::Rc;

/// `media::WaitingReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WaitingReason {
    /// Playback cannot start because the media may contain encrypted blocks
    /// and no CDM is set. It starts after a CDM is set.
    NoCdm,
    /// Playback cannot proceed because a decryption key is not available. It
    /// resumes when the key is available.
    NoDecryptionKey,
    /// The decoder lost its state, e.g. the reference frames. Reset the
    /// decoder and seek to a key frame.
    DecoderStateLost,
    /// The secure output surface is gone, e.g. the page was backgrounded.
    SecureSurfaceLost,
}

/// `WaitingReason::kMaxValue`.
pub const WAITING_REASON_MAX_VALUE: WaitingReason = WaitingReason::SecureSurfaceLost;

/// `WaitingCB`. A `RepeatingCallback`, as `Rc<dyn Fn>`.
pub type WaitingCb = Rc<dyn Fn(WaitingReason)>;
