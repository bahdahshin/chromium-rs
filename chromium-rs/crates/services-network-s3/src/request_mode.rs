// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/request_mode.h` and `.cc`.

use chromium_mojom::services::network::public::mojom::fetch_api::RequestMode;

/// `network::RequestModeToString`: the string for `mode`, as defined in
/// <https://fetch.spec.whatwg.org/#concept-request-mode>.
pub fn request_mode_to_string(mode: RequestMode) -> &'static str {
    match mode {
        RequestMode::kSameOrigin => "same-origin",
        RequestMode::kNoCors => "no-cors",
        RequestMode::kCors | RequestMode::kCorsWithForcedPreflight => "cors",
        RequestMode::kNavigate => "navigate",
    }
}
