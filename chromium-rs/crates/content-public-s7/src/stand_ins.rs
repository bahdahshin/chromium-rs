// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stand-ins for types that the C++ of this slice uses and that no crate has.
//!
//! Each one holds only what this slice needs. The blink mojom enums and
//! structs below are generated in Chromium from `.mojom` files that are not in
//! `chromium-mojom`; their values are copied from those files.

/// `content::RenderFrameHost`. The functions of this slice only pass a pointer
/// to it on, so the trait has no methods.
pub trait RenderFrameHost {}

/// `content::WebContents`. The traits of `content-public-s2` and
/// `content-public-s3` for the browser objects have associated types that must
/// be named to be used as `dyn`. The functions of this slice only pass these
/// objects on, so they take this empty trait instead.
pub trait WebContentsRef {}

/// `content::BrowserContext`. See `WebContentsRef`.
pub trait BrowserContextRef {}

/// `content::RenderProcessHost`. See `WebContentsRef`.
pub trait RenderProcessHostRef {}

/// `content::StoragePartition`. See `WebContentsRef`.
pub trait StoragePartitionRef {}

/// `content::WebUIController`. The WebUI of this slice only stores it and
/// returns it, so the trait has no methods.
pub trait WebUIController {}

/// `blink::mojom::RendererAudioInputStreamFactoryClient`. The broker only
/// passes it to the audio service, so the trait has no methods.
pub trait RendererAudioInputStreamFactoryClient {}

/// `blink::mojom::WellKnownDirectory`, from
/// `third_party/blink/public/mojom/file_system_access/file_system_access_manager.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WellKnownDirectory {
    /// `kDirDesktop`.
    Desktop,
    /// `kDirDocuments`.
    Documents,
    /// `kDirDownloads`.
    Downloads,
    /// `kDirMusic`.
    Music,
    /// `kDirPictures`.
    Pictures,
    /// `kDirVideos`.
    Videos,
}

/// `blink::mojom::BackgroundSyncState`, from `background_sync.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackgroundSyncState {
    /// `PENDING`.
    Pending,
    /// `FIRING`.
    Firing,
    /// `REREGISTERED_WHILE_FIRING`.
    ReregisteredWhileFiring,
}

/// `blink::mojom::BackgroundSyncType`, from `background_sync.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackgroundSyncType {
    /// `ONE_SHOT`.
    OneShot,
    /// `PERIODIC`.
    Periodic,
}

/// `blink::mojom::SyncRegistrationOptions`, from `background_sync.mojom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncRegistrationOptions {
    /// `string tag = ""`.
    pub tag: String,
    /// `int64 min_interval = -1`, in milliseconds. -1 for one-shot syncs.
    pub min_interval: i64,
}

impl Default for SyncRegistrationOptions {
    fn default() -> Self {
        SyncRegistrationOptions {
            tag: String::new(),
            min_interval: -1,
        }
    }
}

/// `blink::mojom::BackgroundFetchFailureReason`, from
/// `background_fetch.mojom`. The C++ name `NONE` is `NoFailure` here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackgroundFetchFailureReason {
    /// `NONE`.
    NoFailure,
    /// `CANCELLED_FROM_UI`.
    CancelledFromUi,
    /// `CANCELLED_BY_DEVELOPER`.
    CancelledByDeveloper,
    /// `BAD_STATUS`.
    BadStatus,
    /// `FETCH_ERROR`.
    FetchError,
    /// `SERVICE_WORKER_UNAVAILABLE`.
    ServiceWorkerUnavailable,
    /// `QUOTA_EXCEEDED`.
    QuotaExceeded,
    /// `DOWNLOAD_TOTAL_EXCEEDED`.
    DownloadTotalExceeded,
}
