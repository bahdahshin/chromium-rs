// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/browser/browser_context.h`: the profile that owns the
//! storage, the permissions and the other state of web pages.
//!
//! Only the pure virtual methods that use types of this port are here. The
//! others use the embedder delegates and managers of other slices
//! (download, storage partition, permission, push messaging, background sync
//! and so on), or are defined in `browser_context.cc`, which is not in this
//! slice. They are listed in `lib.rs`.

use content_public_s1::zoom_level_delegate::ZoomLevelDelegate;
use std::path::{Path, PathBuf};

/// `content::BrowserContext`, with its pure virtual methods that this port can
/// express. Implementations are provided by the embedder.
pub trait BrowserContext {
    /// The `HostZoomMap` type of the zoom level delegate, which the embedder
    /// defines.
    type HostZoomMap;

    /// `CreateZoomLevelDelegate(const base::FilePath&)`.
    fn create_zoom_level_delegate(
        &self,
        partition_path: &Path,
    ) -> Box<dyn ZoomLevelDelegate<HostZoomMap = Self::HostZoomMap>>;

    /// `GetPath()`: the directory of the profile.
    fn get_path(&self) -> PathBuf;

    /// `IsOffTheRecord()`: whether this is an incognito-like profile.
    fn is_off_the_record(&self) -> bool;
}
