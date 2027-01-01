// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/caption_bubble_settings_impl_unittest.cc`.
//!
//! The preferences are a service with an in-memory user store, as the
//! `TestingPrefServiceSimple` of the C++ tests is. The helper is copied from
//! `chromeos-ash-s11`, where it is compiled for that crate's tests only.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use ash_constants_s1::ash_features::BOCA_ADJUST_CAPTION_BUBBLE_ON_EXPAND;
use chromeos_ash_s6::pref_names::{CAPTION_BUBBLE_EXPANDED, TRANSLATE_TARGET_LANGUAGE_CODE};
use chromium_base::feature::FeatureList;
use chromium_base::observers::ObserverList;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{
    PersistentPrefStore, PrefReadError, ReadErrorDelegate,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_registry_simple::LanguageTag as PrefLanguageTag;
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_search_provider_logos_s1::caption_bubble_settings::{
    CaptionBubbleSettings, CaptionBubbleSettingsObserver,
};

use super::caption_bubble_settings_impl::{
    CaptionBubbleSettingsImpl, LanguageTag, LanguageTagParser,
};

const ENGLISH_LANGUAGE: &str = "en-US";

/// An in-memory user preference store.
#[derive(Default)]
struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A service with the preferences that `setup` registers and an in-memory user
/// store.
fn make_service(setup: impl FnOnce(&PrefRegistry)) -> Rc<PrefService> {
    let registry = Rc::new(PrefRegistry::new());
    setup(&registry);
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
    factory.create(registry)
}

/// `MockObserver`: counts the calls of the observer.
#[derive(Default)]
struct MockObserver {
    live_translate_enabled_changed: Cell<u32>,
    live_caption_language_changed: Cell<u32>,
    live_translate_target_language_changed: Cell<u32>,
}

impl CaptionBubbleSettingsObserver for MockObserver {
    fn on_live_translate_enabled_changed(&self) {
        self.live_translate_enabled_changed
            .set(self.live_translate_enabled_changed.get() + 1);
    }

    fn on_live_caption_language_changed(&self) {
        self.live_caption_language_changed
            .set(self.live_caption_language_changed.get() + 1);
    }

    fn on_live_translate_target_language_changed(&self) {
        self.live_translate_target_language_changed
            .set(self.live_translate_target_language_changed.get() + 1);
    }
}

/// A parser that accepts the tag of `ENGLISH_LANGUAGE` only.
struct FakeParser;

impl LanguageTagParser for FakeParser {
    fn get_language_tag_from_string(&self, locale: &str) -> Option<LanguageTag> {
        (locale == ENGLISH_LANGUAGE).then(|| LanguageTag::new(ENGLISH_LANGUAGE))
    }
}

/// A tag for the preference store.
struct StoredTag(&'static str);

impl PrefLanguageTag for StoredTag {
    fn tag_string(&self) -> &str {
        self.0
    }
}

/// `CaptionBubbleSettingsImplTest`.
struct Fixture {
    pref_service: Rc<PrefService>,
    observer: Rc<MockObserver>,
}

impl Fixture {
    fn new() -> Self {
        let pref_service = make_service(|registry| {
            registry.register_preference(
                CAPTION_BUBBLE_EXPANDED,
                Value::Bool(false),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
            registry.register_preference(
                TRANSLATE_TARGET_LANGUAGE_CODE,
                Value::String("en".to_string()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        });
        Self {
            pref_service,
            observer: Rc::new(MockObserver::default()),
        }
    }

    fn settings(&self) -> CaptionBubbleSettingsImpl {
        self.settings_with(ENGLISH_LANGUAGE, Rc::new(|| {}), FeatureList::default())
    }

    fn settings_with(
        &self,
        language_code: &str,
        on_local_caption_closed_cb: Rc<dyn Fn()>,
        features: FeatureList,
    ) -> CaptionBubbleSettingsImpl {
        CaptionBubbleSettingsImpl::new(
            self.pref_service.clone(),
            language_code,
            on_local_caption_closed_cb,
            features,
            &FakeParser,
        )
    }

    fn weak_observer(&self) -> Weak<dyn CaptionBubbleSettingsObserver> {
        let observer: Rc<dyn CaptionBubbleSettingsObserver> = self.observer.clone();
        Rc::downgrade(&observer)
    }
}

#[test]
fn set_live_caption_bubble_expanded() {
    let fixture = Fixture::new();
    let mut caption_bubble_settings = fixture.settings();
    caption_bubble_settings.set_live_caption_bubble_expanded(true);

    assert!(fixture.pref_service.get_boolean(CAPTION_BUBBLE_EXPANDED));
}

#[test]
fn set_live_translate_target_language_code() {
    let fixture = Fixture::new();
    let mut caption_bubble_settings = fixture.settings();
    caption_bubble_settings.set_live_translate_target_language_code(&LanguageTag::new("ar"));

    assert_eq!(
        fixture
            .pref_service
            .get_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE),
        "ar"
    );
}

#[test]
fn set_live_translate_enabled() {
    let fixture = Fixture::new();
    let mut caption_bubble_settings = fixture.settings();
    caption_bubble_settings.set_observer(fixture.weak_observer());

    assert!(!caption_bubble_settings.get_live_translate_enabled());
    assert!(caption_bubble_settings.is_live_translate_feature_enabled());

    caption_bubble_settings.set_live_translate_enabled(true);
    assert_eq!(fixture.observer.live_translate_enabled_changed.get(), 1);

    assert!(caption_bubble_settings.get_live_translate_enabled());
    assert!(caption_bubble_settings.is_live_translate_feature_enabled());

    // Another call with the same value for enabled should not notify the
    // observer.
    caption_bubble_settings.set_live_translate_enabled(true);
    assert_eq!(fixture.observer.live_translate_enabled_changed.get(), 1);
}

#[test]
fn get_live_caption_bubble_expanded() {
    let fixture = Fixture::new();
    let caption_bubble_settings = fixture.settings();
    // SetUserPref(kCaptionBubbleExpanded, true) of the C++ test: a user value of
    // boolean type, which is set with set_boolean here.
    fixture
        .pref_service
        .set_boolean(CAPTION_BUBBLE_EXPANDED, true);

    assert!(caption_bubble_settings.get_live_caption_bubble_expanded());
}

#[test]
fn get_live_caption_language_code() {
    let fixture = Fixture::new();
    let caption_bubble_settings = fixture.settings();

    assert_eq!(
        caption_bubble_settings.get_live_caption_language_code(),
        ENGLISH_LANGUAGE
    );
}

#[test]
fn get_live_translate_target_language_code() {
    let fixture = Fixture::new();
    let mut caption_bubble_settings = fixture.settings();
    caption_bubble_settings.set_observer(fixture.weak_observer());

    assert_eq!(
        caption_bubble_settings.get_live_translate_target_language_code(),
        LanguageTag::new("en")
    );

    caption_bubble_settings.set_live_translate_target_language_code(&LanguageTag::new("ar"));
    assert_eq!(
        fixture
            .observer
            .live_translate_target_language_changed
            .get(),
        1
    );

    assert_eq!(
        caption_bubble_settings.get_live_translate_target_language_code(),
        LanguageTag::new("ar")
    );
}

#[test]
fn remove_observation() {
    let fixture = Fixture::new();
    let mut caption_bubble_settings = fixture.settings();
    caption_bubble_settings.set_observer(fixture.weak_observer());
    caption_bubble_settings.remove_observer();

    caption_bubble_settings.set_live_translate_enabled(true);
    fixture
        .pref_service
        .set_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE, &StoredTag("ar"));

    assert_eq!(fixture.observer.live_translate_enabled_changed.get(), 0);
    assert_eq!(
        fixture
            .observer
            .live_translate_target_language_changed
            .get(),
        0
    );
}

#[test]
fn notify_when_captions_disabled() {
    let fixture = Fixture::new();
    let notified = Rc::new(Cell::new(false));
    let notified_by_callback = notified.clone();
    let mut caption_bubble_settings = fixture.settings_with(
        ENGLISH_LANGUAGE,
        Rc::new(move || notified_by_callback.set(true)),
        FeatureList::default(),
    );

    caption_bubble_settings.set_live_caption_enabled(false);
    assert!(notified.get());
}

#[test]
fn does_not_notify_when_captions_enabled() {
    let fixture = Fixture::new();
    let notified = Rc::new(Cell::new(false));
    let notified_by_callback = notified.clone();
    let mut caption_bubble_settings = fixture.settings_with(
        ENGLISH_LANGUAGE,
        Rc::new(move || notified_by_callback.set(true)),
        FeatureList::default(),
    );

    caption_bubble_settings.set_live_caption_enabled(true);
    assert!(!notified.get());
}

#[test]
fn should_adjust_position_on_expand_if_feature_enabled() {
    let fixture = Fixture::new();
    let mut features = FeatureList::default();
    features.set_enabled(&BOCA_ADJUST_CAPTION_BUBBLE_ON_EXPAND, true);
    let caption_bubble_settings = fixture.settings_with(ENGLISH_LANGUAGE, Rc::new(|| {}), features);

    assert!(caption_bubble_settings.should_adjust_position_on_expand());
}

#[test]
fn should_adjust_position_on_expand_if_feature_disabled() {
    let fixture = Fixture::new();
    let mut features = FeatureList::default();
    features.set_enabled(&BOCA_ADJUST_CAPTION_BUBBLE_ON_EXPAND, false);
    let caption_bubble_settings = fixture.settings_with(ENGLISH_LANGUAGE, Rc::new(|| {}), features);

    assert!(!caption_bubble_settings.should_adjust_position_on_expand());
}

#[test]
fn toggle_translate_allowed() {
    let fixture = Fixture::new();
    let mut caption_bubble_settings = fixture.settings();
    caption_bubble_settings.set_observer(fixture.weak_observer());

    caption_bubble_settings.set_translate_allowed(false);
    assert_eq!(fixture.observer.live_translate_enabled_changed.get(), 1);
    assert!(!caption_bubble_settings.get_translate_allowed());

    caption_bubble_settings.set_translate_allowed(true);
    assert_eq!(fixture.observer.live_translate_enabled_changed.get(), 2);
    assert!(caption_bubble_settings.get_translate_allowed());
}

#[test]
fn get_live_translate_enabled() {
    let fixture = Fixture::new();
    let mut caption_bubble_settings = fixture.settings();
    assert!(!caption_bubble_settings.get_live_translate_enabled());

    // CanEnableTranslate() is initially true.
    caption_bubble_settings.set_live_translate_enabled(true);
    assert!(caption_bubble_settings.get_live_translate_enabled());

    caption_bubble_settings.set_translate_allowed(false);
    assert!(!caption_bubble_settings.get_live_translate_enabled());

    caption_bubble_settings.set_live_translate_enabled(false);
    assert!(!caption_bubble_settings.get_live_translate_enabled());
}

/// Not in the C++ test: the constructor sets the target language from the
/// caption language when the stored target is undetermined ("und").
#[test]
fn constructor_sets_undetermined_target_language_from_caption_language() {
    let fixture = Fixture::new();
    fixture
        .pref_service
        .set_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE, &StoredTag("und"));

    let _caption_bubble_settings = fixture.settings();

    assert_eq!(
        fixture
            .pref_service
            .get_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE),
        ENGLISH_LANGUAGE
    );
}

/// Not in the C++ test: when the parser rejects the caption language, the
/// undetermined target language is kept.
#[test]
fn constructor_keeps_undetermined_target_language_if_parser_rejects_caption_language() {
    let fixture = Fixture::new();
    fixture
        .pref_service
        .set_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE, &StoredTag("und"));

    let _caption_bubble_settings =
        fixture.settings_with("xx-invalid", Rc::new(|| {}), FeatureList::default());

    assert_eq!(
        fixture
            .pref_service
            .get_language_tag(TRANSLATE_TARGET_LANGUAGE_CODE),
        "und"
    );
}
