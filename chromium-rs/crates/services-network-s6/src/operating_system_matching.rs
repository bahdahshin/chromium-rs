// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/trust_tokens/operating_system_matching.{h,cc}`.

use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenKeyCommitmentResult_Os;

/// `network::IsCurrentOperatingSystem`: whether `os` is the operating system
/// this code is built for. Only Android matches, as in the C++, so this is
/// false on Linux and ChromeOS.
pub fn is_current_operating_system(os: TrustTokenKeyCommitmentResult_Os) -> bool {
    cfg!(target_os = "android") && os == TrustTokenKeyCommitmentResult_Os::kAndroid
}
