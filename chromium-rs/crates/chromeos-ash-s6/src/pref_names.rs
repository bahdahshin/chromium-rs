// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/pref_names.h`.

/// `ash::babelorca::prefs::kCaptionBubbleExpanded`.
pub const CAPTION_BUBBLE_EXPANDED: &str = "ash.babelorca.caption_bubble_expanded";

/// `ash::babelorca::prefs::kTranslateTargetLanguageCode`.
pub const TRANSLATE_TARGET_LANGUAGE_CODE: &str = "ash.babelorca.translate_target_language_code";

/// `ash::babelorca::prefs::kTachyonClientUuid`.
pub const TACHYON_CLIENT_UUID: &str = "ash.babelorca.tachyon_client_uuid";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_stable() {
        assert_eq!(
            CAPTION_BUBBLE_EXPANDED,
            "ash.babelorca.caption_bubble_expanded"
        );
        assert_eq!(
            TRANSLATE_TARGET_LANGUAGE_CODE,
            "ash.babelorca.translate_target_language_code"
        );
        assert_eq!(TACHYON_CLIENT_UUID, "ash.babelorca.tachyon_client_uuid");
    }
}
