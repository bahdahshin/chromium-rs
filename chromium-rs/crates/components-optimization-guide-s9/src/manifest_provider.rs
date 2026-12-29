// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/manifest_provider.h`.
//! That header is in no slice, and is only an interface, so it is ported here.

use std::path::PathBuf;

use chromium_base::observers::Subscription;

/// `ManifestProvider::ReadyCallback`. Called with the installed config
/// directory, or `None` if none is available after the initial check.
pub type ReadyCallback = Box<dyn Fn(Option<PathBuf>)>;

/// `optimization_guide::ManifestProvider`.
pub trait ManifestProvider {
    /// `ListenForManifestReady`. The callback is removed when the returned
    /// subscription is dropped.
    fn listen_for_manifest_ready(&self, on_ready: ReadyCallback) -> Subscription;
}
