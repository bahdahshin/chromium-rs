// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types of `chromeos/ash/experiences/arc/mojom/anr.mojom`. The generated
//! crate `chromium-mojom` does not have them, so they are written here.
//!
//! Both enums are `[Extensible]`: a value that the enum does not name can come
//! from the other side. So each is a wrapper around the number, and the names are
//! constants.

/// `arc::mojom::AnrType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnrType(pub i32);

impl AnrType {
    /// Other types of ANR which are not explicitly defined.
    pub const UNKNOWN: Self = Self(0);
    /// ANR while handling input events.
    pub const INPUT: Self = Self(1);
    /// ANR in foreground services.
    pub const FOREGROUND_SERVICE: Self = Self(2);
    /// ANR in broadcasts.
    pub const BROADCAST: Self = Self(3);
    /// ANR in content provider.
    pub const CONTENT_PROVIDER: Self = Self(4);
    /// App custom ANR.
    pub const APP_REQUESTED: Self = Self(5);
    /// ANR in processes.
    pub const PROCESS: Self = Self(6);
    /// ANR in background services.
    pub const BACKGROUND_SERVICE: Self = Self(7);
}

/// `arc::mojom::AnrSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnrSource(pub i32);

impl AnrSource {
    /// ANR coming from anything else than explicitly defined.
    pub const OTHER: Self = Self(0);
    /// ANR coming from system server.
    pub const SYSTEM_SERVER: Self = Self(1);
    /// ANR coming from system apps.
    pub const SYSTEM_APP: Self = Self(2);
    /// ANR coming from GMS core.
    pub const GMS_CORE: Self = Self(3);
    /// ANR coming from Play Store.
    pub const PLAY_STORE: Self = Self(4);
    /// ANR coming from first party Google apps.
    pub const FIRST_PARTY: Self = Self(5);
    /// ANR coming from ARC apps other than explicitly defined.
    pub const ARC_OTHER: Self = Self(6);
    /// ANR coming from the ARC app launcher.
    pub const ARC_APP_LAUNCHER: Self = Self(7);
}

/// `arc::mojom::Anr`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anr {
    pub anr_type: AnrType,
    pub source: AnrSource,
}

impl Anr {
    /// `mojom::Anr::New`.
    pub fn new(anr_type: AnrType, source: AnrSource) -> Self {
        Self { anr_type, source }
    }
}
