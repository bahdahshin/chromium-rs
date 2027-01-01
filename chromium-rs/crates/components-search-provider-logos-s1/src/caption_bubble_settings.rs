// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/live_caption/caption_bubble_settings.h`: the interface of the
//! settings of the caption bubble.

use std::rc::Weak;

/// `captions::CaptionBubbleSettings::Observer`.
pub trait CaptionBubbleSettingsObserver {
    fn on_live_translate_enabled_changed(&self);
    fn on_live_caption_language_changed(&self);
    fn on_live_translate_target_language_changed(&self);
}

/// `captions::CaptionBubbleSettings`. The language tag is `base::i18n::
/// LanguageTag`, which is not in any crate, so it is an associated type.
pub trait CaptionBubbleSettings {
    /// `base::i18n::LanguageTag`.
    type LanguageTag: Clone;

    fn set_observer(&mut self, observer: Weak<dyn CaptionBubbleSettingsObserver>);
    fn remove_observer(&mut self);
    fn is_live_translate_feature_enabled(&self) -> bool;
    fn get_live_caption_bubble_expanded(&self) -> bool;
    fn get_live_translate_enabled(&self) -> bool;
    fn get_live_caption_language_code(&self) -> String;
    fn get_live_translate_target_language_code(&self) -> Self::LanguageTag;
    fn set_live_caption_enabled(&mut self, enabled: bool);
    fn set_live_caption_bubble_expanded(&mut self, expanded: bool);
    fn set_live_translate_target_language_code(&mut self, language_tag: &Self::LanguageTag);
    fn should_adjust_position_on_expand(&self) -> bool;
}
