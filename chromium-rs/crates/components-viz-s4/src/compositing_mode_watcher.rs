// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The two mojo interfaces of `services/viz/public/mojom/compositing/
//! compositing_mode_watcher.mojom`, as traits. `chromium-mojom` has no generated
//! code for them, so this module stands in for it.

use chromium_mojom::bindings::PendingRemote;

/// `viz::mojom::CompositingModeReporter`.
pub trait CompositingModeReporter {
    /// `AddCompositingModeWatcher`.
    fn add_compositing_mode_watcher(&self, watcher: PendingRemote<dyn CompositingModeWatcher>);
}

/// `viz::mojom::CompositingModeWatcher`.
pub trait CompositingModeWatcher {
    /// `CompositingModeFallbackToSoftware`.
    fn compositing_mode_fallback_to_software(&self);
}
