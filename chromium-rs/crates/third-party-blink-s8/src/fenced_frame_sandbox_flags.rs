// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/frame/fenced_frame_sandbox_flags.h`.
//!
//! The header has only constants. The two `static_assert`s of the C++ are
//! unit tests in this file.

use chromium_mojom::services::network::public::mojom::web_sandbox_flags::WebSandboxFlags as F;
use services_network_s4::web_sandbox_flags::WebSandboxFlagSet as S;

/// `blink::kFencedFrameForcedSandboxFlags`: the features that are restricted in
/// fenced frame trees.
pub const FENCED_FRAME_FORCED_SANDBOX_FLAGS: S = S(F::kDocumentDomain as i32
    | F::kDownloads as i32
    | F::kModals as i32
    | F::kNavigation as i32
    | F::kOrientationLock as i32
    | F::kPlugins as i32
    | F::kPointerLock as i32
    | F::kPresentationController as i32
    | F::kStorageAccessByUserActivation as i32
    | F::kTopNavigation as i32
    | F::kAllowSameSiteNoneCookies as i32);

/// `blink::kFencedFrameMandatoryUnsandboxedFlags`: the features that are
/// allowed in fenced frame trees. Sandboxed frames that do not allow these
/// features can't load fenced frames.
pub const FENCED_FRAME_MANDATORY_UNSANDBOXED_FLAGS: S = S(F::kAutomaticFeatures as i32
    | F::kForms as i32
    | F::kOrigin as i32
    | F::kPopups as i32
    | F::kPropagatesToAuxiliaryBrowsingContexts as i32
    | F::kScripts as i32
    | F::kTopNavigationByUserActivation as i32
    | F::kTopNavigationToCustomProtocols as i32);

#[cfg(test)]
mod tests {
    use super::*;

    // The two static_asserts of the header.
    #[test]
    fn forced_and_mandatory_flags_are_disjoint() {
        assert_eq!(
            FENCED_FRAME_FORCED_SANDBOX_FLAGS & FENCED_FRAME_MANDATORY_UNSANDBOXED_FLAGS,
            S::kNone
        );
    }

    #[test]
    fn forced_and_mandatory_flags_cover_all_bits() {
        let all_bits = ((F::kMaxValue as i32) << 1) - 1;
        assert_eq!(
            (FENCED_FRAME_FORCED_SANDBOX_FLAGS | FENCED_FRAME_MANDATORY_UNSANDBOXED_FLAGS).0,
            all_bits
        );
    }
}
