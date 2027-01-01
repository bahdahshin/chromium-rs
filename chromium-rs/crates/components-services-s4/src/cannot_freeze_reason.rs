// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/freezing/cannot_freeze_reason.cc`.

use components_url_pattern_index_s1::cannot_freeze_reason::CannotFreezeReason;

/// `CannotFreezeReasonToString`. The enum is matched completely by
/// `CannotFreezeReason::to_str`, which has the strings of the C++ switch.
pub fn cannot_freeze_reason_to_string(reason: CannotFreezeReason) -> &'static str {
    reason.to_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_of_reasons() {
        assert_eq!(
            cannot_freeze_reason_to_string(CannotFreezeReason::Visible),
            "visible"
        );
        assert_eq!(
            cannot_freeze_reason_to_string(CannotFreezeReason::HoldingIndexedDbLock),
            "holding IndexedDB lock"
        );
        assert_eq!(
            cannot_freeze_reason_to_string(CannotFreezeReason::WebUi),
            "WebUI"
        );
    }
}
