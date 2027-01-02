// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/resource/scoped_startup_resource_bundle.{h,cc}`.
//!
//! The C++ uses the process-wide `ui::ResourceBundle` and `l10n_util`. Those
//! are taken as the [`StartupResourceBundleHost`] trait, and the shared
//! instance is a handle that the scope and the caller both hold.

use std::cell::RefCell;
use std::rc::Rc;

/// The calls that the scope makes on the process-wide resource bundle and on
/// `l10n_util`.
pub trait StartupResourceBundleHost {
    /// `ui::ResourceBundle::HasSharedInstance()`.
    fn has_shared_instance(&self) -> bool;

    /// `l10n_util::GetApplicationLocale(pref_locale)`.
    fn get_application_locale(&self, pref_locale: &str) -> String;

    /// `ui::ResourceBundle::InitSharedInstanceWithLocale(locale, nullptr,
    /// DO_NOT_LOAD_COMMON_RESOURCES)`.
    fn init_shared_instance_with_locale(&mut self, locale: &str);

    /// `ui::ResourceBundle::CleanupSharedInstance()`.
    fn cleanup_shared_instance(&mut self);
}

/// `ui::ScopedStartupResourceBundle`: makes sure there is a loaded shared
/// resource bundle while it lives, so that early startup code can read
/// localized strings.
pub struct ScopedStartupResourceBundle {
    host: Rc<RefCell<dyn StartupResourceBundleHost>>,
    cleanup_resource_bundle: bool,
}

impl ScopedStartupResourceBundle {
    /// `ScopedStartupResourceBundle()`. `lang_switch` is the value of the
    /// `--lang` switch, or `None` when the switch is absent. If the shared
    /// bundle does not exist yet, a temporary one is loaded for the locale,
    /// which is `"en-US"` when the locale is empty.
    pub fn new(
        host: Rc<RefCell<dyn StartupResourceBundleHost>>,
        lang_switch: Option<&str>,
    ) -> Self {
        let mut cleanup_resource_bundle = false;
        let has_shared_instance = host.borrow().has_shared_instance();
        if !has_shared_instance {
            // Try to determine the best locale source to use.
            let mut locale = match lang_switch {
                Some(lang) => lang.to_owned(),
                None => host.borrow().get_application_locale(""),
            };
            if locale.is_empty() {
                locale = "en-US".to_owned();
            }

            // Load a temporary resource bundle. The temporary instance must be
            // unloaded when the scope ends.
            cleanup_resource_bundle = true;
            host.borrow_mut().init_shared_instance_with_locale(&locale);
        }
        Self {
            host,
            cleanup_resource_bundle,
        }
    }
}

impl Drop for ScopedStartupResourceBundle {
    /// `~ScopedStartupResourceBundle()`: unloads the bundle it loaded.
    fn drop(&mut self) {
        if self.cleanup_resource_bundle {
            self.host.borrow_mut().cleanup_shared_instance();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct FakeHost {
        shared: bool,
        app_locale: String,
        inits: Vec<String>,
        cleanups: usize,
    }

    impl StartupResourceBundleHost for FakeHost {
        fn has_shared_instance(&self) -> bool {
            self.shared
        }

        fn get_application_locale(&self, pref_locale: &str) -> String {
            assert_eq!("", pref_locale);
            self.app_locale.clone()
        }

        fn init_shared_instance_with_locale(&mut self, locale: &str) {
            self.shared = true;
            self.inits.push(locale.to_owned());
        }

        fn cleanup_shared_instance(&mut self) {
            self.shared = false;
            self.cleanups += 1;
        }
    }

    fn host(
        host: FakeHost,
    ) -> (
        Rc<RefCell<FakeHost>>,
        Rc<RefCell<dyn StartupResourceBundleHost>>,
    ) {
        let concrete = Rc::new(RefCell::new(host));
        let dynamic: Rc<RefCell<dyn StartupResourceBundleHost>> = concrete.clone();
        (concrete, dynamic)
    }

    #[test]
    fn loads_the_lang_switch_and_unloads_it() {
        let (fake, dynamic) = host(FakeHost {
            app_locale: "fr".to_owned(),
            ..FakeHost::default()
        });
        {
            let _scope = ScopedStartupResourceBundle::new(dynamic, Some("de"));
            assert!(fake.borrow().shared);
        }
        let fake = fake.borrow();
        assert_eq!(vec!["de".to_owned()], fake.inits);
        assert_eq!(1, fake.cleanups);
        assert!(!fake.shared);
    }

    #[test]
    fn uses_the_application_locale_without_the_switch() {
        let (fake, dynamic) = host(FakeHost {
            app_locale: "fr".to_owned(),
            ..FakeHost::default()
        });
        drop(ScopedStartupResourceBundle::new(dynamic, None));
        assert_eq!(vec!["fr".to_owned()], fake.borrow().inits);
        assert_eq!(1, fake.borrow().cleanups);
    }

    #[test]
    fn an_empty_locale_becomes_en_us() {
        let (fake, dynamic) = host(FakeHost::default());
        drop(ScopedStartupResourceBundle::new(dynamic, None));
        assert_eq!(vec!["en-US".to_owned()], fake.borrow().inits);

        let (fake, dynamic) = host(FakeHost::default());
        drop(ScopedStartupResourceBundle::new(dynamic, Some("")));
        assert_eq!(vec!["en-US".to_owned()], fake.borrow().inits);
    }

    #[test]
    fn an_existing_shared_instance_is_left_alone() {
        let (fake, dynamic) = host(FakeHost {
            shared: true,
            ..FakeHost::default()
        });
        drop(ScopedStartupResourceBundle::new(dynamic, Some("de")));
        let fake = fake.borrow();
        assert!(fake.inits.is_empty());
        assert_eq!(0, fake.cleanups);
        assert!(fake.shared);
    }
}
