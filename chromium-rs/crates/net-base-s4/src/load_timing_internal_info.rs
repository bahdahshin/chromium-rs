// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/load_timing_internal_info.h` and
//! `net/base/load_timing_internal_info.cc`.
//!
//! The structs are generated from the mojom file in `chromium-mojom`, so they
//! are re-exported here. The defaults and the equality comparisons that the C++
//! `.cc` file defines are derived there.

pub use chromium_mojom::services::network::public::mojom::load_timing_internal_info::{
    AdvertisedAltSvcState, DohResolutionDetails, LoadTimingInternalInfo,
    MultiplexedSessionCreationInitiator, QuicConnectionReuseDetails,
    QuicSessionEstablishmentReason, QuicSessionNonReuseReason, ResolutionDetails, ResolutionSource,
    SessionSource,
};
