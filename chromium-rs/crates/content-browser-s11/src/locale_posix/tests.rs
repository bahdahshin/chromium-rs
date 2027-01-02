// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/app/locale_posix_unittest.cc`, against a fake C library.
//!
//! The fake keeps the locale of each category and the environment variables
//! that `setlocale(category, "")` reads. It knows the locales named in the
//! tests as installed, and it converts multibyte text as the C library does
//! for the locale of LC_CTYPE: UTF-8 for `C.UTF-8`, and no non-ASCII text for
//! the ASCII locales. The real conversion of the operating system is not run.

use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The locales that the fake C library has installed.
const INSTALLED: [&str; 4] = ["C", "POSIX", "C.UTF-8", "it_IT@euro"];

/// The locale variables of the environment, as in the C++ test.
const LOCALE_VARIABLES: [&str; 14] = [
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "LC_NUMERIC",
    "LC_TIME",
    "LC_COLLATE",
    "LC_MONETARY",
    "LC_MESSAGES",
    "LC_PAPER",
    "LC_NAME",
    "LC_ADDRESS",
    "LC_TELEPHONE",
    "LC_MEASUREMENT",
    "LC_IDENTIFICATION",
];

/// A locale name that is not installed.
const MISSING_LOCALE: &str = "xx_ZZ.UTF-8";

/// The categories that `setlocale(LC_ALL, ...)` sets, in order.
const ALL_CATEGORIES: [LocaleCategory; 12] = [
    LocaleCategory::Ctype,
    LocaleCategory::Numeric,
    LocaleCategory::Collate,
    LocaleCategory::Monetary,
    LocaleCategory::Messages,
    LocaleCategory::Time,
    LocaleCategory::Paper,
    LocaleCategory::Name,
    LocaleCategory::Address,
    LocaleCategory::Telephone,
    LocaleCategory::Measurement,
    LocaleCategory::Identification,
];

/// The environment variable that `setlocale(category, "")` reads first.
fn variable_of(category: LocaleCategory) -> &'static str {
    match category {
        LocaleCategory::All => "LC_ALL",
        LocaleCategory::Ctype => "LC_CTYPE",
        LocaleCategory::Numeric => "LC_NUMERIC",
        LocaleCategory::Collate => "LC_COLLATE",
        LocaleCategory::Monetary => "LC_MONETARY",
        LocaleCategory::Messages => "LC_MESSAGES",
        LocaleCategory::Time => "LC_TIME",
        LocaleCategory::Paper => "LC_PAPER",
        LocaleCategory::Name => "LC_NAME",
        LocaleCategory::Address => "LC_ADDRESS",
        LocaleCategory::Telephone => "LC_TELEPHONE",
        LocaleCategory::Measurement => "LC_MEASUREMENT",
        LocaleCategory::Identification => "LC_IDENTIFICATION",
    }
}

/// The fake C library: the locale of each category, and the environment.
struct FakeCLocale {
    current: RefCell<BTreeMap<&'static str, String>>,
    env: RefCell<BTreeMap<String, String>>,
}

impl FakeCLocale {
    /// A fresh process: every category is "C", and no locale variable is set.
    fn new() -> Self {
        let current = ALL_CATEGORIES
            .iter()
            .map(|&category| (variable_of(category), "C".to_string()))
            .collect();
        Self {
            current: RefCell::new(current),
            env: RefCell::new(BTreeMap::new()),
        }
    }

    fn is_installed(name: &str) -> bool {
        INSTALLED.contains(&name)
    }

    /// The locale that `setlocale(category, "")` selects.
    fn value_from_environment(&self, category: LocaleCategory) -> String {
        let env = self.env.borrow();
        [
            variable_of(LocaleCategory::All),
            variable_of(category),
            "LANG",
        ]
        .iter()
        .find_map(|name| env.get(*name).cloned())
        .unwrap_or_else(|| "C".to_string())
    }

    /// The name that `category` has now.
    fn current(&self, category: LocaleCategory) -> String {
        self.current
            .borrow()
            .get(variable_of(category))
            .cloned()
            .unwrap_or_default()
    }

    /// The name that LC_ALL has, if every category has the same one. Other
    /// states are not reported, since the composite form of glibc is not
    /// modelled.
    fn uniform_name(&self) -> Option<String> {
        let current = self.current.borrow();
        let mut names = current.values();
        let first = names.next()?.clone();
        names.all(|name| *name == first).then_some(first)
    }

    /// Sets `category` to the locale `name`, which is `Some("")` for the
    /// environment. Returns `None` if the locale is not installed.
    fn set_one(&self, category: LocaleCategory, name: &str) -> Option<String> {
        let name = if name.is_empty() {
            self.value_from_environment(category)
        } else {
            name.to_string()
        };
        if !Self::is_installed(&name) {
            return None;
        }
        self.current
            .borrow_mut()
            .insert(variable_of(category), name.clone());
        Some(name)
    }

    /// `setlocale(LC_ALL, name)`. Every category is set, or none is.
    fn set_all(&self, name: &str) -> Option<String> {
        let names: Vec<String> = ALL_CATEGORIES
            .iter()
            .map(|&category| {
                if name.is_empty() {
                    self.value_from_environment(category)
                } else {
                    name.to_string()
                }
            })
            .collect();
        if names.iter().any(|name| !Self::is_installed(name)) {
            return None;
        }
        for (&category, name) in ALL_CATEGORIES.iter().zip(&names) {
            self.current
                .borrow_mut()
                .insert(variable_of(category), name.clone());
        }
        Some(names.first().cloned().unwrap_or_default())
    }

    /// Converts multibyte text to a string with the locale of LC_CTYPE, as
    /// `mbstowcs` does. `None` if the text cannot be converted.
    fn convert_multibyte(&self, bytes: &[u8]) -> Option<String> {
        match self.current(LocaleCategory::Ctype).as_str() {
            "C.UTF-8" => String::from_utf8(bytes.to_vec()).ok(),
            "C" | "POSIX" => {
                if bytes.is_ascii() {
                    Some(String::from_utf8_lossy(bytes).into_owned())
                } else {
                    None
                }
            }
            // A Latin-9 locale: every byte is one character, and those above
            // 0x7F are not UTF-8. The tests do not convert text with it.
            _ => None,
        }
    }

    fn set_env(&self, name: &str, value: &str) {
        self.env
            .borrow_mut()
            .insert(name.to_string(), value.to_string());
    }
}

impl CLibraryLocale for FakeCLocale {
    fn setlocale(&self, category: LocaleCategory, locale: Option<&str>) -> Option<String> {
        match (category, locale) {
            (LocaleCategory::All, None) => self.uniform_name(),
            (LocaleCategory::All, Some(name)) => self.set_all(name),
            (category, None) => Some(self.current(category)),
            (category, Some(name)) => self.set_one(category, name),
        }
    }
}

/// The state of a process before the test runs, as the C++ `SetUp` creates it.
struct LocalePosixTest {
    locale: FakeCLocale,
    saved_locale: Option<String>,
}

impl LocalePosixTest {
    fn new() -> Self {
        let locale = FakeCLocale::new();
        let saved_locale = locale.setlocale(LocaleCategory::All, None);
        // A locale variable in the environment is removed.
        for variable in LOCALE_VARIABLES {
            locale.env.borrow_mut().remove(variable);
        }
        // The C++ skips the test when this locale is installed.
        assert!(locale
            .setlocale(LocaleCategory::Time, Some(MISSING_LOCALE))
            .is_none());
        assert!(locale
            .setlocale(LocaleCategory::Ctype, Some("C.UTF-8"))
            .is_some());
        // Start from the state of a freshly started process.
        assert!(locale.setlocale(LocaleCategory::All, Some("C")).is_some());
        Self {
            locale,
            saved_locale,
        }
    }

    /// `ExpectNonAsciiConversionWorks`.
    fn expect_non_ascii_conversion_works(&self) {
        assert_eq!(
            self.locale
                .convert_multibyte(b"\xc3\xa4\xc3\xb6")
                .as_deref(),
            Some("\u{e4}\u{f6}")
        );
        // The file path conversion of the C++ is the same conversion.
        assert_eq!(
            self.locale
                .convert_multibyte(b"\xc3\xa4\xc3\xa4\xc3\xa4.txt")
                .as_deref(),
            Some("\u{e4}\u{e4}\u{e4}.txt")
        );
        assert_eq!(
            self.locale
                .setlocale(LocaleCategory::Numeric, None)
                .as_deref(),
            Some("C")
        );
    }
}

impl Drop for LocalePosixTest {
    /// `TearDown`: restores the locale and the variables.
    fn drop(&mut self) {
        if let Some(saved) = self.saved_locale.take() {
            self.locale.setlocale(LocaleCategory::All, Some(&saved));
        }
        self.locale.env.borrow_mut().clear();
    }
}

#[test]
fn valid_locale() {
    let test = LocalePosixTest::new();
    test.locale.set_env("LANG", "C.UTF-8");
    initialize_c_library_locale(&test.locale);
    test.expect_non_ascii_conversion_works();
}

#[test]
fn one_category_missing() {
    let test = LocalePosixTest::new();
    test.locale.set_env("LANG", "C.UTF-8");
    test.locale.set_env("LC_TIME", MISSING_LOCALE);
    initialize_c_library_locale(&test.locale);
    test.expect_non_ascii_conversion_works();
}

#[test]
fn ctype_missing_falls_back_to_utf8() {
    let test = LocalePosixTest::new();
    test.locale.set_env("LC_ALL", MISSING_LOCALE);
    initialize_c_library_locale(&test.locale);
    test.expect_non_ascii_conversion_works();
}

#[test]
fn c_locale_uses_utf8() {
    let test = LocalePosixTest::new();
    test.locale.set_env("LANG", "C");
    initialize_c_library_locale(&test.locale);
    test.expect_non_ascii_conversion_works();
    assert_eq!(
        test.locale
            .setlocale(LocaleCategory::Collate, None)
            .as_deref(),
        Some("C")
    );
}

#[test]
fn posix_locale_uses_utf8() {
    let test = LocalePosixTest::new();
    test.locale.set_env("LC_ALL", "POSIX");
    initialize_c_library_locale(&test.locale);
    test.expect_non_ascii_conversion_works();
}

#[test]
fn no_locale_variables_uses_utf8() {
    let test = LocalePosixTest::new();
    initialize_c_library_locale(&test.locale);
    test.expect_non_ascii_conversion_works();
}

#[test]
fn legacy_charset_kept() {
    let test = LocalePosixTest::new();
    let latin9_locale = "it_IT@euro";
    assert!(test
        .locale
        .setlocale(LocaleCategory::Ctype, Some(latin9_locale))
        .is_some());
    assert!(test
        .locale
        .setlocale(LocaleCategory::All, Some("C"))
        .is_some());
    test.locale.set_env("LANG", latin9_locale);
    initialize_c_library_locale(&test.locale);
    assert_eq!(
        test.locale
            .setlocale(LocaleCategory::Ctype, None)
            .as_deref(),
        Some(latin9_locale)
    );
}
