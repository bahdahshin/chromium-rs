// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/caption_bubble_settings_impl.{h,cc}`.
//!
//! The settings of the caption bubble, stored in the profile's preferences.
//! The language tag is [`LanguageTag`], which keeps the text of the tag.
//! Validating a tag is ICU's job, so it is the [`LanguageTagParser`] trait
//! that the caller supplies.

use std::rc::{Rc, Weak};

use ash_constants_s1::ash_features::is_boca_adjust_caption_bubble_on_expand_enabled;
use chromeos_ash_s6::pref_names::{CAPTION_BUBBLE_EXPANDED, TRANSLATE_TARGET_LANGUAGE_CODE};
use chromium_base::feature::FeatureList;
use components_prefs_s1::pref_registry_simple::LanguageTag as PrefLanguageTag;
use components_prefs_s2::pref_change_registrar::{NamedChangeCallback, PrefChangeRegistrar};
use components_prefs_s2::pref_service::PrefService;
use components_search_provider_logos_s1::caption_bubble_settings::{
    CaptionBubbleSettings, CaptionBubbleSettingsObserver,
};

/// `base::i18n::GetKnownLanguageTag("und")`: the undetermined language.
const UNDETERMINED_LANGUAGE: &str = "und";

/// `base::i18n::LanguageTag`, kept as the text of the tag. The C++ tags are
/// canonical; this port compares the text as it was stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// A tag with the text `tag`. The text is not checked.
    pub fn new(tag: &str) -> Self {
        LanguageTag(tag.to_string())
    }

    /// The text of the tag.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `base::i18n::GetLanguageTagFromString`. Validating a tag needs ICU, which is
/// third-party code, so it is a trait here. Returns `None` if `locale` is not a
/// valid tag.
pub trait LanguageTagParser {
    fn get_language_tag_from_string(&self, locale: &str) -> Option<LanguageTag>;
}

/// `base::i18n::LanguageTagToValue` for a preference: the tag, as the preference
/// store holds it.
struct PrefTag<'a>(&'a LanguageTag);

impl PrefLanguageTag for PrefTag<'_> {
    fn tag_string(&self) -> &str {
        self.0.as_str()
    }
}

/// `ash::babelorca::CaptionBubbleSettingsImpl`.
pub struct CaptionBubbleSettingsImpl {
    /// `profile_prefs_`.
    profile_prefs: Rc<PrefService>,
    /// `pref_change_registrar_`: set while an observer is set.
    pref_change_registrar: Option<PrefChangeRegistrar>,
    /// `translate_allowed_`.
    translate_allowed: bool,
    /// `translate_enabled_`.
    translate_enabled: bool,
    /// `caption_language_code_`.
    caption_language_code: String,
    /// `on_local_caption_closed_cb_`.
    on_local_caption_closed_cb: Rc<dyn Fn()>,
    /// `observer_`. None when no observer is set.
    observer: Option<Weak<dyn CaptionBubbleSettingsObserver>>,
    /// The feature states that `features::IsBocaAdjustCaptionBubbleOnExpandEnabled`
    /// reads. The C++ reads the process-wide list.
    features: FeatureList,
}

impl CaptionBubbleSettingsImpl {
    /// `CaptionBubbleSettingsImpl(profile_prefs, caption_language_code,
    /// on_local_caption_closed_cb)`. The C++ constructor calls
    /// `base::i18n::GetLanguageTagFromString` itself; here the parser and the
    /// feature states are passed in.
    pub fn new(
        profile_prefs: Rc<PrefService>,
        caption_language_code: &str,
        on_local_caption_closed_cb: Rc<dyn Fn()>,
        features: FeatureList,
        language_tag_parser: &dyn LanguageTagParser,
    ) -> Self {
        let mut settings = Self {
            profile_prefs,
            pref_change_registrar: None,
            translate_allowed: true,
            translate_enabled: false,
            caption_language_code: caption_language_code.to_string(),
            on_local_caption_closed_cb,
            observer: None,
            features,
        };
        if settings.get_live_translate_target_language_code()
            == LanguageTag::new(UNDETERMINED_LANGUAGE)
        {
            if let Some(tag) =
                language_tag_parser.get_language_tag_from_string(&settings.caption_language_code)
            {
                settings.set_live_translate_target_language_code(&tag);
            }
        }
        settings
    }

    /// `SetLiveTranslateEnabled`: notifies the observer when the state changes.
    pub fn set_live_translate_enabled(&mut self, enabled: bool) {
        let enabled_changed = self.translate_enabled != enabled;
        self.translate_enabled = enabled;
        if !enabled_changed {
            return;
        }
        self.notify_live_translate_enabled_changed();
    }

    /// `SetTranslateAllowed`: notifies the observer when the state changes.
    pub fn set_translate_allowed(&mut self, allowed: bool) {
        let allowed_changed = self.translate_allowed != allowed;
        self.translate_allowed = allowed;
        if !allowed_changed {
            return;
        }
        self.notify_live_translate_enabled_changed();
    }

    /// `GetTranslateAllowed`.
    pub fn get_translate_allowed(&self) -> bool {
        self.translate_allowed
    }

    /// Calls `OnLiveTranslateEnabledChanged` of the observer, if one is set and
    /// alive.
    fn notify_live_translate_enabled_changed(&self) {
        let observer = self.observer.as_ref().and_then(Weak::upgrade);
        if let Some(observer) = observer {
            observer.on_live_translate_enabled_changed();
        }
    }
}

impl CaptionBubbleSettings for CaptionBubbleSettingsImpl {
    type LanguageTag = LanguageTag;

    fn set_observer(&mut self, observer: Weak<dyn CaptionBubbleSettingsObserver>) {
        let registrar = PrefChangeRegistrar::default();
        registrar.init(&self.profile_prefs);
        let target = observer.clone();
        let on_target_language_changed: NamedChangeCallback = Rc::new(move |_pref_name: &str| {
            let observer = target.upgrade();
            if let Some(observer) = observer {
                observer.on_live_translate_target_language_changed();
            }
        });
        registrar.add(TRANSLATE_TARGET_LANGUAGE_CODE, on_target_language_changed);
        // The previous registrar is reset, so that it stops observing the
        // preferences, as the C++ destructor does.
        if let Some(previous) = self.pref_change_registrar.replace(registrar) {
            previous.reset();
        }
        self.observer = Some(observer);
    }

    fn remove_observer(&mut self) {
        if let Some(registrar) = self.pref_change_registrar.take() {
            registrar.reset();
        }
        self.observer = None;
    }

    fn is_live_translate_feature_enabled(&self) -> bool {
        true
    }

    fn get_live_caption_bubble_expanded(&self) -> bool {
        self.profile_prefs.get_boolean(CAPTION_BUBBLE_EXPANDED)
    }

    fn get_live_translate_enabled(&self) -> bool {
        self.translate_allowed && self.translate_enabled
    }

    fn get_live_caption_language_code(&self) -> String {
        self.caption_language_code.clone()
    }

    fn get_live_translate_target_language_code(&self) -> LanguageTag {
        LanguageTag::new(
            &self
                .profile_prefs
                .get_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE),
        )
    }

    fn set_live_caption_enabled(&mut self, enabled: bool) {
        if !enabled {
            (self.on_local_caption_closed_cb)();
        }
    }

    fn set_live_caption_bubble_expanded(&mut self, expanded: bool) {
        self.profile_prefs
            .set_boolean(CAPTION_BUBBLE_EXPANDED, expanded);
    }

    fn set_live_translate_target_language_code(&mut self, language_tag: &LanguageTag) {
        self.profile_prefs
            .set_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE, &PrefTag(language_tag));
    }

    fn should_adjust_position_on_expand(&self) -> bool {
        is_boca_adjust_caption_bubble_on_expand_enabled(&self.features)
    }
}
