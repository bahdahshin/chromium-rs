// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/fingerprint/fingerprint.h`.
//!
//! The C++ class has only a static `Create()`, which each platform implements
//! in its own file. Those files are not in this slice, so the platform part is
//! a trait that the platform supplies.

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::device::public::mojom::fingerprint::Fingerprint as FingerprintInterface;

/// `device::Fingerprint`: the platform side of creating a fingerprint service.
pub trait Fingerprint {
    /// `device::Fingerprint::Create()`: binds `receiver` to a platform
    /// fingerprint implementation.
    fn create(receiver: PendingReceiver<dyn FingerprintInterface>);
}
