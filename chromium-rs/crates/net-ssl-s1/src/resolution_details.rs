// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/resolution_details.h`.
//!
//! The C++ header is marked `LINT.IfChange` to the mojom file that defines the
//! same structs for the network service. The mojom structs are generated in
//! `chromium-mojom`, and `net-base-s4` re-exports them. This module re-exports
//! them as well, so there is one definition of each type. The enumerator names
//! follow the mojom (`kUnknown`, `kCache`, ...), as the C++ enumerators do
//! after the code generator. The `operator==` of the C++ structs is the derived
//! `PartialEq`. `HttpConnectionInfoCoarse` is declared in the header and
//! defined in the same mojom.

pub use chromium_mojom::services::network::public::mojom::load_timing_internal_info::HttpConnectionInfoCoarse;
pub use net_base_s4::load_timing_internal_info::{
    DohResolutionDetails, ResolutionDetails, ResolutionSource, SessionSource,
};
