// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/system/model/locale_model.h` and `.cc`.

use chromium_base::command_line::CommandLine;
use chromium_base::observers::ObserverList;

use ash_constants_s1::ash_switches::QS_SHOW_LOCALE_TILE;
use ash_public_s3::locale_update_controller::LocaleInfo;

/// `LocaleModel::Observer`.
pub trait LocaleModelObserver {
    /// Notifies the observer that the locale list is set.
    fn on_locale_list_set(&self);
}

/// `l10n_util::GetDisplayNameForLocale`, the string overload. The C++ code
/// calls it with `display_locale` `"en-US"` and `native` as the display locale.
pub trait LocaleDisplayNames {
    /// The display name of `locale` in `display_locale`. Returns an empty
    /// string when either tag is not valid.
    fn display_name_for_locale(
        &self,
        locale: &str,
        display_locale: &str,
        is_for_ui: bool,
    ) -> String;
}

/// `ash::LocaleModel`.
pub struct LocaleModel {
    locale_list: Vec<LocaleInfo>,
    current_locale_iso_code: String,
    observers: ObserverList<dyn LocaleModelObserver>,
}

impl LocaleModel {
    /// `LocaleModel::LocaleModel()`. With the `qs-show-locale-tile` switch in
    /// `command_line`, it adds three fake locales and makes `en-US` current.
    pub fn new(command_line: &CommandLine, names: &dyn LocaleDisplayNames) -> Self {
        let mut model = Self {
            locale_list: Vec::new(),
            current_locale_iso_code: String::new(),
            observers: ObserverList::default(),
        };
        if command_line.has_switch(QS_SHOW_LOCALE_TILE) {
            model.add_fake_locale("de", names);
            model.add_fake_locale("en-US", names);
            model.add_fake_locale("es", names);
            model.current_locale_iso_code = "en-US".to_owned();
        }
        model
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &std::rc::Rc<dyn LocaleModelObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &std::rc::Rc<dyn LocaleModelObserver>) {
        self.observers.remove(observer);
    }

    /// `SetLocaleList`: replaces the list and the current locale, then tells
    /// the observers.
    pub fn set_locale_list(&mut self, locale_list: Vec<LocaleInfo>, current_locale_iso_code: &str) {
        self.locale_list = locale_list;
        self.current_locale_iso_code = current_locale_iso_code.to_owned();
        self.observers
            .notify(|observer| observer.on_locale_list_set());
    }

    /// `ShouldShowCurrentLocaleInStatusArea`: whether a current locale is set.
    pub fn should_show_current_locale_in_status_area(&self) -> bool {
        !self.current_locale_iso_code.is_empty()
    }

    /// `locale_list()`.
    pub fn locale_list(&self) -> &[LocaleInfo] {
        &self.locale_list
    }

    /// `current_locale_iso_code()`.
    pub fn current_locale_iso_code(&self) -> &str {
        &self.current_locale_iso_code
    }

    /// `AddFakeLocale`: adds a locale with a label like "German - Deutsch".
    fn add_fake_locale(&mut self, locale: &str, names: &dyn LocaleDisplayNames) {
        let mut display_name = names.display_name_for_locale(locale, "en-US", true);
        let native_display_name = names.display_name_for_locale(locale, locale, true);
        if display_name != native_display_name {
            display_name.push_str(" - ");
            display_name.push_str(&native_display_name);
        }
        self.locale_list.push(LocaleInfo {
            iso_code: locale.to_owned(),
            display_name,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct Names;
    impl LocaleDisplayNames for Names {
        fn display_name_for_locale(&self, locale: &str, display_locale: &str, _: bool) -> String {
            match (locale, display_locale) {
                ("de", "en-US") => "German".to_owned(),
                ("de", "de") => "Deutsch".to_owned(),
                ("en-US", "en-US") => "English (United States)".to_owned(),
                ("es", "en-US") => "Spanish".to_owned(),
                ("es", "es") => "Spanish".to_owned(),
                _ => String::new(),
            }
        }
    }

    struct Counter(std::cell::Cell<u32>);
    impl LocaleModelObserver for Counter {
        fn on_locale_list_set(&self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[test]
    fn no_switch_means_no_fake_locales() {
        let model = LocaleModel::new(&CommandLine::from_argv(["chrome"]), &Names);
        assert!(model.locale_list().is_empty());
        assert!(!model.should_show_current_locale_in_status_area());
    }

    #[test]
    fn switch_adds_fake_locales() {
        let command_line = CommandLine::from_argv(["chrome", "--qs-show-locale-tile"]);
        let model = LocaleModel::new(&command_line, &Names);
        let locales = model.locale_list();
        assert_eq!(locales.len(), 3);
        assert_eq!(locales.first().map(|l| l.iso_code.as_str()), Some("de"));
        assert_eq!(
            locales.first().map(|l| l.display_name.as_str()),
            Some("German - Deutsch")
        );
        assert_eq!(model.current_locale_iso_code(), "en-US");
        assert!(model.should_show_current_locale_in_status_area());
    }

    #[test]
    fn set_locale_list_notifies_observers() {
        let mut model = LocaleModel::new(&CommandLine::from_argv(["chrome"]), &Names);
        let counter = Rc::new(Counter(std::cell::Cell::new(0)));
        let observer: Rc<dyn LocaleModelObserver> = counter.clone();
        model.add_observer(&observer);
        model.set_locale_list(Vec::new(), "");
        model.remove_observer(&observer);
        model.set_locale_list(Vec::new(), "fr");
        assert_eq!(counter.0.get(), 1);
        assert_eq!(model.current_locale_iso_code(), "fr");
    }
}
